use crate::store::{self, version, write};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
use veyra_sdk::{sha, verify, Version};
use windows_sys::Win32::{Foundation::*, System::Threading::*};

pub const KEY: &str = include_str!("../../packaging/updates-public.hex");
pub const ENABLED: bool = cfg!(feature = "updates") && !cfg!(feature = "qa");
const MAX_EXE: usize = 128 * 1024 * 1024;
const HOST: &str = "Tesseloft.exe";
const INSTALLER: &str = "Tesseloft.install.exe";

pub fn download(
    channel: &str,
    file: &str,
    max: usize,
    progress: impl FnMut(usize),
) -> Result<Vec<u8>> {
    let repo = option_env!("TESSELOFT_UPDATES_REPO").unwrap_or("diplomatmq/Tesseloft");
    ensure!(
        repo.split('/').count() == 2
            && repo.split('/').all(|s| !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))),
        "Invalid repository"
    );
    ensure!(
        !file.starts_with('.')
            && file
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)),
        "Invalid asset"
    );
    let url = format!("https://github.com/{repo}/releases/download/{channel}/{file}");
    let mut response = ureq::get(&url)
        .config()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(if max > 4096 { 60 } else { 10 })))
        .build()
        .call()?;
    store::limited(response.body_mut().as_reader(), max, progress)
}

#[derive(Serialize, Deserialize)]
pub struct Offer {
    bytes: Vec<u8>,
    sig: String,
}
#[derive(Deserialize)]
struct Metadata {
    target: String,
    version: Version,
    size: usize,
    sha256: String,
    signature: String,
}
impl Offer {
    fn parse(&self, key: &str) -> Result<Metadata> {
        verify(key, &self.bytes, &self.sig).context("Invalid update signature")?;
        let m: Metadata = serde_json::from_slice(&self.bytes)?;
        ensure!(
            m.target == "Tesseloft-windows-x64"
                && (1..=MAX_EXE).contains(&m.size)
                && m.version.pre.is_empty()
                && m.version.build.is_empty(),
            "Invalid update metadata"
        );
        Ok(m)
    }
    fn validate(&self, key: &str, exe: &[u8]) -> Result<()> {
        let m = self.parse(key)?;
        ensure!(
            m.version > version() && m.size == exe.len() && m.sha256 == sha(exe),
            "Incorrect core version, length or digest"
        );
        verify(key, exe, &m.signature).context("Invalid executable signature")
    }
}

pub enum Event {
    Available(Offer, Version),
    Current,
    Ready(Offer, Vec<u8>),
    Error(String),
}
#[derive(Default)]
pub struct Updates {
    rx: Option<Receiver<Event>>,
    pub manual: bool,
    pub downloading: bool,
}
impl Updates {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    fn start(&mut self, f: impl FnOnce() -> Result<Event> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(f().unwrap_or_else(|e| Event::Error(format!("{e:#}"))));
        });
    }
    pub fn check(&mut self, manual: bool) {
        self.manual |= manual;
        if self.busy() {
            return;
        }
        self.start(|| {
            let offer = Offer {
                bytes: download("stable", "core.json", 4096, |_| {})?,
                sig: String::from_utf8(download("stable", "core.json.sig", 256, |_| {})?)?,
            };
            let m = offer.parse(KEY)?;
            Ok(if m.version > version() {
                Event::Available(offer, m.version)
            } else {
                Event::Current
            })
        });
    }
    pub fn accept(&mut self, offer: Offer) {
        self.manual = true;
        self.downloading = true;
        self.start(move || {
            let m = offer.parse(KEY)?;
            let exe = download("stable", HOST, m.size, |_| {})?;
            offer.validate(KEY, &exe)?;
            Ok(Event::Ready(offer, exe))
        });
    }
    pub fn poll(&mut self) -> Option<Event> {
        let event = match self.rx.as_ref()?.try_recv() {
            Ok(e) => e,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Event::Error("Update worker stopped".into()),
        };
        self.rx = None;
        self.downloading = false;
        Some(event)
    }
}

// A temporary copy of the known-good host owns the transaction. No URLs or
// destination paths are accepted from the command line or release metadata.
pub fn handoff(offer: Offer, exe: Vec<u8>) -> Result<()> {
    let host = std::env::current_exe()?;
    ensure!(
        host.file_name() == Some(HOST.as_ref()),
        "Keep the original name Tesseloft.exe"
    );
    let installer = host.with_file_name(INSTALLER);
    let old = fs::read(&host)?;
    ensure!(
        !installer.exists() || fs::read(&installer)? == old,
        "Unexpected installer file"
    );
    write(&installer, &old).context("Cannot write to application folder")?;
    let mut child = Command::new(installer)
        .arg("--install-update")
        .arg(std::process::id().to_string())
        .stdin(Stdio::piped())
        .spawn()?;
    let mut pipe = child.stdin.take().context("Installer pipe")?;
    let header = serde_json::to_vec(&offer)?;
    pipe.write_all(&(header.len() as u32).to_le_bytes())?;
    pipe.write_all(&header)?;
    pipe.write_all(&exe)?;
    Ok(())
}

// Only clean up the installer if it matches the previous host byte for byte.
pub fn cleanup() {
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(2));
        let Ok(host) = std::env::current_exe() else {
            return;
        };
        let installer = host.with_file_name(INSTALLER);
        if !installer.is_file() {
            return;
        }
        let backup = host.with_file_name("Tesseloft.previous.bak");
        if let (Ok(a), Ok(b)) = (fs::read(&installer), fs::read(backup)) {
            if a == b {
                let _ = fs::remove_file(installer);
            }
        }
    });
}
fn retry_write(path: &Path, data: &[u8]) -> Result<()> {
    for _ in 0..50 {
        if write(path, data).is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    write(path, data)
}

fn replace(
    host: &Path,
    profile: &Path,
    old: &[u8],
    new: &[u8],
    launch: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let settings = fs::read(profile)?;
    write(&host.with_file_name("Tesseloft.previous.bak"), old)?;
    write(&profile.with_file_name("profile.previous.json"), &settings)?;
    retry_write(host, new)?;
    if let Err(err) = launch() {
        retry_write(host, old).context("Cannot restore Tesseloft.previous.bak")?;
        retry_write(profile, &settings).context("Cannot restore profile.previous.json")?;
        return Err(err);
    }
    Ok(())
}

fn probe(host: &Path, expected: &Version) -> Result<()> {
    let mut child = Command::new(host)
        .arg("--updated")
        .arg(expected.to_string())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = [0; 5];
        let _ = tx.send(out.read_exact(&mut buf).is_ok() && &buf == b"READY");
    });
    let start = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            bail!("Updated application exited during startup")
        }
        if matches!(rx.try_recv(), Ok(true)) {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(60) {
            child.kill()?;
            child.wait()?;
            bail!("Startup timed out")
        }
        thread::sleep(Duration::from_millis(100));
    }
}
pub fn install(profile: &Path) -> Result<()> {
    let helper = std::env::current_exe()?;
    ensure!(
        ENABLED && helper.file_name() == Some(INSTALLER.as_ref()),
        "Unexpected installer"
    );
    let host = helper.with_file_name(HOST);
    let pid: u32 = std::env::args().nth(2).context("Missing parent")?.parse()?;
    let _lock = unsafe {
        let handle = CreateMutexW(
            std::ptr::null(),
            0,
            windows_sys::core::w!("Local\\Tesseloft.Updating"),
        );
        ensure!(
            !handle.is_null() && GetLastError() != ERROR_ALREADY_EXISTS,
            "Another installer is running"
        );
        // Stay locked until this short-lived process exits.
        handle
    };
    let mut pipe = std::io::stdin().lock();
    let mut len = [0; 4];
    pipe.read_exact(&mut len)?;
    let n = u32::from_le_bytes(len) as usize;
    ensure!(n <= 32768, "Header too large");
    let mut header = vec![0; n];
    pipe.read_exact(&mut header)?;
    let offer: Offer = serde_json::from_slice(&header)?;
    let m = offer.parse(KEY)?;
    let exe = store::limited(pipe, m.size, |_| {})?;
    offer.validate(KEY, &exe)?;
    let old = fs::read(&helper)?;
    ensure!(fs::read(&host)? == old, "Application changed during update");
    unsafe {
        let parent = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !parent.is_null() {
            let status = WaitForSingleObject(parent, 60000);
            CloseHandle(parent);
            ensure!(status == WAIT_OBJECT_0, "Parent did not exit");
        }
    }
    ensure!(fs::read(&host)? == old, "Application was replaced");
    if let Err(e) = replace(&host, profile, &old, &exe, || probe(&host, &m.version)) {
        if fs::read(&host)? == old {
            Command::new(&host).arg("--rolled-back").spawn()?;
            return Ok(());
        }
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn signed_offer_rejects_tampering_and_replays() -> Result<()> {
        let key = SigningKey::from_bytes(&[7; 32]);
        let public = hex::encode(key.verifying_key().to_bytes());
        let exe = b"installer";
        let sign = |data: &[u8]| hex::encode(key.sign(data).to_bytes());
        let offer = |v: Version, sig: String| {
            let bytes = serde_json::to_vec(&serde_json::json!({
                "target":"Tesseloft-windows-x64","size":exe.len(),
                "signature":sig,"version":v,"sha256":sha(exe)
            }))
            .unwrap();
            Offer {
                sig: sign(&bytes),
                bytes,
            }
        };
        let mut next = version();
        next.patch += 1;
        let mut valid = offer(next.clone(), sign(exe));
        valid.validate(&public, exe)?;
        assert!(valid.validate(KEY, exe).is_err());
        assert!(valid.validate(&public, b"installeX").is_err());
        assert!(valid.validate(&public, &exe[..4]).is_err());
        assert!(offer(next, sign(b"other")).validate(&public, exe).is_err());
        assert!(offer(version(), sign(exe)).validate(&public, exe).is_err());
        valid.bytes.push(b' ');
        assert!(valid.parse(&public).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "requires signed release assets"]
    fn verify_release() -> Result<()> {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../dist/updates")
            .join(version().to_string());
        let stable = base.join("stable");
        let offer = Offer {
            bytes: fs::read(stable.join("core.json"))?,
            sig: fs::read_to_string(stable.join("core.json.sig"))?,
        };
        let m = offer.parse(KEY)?;
        let exe = fs::read(stable.join(HOST))?;
        ensure!(
            m.version == version() && m.size == exe.len() && sha(&exe) == m.sha256,
            "Bad release"
        );
        verify(KEY, &exe, &m.signature)?;
        let dir = base.join("plugins");
        let signed = store::Signed::load(&dir)?;
        verify(KEY, &signed.bytes, &signed.signature)?;
        let root = base.join(format!("../../../target/verified-{}", std::process::id()));
        fs::create_dir_all(root.join("plugins"))?;
        for e in &signed.entries {
            signed.stage(&dir, &root, &e.manifest.id, |_| {})?;
            store::installed(&root, &e.manifest.id, &e.manifest.version)?;
        }
        Ok(())
    }

    #[test]
    fn rollback_restores_program_and_profile_only_on_failure() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(format!(
                "switch-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_nanos()
            ));
        fs::create_dir_all(&root)?;
        let host = root.join(HOST);
        let profile = root.join("profile.json");
        let plugin = root.join("module.dat");
        let prefs = br#"{"pet":5,"pins":["app"],"dock_themes":{"custom":{}}}"#;
        write(&host, b"previous")?;
        write(&profile, prefs)?;
        write(&plugin, b"untouched")?;
        let result = replace(&host, &profile, b"previous", b"update", || {
            assert_eq!(fs::read(&host)?, b"update");
            write(&profile, b"bad migration")?;
            bail!("startup failed")
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&host)?, b"previous");
        assert_eq!(fs::read(&profile)?, prefs);
        replace(&host, &profile, b"previous", b"update", || Ok(()))?;
        assert_eq!(fs::read(&host)?, b"update");
        assert_eq!(fs::read(root.join("Tesseloft.previous.bak"))?, b"previous");
        assert_eq!(fs::read(&profile)?, prefs);
        assert_eq!(fs::read(&plugin)?, b"untouched");
        Ok(())
    }
}
