//! Veyra v1. Framed JSON over inherited pipes. No shell or arbitrary entry point.
use anyhow::{bail, ensure, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
pub use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
};
pub const API: u32 = 1;
pub const MAX_PACKAGE: usize = 64 * 1024 * 1024;
pub const MAX_CATALOG: usize = 4 * 1024 * 1024;
pub type Values = BTreeMap<String, serde_json::Value>;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Label {
    pub ru: String,
    pub en: String,
}
impl Label {
    pub fn get(&self, en: bool) -> &str {
        if en {
            &self.en
        } else {
            &self.ru
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Kind {
    Toggle,
    Range { min: i32, max: i32, step: i32 },
    Choice { options: Vec<Label> },
    File,
    Text,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Setting {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<Label>,
    pub label: Label,
    pub default: serde_json::Value,
    #[serde(flatten)]
    pub kind: Kind,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Action {
    pub id: String,
    pub label: Label,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: Version,
    pub api: u32,
    pub min_core: Version,
    pub arch: String,
    pub windows_build: u32,
    pub description: Label,
    pub category: Label,
    pub settings: Vec<Setting>,
    pub commands: Vec<Action>,
    pub changes_cursors: bool,
}
pub fn identifier(id: &str) -> bool {
    let s = id.as_bytes();
    !s.is_empty()
        && s.len() <= 48
        && s[0].is_ascii_lowercase()
        && s.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-' || *c == b'_')
        && !matches!(id, "aux" | "con" | "prn" | "nul")
        && !(s.len() == 4
            && (id.starts_with("com") || id.starts_with("lpt"))
            && s[3].is_ascii_digit())
}
impl Setting {
    pub fn accepts(&self, val: &serde_json::Value) -> bool {
        match &self.kind {
            Kind::Toggle => val.is_boolean(),
            Kind::Range { min, max, step } => {
                *step > 0
                    && val.as_i64().is_some_and(|v| {
                        v >= *min as i64
                            && v <= *max as i64
                            && (v - *min as i64) % *step as i64 == 0
                    })
            }
            Kind::Choice { options } => val.as_u64().is_some_and(|i| i < options.len() as u64),
            Kind::Text | Kind::File => val
                .as_str()
                .is_some_and(|s| s.len() <= 4096 && !s.contains('\0')),
        }
    }
}
impl Manifest {
    pub fn check(&self, build: u32, core: &Version) -> Result<()> {
        ensure!(
            identifier(&self.id)
                && self.version.build.is_empty()
                && self.version.to_string().len() <= 50,
            "Invalid plugin ID or version"
        );
        ensure!(
            self.api == API
                && &self.min_core <= core
                && self.windows_build <= build
                && self.arch == "x86_64-pc-windows-msvc",
            "Incompatible plugin (Windows / API / architecture / core)"
        );
        let mut seen = std::collections::HashSet::new();
        for s in &self.settings {
            ensure!(
                identifier(&s.key) && seen.insert(&s.key) && s.accepts(&s.default),
                "Invalid setting {}",
                s.key
            );
        }
        for c in &self.commands {
            ensure!(identifier(&c.id) && seen.insert(&c.id), "Invalid command");
        }
        Ok(())
    }
    pub fn normalize(&self, values: &Values) -> Values {
        self.settings
            .iter()
            .map(|s| {
                (
                    s.key.clone(),
                    values
                        .get(&s.key)
                        .filter(|v| s.accepts(v))
                        .unwrap_or(&s.default)
                        .clone(),
                )
            })
            .collect()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Init { api: u32, values: Values },
    Configure { values: Values },
    Command { id: String },
    Ping,
    Stop,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Ready {
        api: u32,
        id: String,
        version: Version,
    },
    Pong,
    /// Optional host-validated edits from interactive modules. Never a command.
    Edit {
        key: String,
        value: serde_json::Value,
    },
    Applied,
    Error {
        message: String,
    },
    Stopped,
}
pub fn send<W: Write, T: Serialize>(mut w: W, v: &T) -> Result<()> {
    serde_json::to_writer(&mut w, v)?;
    w.write_all(b"\n")?;
    w.flush()?;
    Ok(())
}
pub fn receive<R: std::io::BufRead, T: serde::de::DeserializeOwned>(r: &mut R) -> Result<T> {
    use std::io::BufRead;
    let mut bytes = vec![];
    r.take(65536).read_until(b'\n', &mut bytes)?;
    ensure!(bytes.last() == Some(&b'\n'), "IPC closed or oversized");
    Ok(serde_json::from_slice(&bytes)?)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preview {
    pub setting: String,
    pub strips: Vec<String>,
    pub frames: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub manifest: Manifest,
    pub size: usize,
    pub url: String,
    pub sha256: String,
    pub signature: String,
    pub previews: Vec<Preview>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Catalog {
    pub protocol: u32,
    pub plugins: Vec<Entry>,
}
pub fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
pub fn verify(key: &str, bytes: &[u8], signature: &str) -> Result<()> {
    let mut k = [0; 32];
    hex::decode_to_slice(key.trim(), &mut k)?;
    VerifyingKey::from_bytes(&k)?.verify_strict(
        bytes,
        &Signature::from_slice(&hex::decode(signature.trim())?)?,
    )?;
    Ok(())
}
pub fn catalog(key: &str, bytes: &[u8], sig: &str) -> Result<Catalog> {
    ensure!(bytes.len() <= MAX_CATALOG, "Catalog too large");
    verify(key, bytes, sig)?;
    let c: Catalog = serde_json::from_slice(bytes)?;
    ensure!(c.protocol == API, "Unsupported catalog protocol");
    let mut ids = std::collections::HashSet::new();
    for e in &c.plugins {
        ensure!(
            identifier(&e.manifest.id) && ids.insert(&e.manifest.id) && e.size <= MAX_PACKAGE,
            "Invalid catalog entry"
        );
    }
    Ok(c)
}
/// The two in-box modules share the host binary; the signed payload holds data only.
pub fn builtin(m: &Manifest) -> bool {
    m.version.major == 0
        && m.version.minor == 6
        && matches!(m.id.as_str(), "glowdock" | "cursortails")
}
pub fn payload_name(m: &Manifest) -> &'static str {
    if builtin(m) {
        "module.dat"
    } else {
        "plugin.exe"
    }
}
// Signature covers the exact on-disk bytes, including the length field.
pub fn pack(manifest: &Manifest, exe: &[u8]) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(manifest)?;
    let mut data = b"VEYRA01\n".to_vec();
    data.extend_from_slice(&(json.len() as u32).to_le_bytes());
    data.extend(json);
    let mut z = ZlibEncoder::new(data, Compression::best());
    z.write_all(exe)?;
    Ok(z.finish()?)
}
pub fn unpack(
    key: &str,
    bytes: &[u8],
    entry: &Entry,
    build: u32,
    core: &Version,
) -> Result<Vec<u8>> {
    ensure!(
        bytes.len() == entry.size && bytes.len() <= MAX_PACKAGE && sha(bytes) == entry.sha256,
        "SHA-256 mismatch"
    );
    verify(key, bytes, &entry.signature)?;
    ensure!(
        bytes.starts_with(b"VEYRA01\n") && bytes.len() >= 12,
        "Invalid package"
    );
    let n = u32::from_le_bytes(bytes[8..12].try_into()?) as usize;
    ensure!(
        n <= 1024 * 1024 && 12 + n < bytes.len(),
        "Invalid manifest length"
    );
    let m: Manifest = serde_json::from_slice(&bytes[12..12 + n])?;
    ensure!(m == entry.manifest, "Manifest mismatch");
    m.check(build, core)?;
    let mut exe = vec![];
    ZlibDecoder::new(&bytes[12 + n..])
        .take((MAX_PACKAGE + 1) as u64)
        .read_to_end(&mut exe)?;
    if builtin(&m) {
        ensure!(exe.len() <= MAX_PACKAGE, "Oversized data");
        if m.id == "glowdock" {
            ensure!(
                serde_json::from_slice::<Manifest>(&exe)? == m,
                "Invalid DockGleam settings"
            );
        } else {
            let models = serde_json::from_slice::<Vec<String>>(&exe)?;
            ensure!(
                models.len() == 6
                    && models
                        .iter()
                        .all(|s| !s.is_empty() && s.len() <= 2 * 1024 * 1024),
                "Invalid CursorTails model set"
            );
        }
        return Ok(exe);
    }
    ensure!(
        exe.len() <= MAX_PACKAGE && exe.starts_with(b"MZ") && exe.len() > 64,
        "Invalid binary"
    );
    let pos = u32::from_le_bytes(exe[60..64].try_into()?) as usize;
    if exe.get(pos..pos + 6) != Some(b"PE\0\0\x64\x86") {
        bail!("Expected x64 PE");
    }
    Ok(exe)
}
#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn refuse_paths() {
        for s in [
            "", "../bad", "a\\b", "NUL", "nul", "com1", "a:b", "a.b", "_", "dir/",
        ] {
            assert!(!identifier(s));
        }
        assert!(identifier("tail-1"));
    }
    #[test]
    fn framing() {
        let mut v = vec![];
        send(&mut v, &Request::Ping).unwrap();
        assert!(matches!(
            receive::<_, Request>(&mut &v[..]).unwrap(),
            Request::Ping
        ));
        assert!(receive::<_, Request>(&mut &v[..v.len() - 1]).is_err());
    }
    #[test]
    fn tampering() {
        let k = SigningKey::from_bytes(&[42; 32]);
        let key = hex::encode(k.verifying_key().to_bytes());
        let mut m: Manifest =
            serde_json::from_str(include_str!("../../plugins/cursortails/manifest.json")).unwrap();
        m.version = Version::new(0, 4, 0);
        let mut exe = vec![0; 100];
        exe[..2].copy_from_slice(b"MZ");
        exe[60] = 70;
        exe[70..76].copy_from_slice(b"PE\0\0\x64\x86");
        let mut b = pack(&m, &exe).unwrap();
        let mut e = Entry {
            manifest: m,
            size: b.len(),
            url: String::new(),
            sha256: sha(&b),
            signature: hex::encode(k.sign(&b).to_bytes()),
            previews: vec![],
        };
        let v = e.manifest.min_core.clone();
        assert_eq!(unpack(&key, &b, &e, 19045, &v).unwrap(), exe);
        assert!(unpack(&key, &b, &e, 100, &v).is_err());
        e.manifest.api = 99;
        assert!(unpack(&key, &b, &e, 19045, &v).is_err());
        e.manifest.api = 1;
        b[15] ^= 1;
        assert!(unpack(&key, &b, &e, 19045, &v).is_err());
        e.sha256 = sha(&b);
        assert!(unpack(&key, &b, &e, 19045, &v).is_err());
    }
}
