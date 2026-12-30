use anyhow::{bail, ensure, Context, Result};
use std::{
    fs,
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    time::Duration,
};
use veyra_sdk::*;
use windows_sys::Win32::Storage::FileSystem::*;
pub const TEST: bool = cfg!(feature = "test-store");
#[cfg(feature = "test-store")]
pub const KEY: &str = include_str!("../../packaging/test-public.hex");
#[cfg(not(feature = "test-store"))]
pub const KEY: &str = match option_env!("VEYRA_PUBLIC_KEY") {
    Some(s) => s,
    None => "",
};
pub fn version() -> Version {
    env!("CARGO_PKG_VERSION").parse().unwrap()
}
pub fn build() -> u32 {
    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetVersion(
            v: *mut windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW,
        ) -> i32;
    }
    unsafe {
        let mut os: windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW =
            std::mem::zeroed();
        os.dwOSVersionInfoSize = std::mem::size_of_val(&os) as u32;
        RtlGetVersion(&mut os);
        os.dwBuildNumber
    }
}
pub fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}
pub fn folder(p: &Path) -> Result<()> {
    if !p.exists() {
        fs::create_dir(p)?;
    }
    let m = fs::symlink_metadata(p)?;
    ensure!(
        m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "Unsafe directory {}",
        p.display()
    );
    Ok(())
}
pub fn write(p: &Path, b: &[u8]) -> Result<()> {
    let temp = p.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    f.write_all(b)?;
    f.sync_all()?;
    drop(f);
    if unsafe {
        MoveFileExW(
            wide(&temp).as_ptr(),
            wide(p).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        let e = std::io::Error::last_os_error();
        let _ = fs::remove_file(temp);
        return Err(e.into());
    }
    Ok(())
}
pub(crate) fn limited(
    mut r: impl Read,
    max: usize,
    mut progress: impl FnMut(usize),
) -> Result<Vec<u8>> {
    let mut v = Vec::new();
    let mut buf = [0u8; 32768];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ensure!(v.len() + n <= max, "Size limit exceeded");
        v.extend_from_slice(&buf[..n]);
        progress(v.len());
    }
    Ok(v)
}
fn fetch(dir: &Path, name: &str, max: usize, progress: impl FnMut(usize)) -> Result<Vec<u8>> {
    if TEST {
        ensure!(
            name.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
                && !name.starts_with('.'),
            "Invalid file name"
        );
        let path = dir.join(name);
        let m = fs::symlink_metadata(&path).with_context(|| path.display().to_string())?;
        ensure!(
            m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Expected local file"
        );
        return limited(fs::File::open(path)?, max, progress);
    }
    let url = match name {
        "plugins.json" | "plugins.json.sig" => {
            let base = option_env!("VEYRA_CATALOG_URL").unwrap_or("");
            ensure!(
                base.starts_with("https://") && !KEY.is_empty(),
                "Release catalog is not configured"
            );
            format!("{}/{}", base.trim_end_matches('/'), name)
        }
        _ => {
            ensure!(
                name.starts_with("https://github.com/") && name.contains("/releases/download/"),
                "Expected a GitHub release URL"
            );
            name.to_owned()
        }
    };
    let mut response = ureq::get(&url)
        .config()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .call()?;
    limited(response.body_mut().as_reader(), max, progress)
}
fn module_key(bytes: &[u8], sig: &str) -> Result<&'static str> {
    std::iter::once(crate::update::KEY)
        .chain(MODULE_KEYS.lines())
        .find(|k| verify(k, bytes, sig).is_ok())
        .context("Unknown module signature")
}
const MODULE_KEYS: &str = include_str!("../../packaging/modules-public.hex");
const DOCK_KEYS: &str = include_str!("../../packaging/glow-public.hex");
#[derive(Clone)]
pub(crate) struct Feed {
    bytes: Vec<u8>,
    signature: String,
}
#[derive(Clone)]
pub struct Signed {
    pub online: bool,
    pub(crate) dock: Option<Feed>,
    pub bytes: Vec<u8>,
    pub signature: String,
    pub entries: Vec<Entry>,
}
impl Signed {
    fn parse(bytes: Vec<u8>, signature: String) -> Result<Self> {
        let entries = catalog(KEY, &bytes, &signature)?.plugins;
        Ok(Self {
            online: false,
            dock: None,
            bytes,
            signature,
            entries,
        })
    }
    pub fn online() -> Result<Self> {
        let bytes = crate::update::download("plugins", "modules.json", MAX_CATALOG, |_| {})?;
        let signature = String::from_utf8(crate::update::download(
            "plugins",
            "modules.json.sig",
            256,
            |_| {},
        )?)?;
        let entries = catalog(crate::update::KEY, &bytes, &signature)?.plugins;
        ensure!(
            !entries.is_empty()
                && entries.iter().all(|e| builtin(&e.manifest)
                    && e.url == format!("{}-{}-x64.vypkg", e.manifest.id, e.manifest.version)),
            "Unexpected release package"
        );
        Ok(Self {
            online: true,
            dock: None,
            bytes,
            signature,
            entries,
        })
    }
    pub fn load(dir: &Path) -> Result<Self> {
        if TEST && dir.join("modules.json").exists() {
            let bytes = fetch(dir, "modules.json", MAX_CATALOG, |_| {})?;
            let signature = String::from_utf8(fetch(dir, "modules.json.sig", 256, |_| {})?)?;
            let entries = catalog(module_key(&bytes, &signature)?, &bytes, &signature)?.plugins;
            ensure!(
                entries.len() == 2 && entries.iter().all(|e| builtin(&e.manifest)),
                "Expected two data modules"
            );
            return Ok(Self {
                bytes,
                signature,
                entries,
                online: false,
                dock: None,
            });
        }
        let bytes = fetch(dir, "plugins.json", MAX_CATALOG, |_| {})?;
        let signature = String::from_utf8(fetch(dir, "plugins.json.sig", 256, |_| {})?)?;
        let mut base = Self::parse(bytes, signature)?;
        if TEST && dir.join("glowdock.json").is_file() {
            let bytes = fetch(dir, "glowdock.json", MAX_CATALOG, |_| {})?;
            let signature = String::from_utf8(fetch(dir, "glowdock.json.sig", 256, |_| {})?)?;
            let c = catalog(DOCK_KEYS.lines().next().unwrap_or(""), &bytes, &signature)?;
            ensure!(
                c.plugins.len() == 1
                    && c.plugins[0].manifest.id == "glowdock"
                    && !base.entries.iter().any(|e| e.manifest.id == "glowdock"),
                "Invalid DockGleam feed"
            );
            base.entries.extend(c.plugins);
            base.dock = Some(Feed { bytes, signature });
        }
        Ok(base)
    }
    pub fn stage(
        &self,
        dir: &Path,
        root: &Path,
        id: &str,
        mut progress: impl FnMut(u8),
    ) -> Result<Entry> {
        let e = self
            .entries
            .iter()
            .find(|e| e.manifest.id == id)
            .context("Plugin absent")?;
        e.manifest.check(build(), &version())?;
        let report = |n: usize| progress(((n * 85) / e.size.max(1)) as u8);
        let b = if self.online {
            crate::update::download("plugins", &e.url, e.size, report)?
        } else {
            fetch(dir, &e.url, e.size, report)?
        };
        let (key, receipt, sig) = match &self.dock {
            _ if TEST && builtin(&e.manifest) => (
                module_key(&self.bytes, &self.signature)?,
                &self.bytes,
                &self.signature,
            ),
            Some(feed) if id == "glowdock" => (
                DOCK_KEYS.lines().next().unwrap_or(""),
                &feed.bytes,
                &feed.signature,
            ),
            _ => (KEY, &self.bytes, &self.signature),
        };
        let exe = unpack(key, &b, e, build(), &version())?;
        progress(92);
        let parent = root.join("plugins").join(id);
        folder(&parent)?;
        let dest = parent.join(e.manifest.version.to_string());
        if dest.exists() {
            let already = installed(root, id, &e.manifest.version)?;
            ensure!(
                already.sha256 == e.sha256,
                "Same version has different contents"
            );
            return Ok(already);
        }
        let temp = parent.join(format!(
            ".staging-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&temp)?;
        let result = (|| -> Result<()> {
            for (name, data) in [
                (payload_name(&e.manifest), &exe[..]),
                ("package.vypkg", &b),
                ("catalog.json", receipt),
                ("catalog.sig", sig.as_bytes()),
            ] {
                write(&temp.join(name), data)?;
            }
            fs::rename(&temp, &dest)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&temp);
        }
        result?;
        progress(100);
        Ok(e.clone())
    }
}
pub fn slot(root: &Path, id: &str, v: &Version) -> PathBuf {
    root.join("plugins").join(id).join(v.to_string())
}
pub fn installed(root: &Path, id: &str, v: &Version) -> Result<Entry> {
    ensure!(
        identifier(id) && v.to_string().len() <= 50,
        "Invalid ID or version"
    );
    let path = slot(root, id, v);
    folder(path.parent().unwrap())?;
    folder(&path)?;
    let read = |s: &str, max| -> Result<Vec<u8>> {
        let p = path.join(s);
        let meta = fs::symlink_metadata(&p)?;
        ensure!(
            meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Unsafe file"
        );
        limited(fs::File::open(p)?, max, |_| {})
    };
    let bytes = read("catalog.json", MAX_CATALOG)?;
    let sig = String::from_utf8(read("catalog.sig", 256)?)?;
    // Old development keys only for previously installed receipts.
    let key = if TEST && v.major == 0 && v.minor == 6 && matches!(id, "glowdock" | "cursortails") {
        module_key(&bytes, &sig)?
    } else if TEST && id == "glowdock" {
        DOCK_KEYS
            .lines()
            .find(|k| verify(k, &bytes, &sig).is_ok())
            .unwrap_or(KEY)
    } else if TEST && v.major == 0 && v.minor == 1 {
        include_str!("../../packaging/previous-0.1.hex")
    } else if TEST && v.major == 0 && v.minor == 2 {
        include_str!("../../packaging/previous-0.2.hex")
    } else if TEST && v.major == 0 && v.minor == 3 {
        include_str!("../../packaging/previous-0.3.hex")
    } else {
        KEY
    };
    let Some(e) = catalog(key, &bytes, &sig)?
        .plugins
        .into_iter()
        .find(|e| e.manifest.id == id && e.manifest.version == *v)
    else {
        bail!("Missing signed receipt")
    };
    let bin = unpack(
        key,
        &read("package.vypkg", MAX_PACKAGE)?,
        &e,
        build(),
        &version(),
    )?;
    ensure!(
        bin == read(payload_name(&e.manifest), MAX_PACKAGE)?,
        "Modified plugin executable"
    );
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuse_oversize_and_partial_reads() {
        let bytes = &b"five!"[..];
        assert!(limited(bytes, 4, |_| {}).is_err());
        assert_eq!(limited(bytes, 5, |_| {}).unwrap(), bytes);
    }
    #[test]
    fn verify_example() {
        let key = include_str!("../../catalog/test-public.hex");
        let signature = include_str!("../../catalog/plugins.json.sig");
        let bytes = include_bytes!("../../catalog/plugins.json");
        let c = catalog(key, bytes, signature).unwrap();
        assert_eq!(c.plugins.len(), 1);
        assert_eq!(c.plugins[0].manifest.id, "cursortails");
        assert!(catalog(key, &bytes[1..], signature).is_err());
        assert!(c.plugins[0]
            .manifest
            .check(19045, &Version::new(0, 0, 9))
            .is_err());
        let mut m = c.plugins[0].manifest.clone();
        m.arch = "i686-pc-windows-msvc".into();
        assert!(m.check(19045, &version()).is_err());
    }
}
