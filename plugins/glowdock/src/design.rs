use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{path::Path, sync::OnceLock};
use veyra_sdk::{Manifest, Values};

pub const ID: &str = "glowdock";
pub const THEMES: [&str; 7] = [
    "Glass", "Minimal", "Neon", "Float", "Pill", "Retro", "Creative",
];
pub const COLORS: [&str; 4] = ["bg", "end", "accent", "border"];
pub fn manifest() -> &'static Manifest {
    static M: OnceLock<Manifest> = OnceLock::new();
    M.get_or_init(|| serde_json::from_str(include_str!("../manifest.json")).unwrap())
}
pub fn number(v: &Values, k: &str) -> usize {
    v[k].as_u64().unwrap_or_default() as usize
}
pub fn color(v: &Values, k: &str) -> u32 {
    v[k].as_str()
        .and_then(|s| s.strip_prefix('#'))
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .unwrap_or(0x364363)
}
pub fn valid_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}
pub fn appearance(k: &str) -> bool {
    !matches!(
        k,
        "name"
            | "groupname"
            | "pins"
            | "mode"
            | "monitor"
            | "reserve"
            | "fill"
            | "running"
            | "preview"
            | "edge"
            | "align"
    )
}
pub fn preset(i: usize) -> Values {
    let mut v = manifest().normalize(&Values::new());
    let delta = json!([
    {},
    {"bg":"#161822","opacity":96,"gradient":false,"glass":false,"blur":false,"radius":8,"stroke":0,"shadow":15,"icon":26,"padding":7,"height":40,"width":40,"margin":3,"gap":10,"indicator":1,"shape":2,"zoom":115,"motion":1,"speed":155,"power":62,"search":false,"system":false,"separator":0,"accent":"#FCDE98"},
    {"bg":"#080C1C","end":"#1F173E","accent":"#59FFCE","opacity":96,"border":"#42DAC8","glass":false,"blur":false,"radius":14,"icon":36,"height":60,"width":60,"indicator":2,"shape":1,"zoom":134,"motion":3,"speed":138,"separator":2,"gap":14},
    {"bg":"#FCF5F4","end":"#D1D8FF","accent":"#513FBA","opacity":94,"radius":25,"shadow":85,"margin":32,"gap":15,"padding":13,"icon":42,"height":72,"width":72,"shape":1,"indicator":3,"zoom":156,"motion":2,"speed":82,"groupgap":16,"separator":3},
    {"bg":"#2B2448","end":"#433660","opacity":93,"radius":54,"accent":"#FDD887","icon":35,"gap":11,"height":62,"width":62,"padding":15,"groupgap":13,"indicator":1,"motion":3,"zoom":132,"separator":3,"blur":false},
    {"bg":"#D6D4CE","end":"#C4C1BE","border":"#FFFFFF","opacity":100,"gradient":false,"blur":false,"glass":false,"radius":2,"stroke":2,"shadow":12,"margin":0,"icon":29,"gap":10,"height":48,"width":48,"padding":8,"shape":0,"indicator":1,"accent":"#154396","motion":2,"zoom":114,"power":42,"speed":184,"search":false,"length":90,"divide":3},
    {"bg":"#6534C6","end":"#EC5865","opacity":96,"accent":"#FFE980","border":"#FFC0E7","radius":28,"stroke":2,"blur":false,"shadow":62,"margin":20,"icon":40,"gap":14,"padding":16,"height":78,"width":78,"indicator":2,"shape":1,"motion":4,"power":96,"speed":88,"zoom":152,"separator":2,"groupstyle":1},
    {"bg":"#212121","gradient":false,"glass":false,"blur":false,"stroke":0,"shadow":0,"opacity":100,"radius":0,"motion":0,"accent":"#FFFFFF"}
    ]);
    let idx = i.min(7);
    for (k, x) in delta[idx].as_object().unwrap() {
        v.insert(k.clone(), x.clone());
    }
    v.insert("theme".into(), json!(idx));
    v.insert("layout".into(), json!(idx % 7));
    v.retain(|k, _| appearance(k));
    v
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    pub style: Values,
}
impl Theme {
    pub fn new(name: &str, values: &Values) -> Result<Self> {
        let mut style = values.clone();
        style.retain(|k, _| appearance(k));
        Self {
            name: name.trim().into(),
            style,
        }
        .validated()
    }
    pub fn validated(mut self) -> Result<Self> {
        // 0.5 themes predate the clock editor and notification-area switch.
        // Fill just the new keys. Never remove unknown fields from imported JSON.
        let added = [
            "tray",
            "hours",
            "date",
            "seconds",
            "clocksize",
            "clockfont",
            "clockbold",
        ];
        if added.iter().all(|k| !self.style.contains_key(*k)) {
            let defaults = manifest().normalize(&Values::new());
            for key in added {
                self.style.insert(key.into(), defaults[key].clone());
            }
        }
        self.check()?;
        Ok(self)
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            !self.name.trim().is_empty()
                && self.name.chars().count() <= 48
                && !self.name.chars().any(char::is_control),
            "Введите имя до 48 символов"
        );
        let mut clean = manifest().normalize(&self.style);
        clean.retain(|k, _| appearance(k));
        ensure!(
            self.style == clean
                && COLORS
                    .iter()
                    .all(|k| valid_color(clean[*k].as_str().unwrap_or(""))),
            "Недопустимые поля или значения темы"
        );
        Ok(())
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= 16384, "JSON > 16 KiB");
        let t: Self = serde_json::from_slice(bytes)?;
        t.validated()
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}
pub fn valid_path(p: &str) -> bool {
    matches!(p, "explorer.exe" | "notepad.exe" | "calc.exe")
        || (Path::new(p).is_absolute()
            && p.as_bytes().get(1) == Some(&b':')
            && p.len() < 2000
            && !p.chars().any(char::is_control)
            && !p.contains('"'))
}
pub fn encode(pins: &[Pin]) -> Result<String> {
    ensure!(
        pins.len() <= 48
            && pins.iter().all(|p| valid_path(&p.path)
                && p.group.chars().count() <= 32
                && !p.group.chars().any(char::is_control)),
        "Нужны локальные пути, до 48 значков, имя группы до 32 символов"
    );
    let s = serde_json::to_string(pins)?;
    ensure!(s.len() <= 4096, "Список превышает 4096 байт SDK");
    Ok(s)
}
pub fn pins(v: &Values) -> Vec<Pin> {
    serde_json::from_str::<Vec<Pin>>(v["pins"].as_str().unwrap_or(""))
        .ok()
        .filter(|p| encode(p).is_ok())
        .unwrap_or_default()
}
pub fn title(p: &str) -> String {
    Path::new(p)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        manifest().check(19045, &"0.6.0".parse().unwrap()).unwrap();
        for i in 0..8 {
            let t = Theme::new("Моя тема", &preset(i)).unwrap();
            assert_eq!(Theme::parse(&serde_json::to_vec(&t).unwrap()).unwrap(), t);
        }
    }
    #[test]
    fn migrate_legacy_theme() {
        let current = Theme::new("Старая тема", &preset(1)).unwrap();
        let mut old = current.clone();
        for k in [
            "tray",
            "hours",
            "date",
            "seconds",
            "clocksize",
            "clockfont",
            "clockbold",
        ] {
            old.style.remove(k);
        }
        assert_eq!(
            Theme::parse(&serde_json::to_vec(&old).unwrap()).unwrap(),
            current
        );
        old.style.insert("mode".into(), 1.into());
        assert!(Theme::parse(&serde_json::to_vec(&old).unwrap()).is_err());
    }
    #[test]
    fn data_only() {
        for (k, v) in [
            ("pins", json!("[]")),
            ("mode", json!(1)),
            ("icon", json!(500)),
            ("on_load", json!("run")),
            ("bg", json!("#12FFFF ")),
        ] {
            let mut t = Theme::new("Test", &preset(0)).unwrap();
            t.style.insert(k.into(), v);
            assert!(Theme::parse(&serde_json::to_vec(&t).unwrap()).is_err());
        }
        assert!(!valid_path("https://example.com"));
        assert!(!valid_path("../bad"));
        assert!(!valid_path(r"\\server\share"));
    }
}
