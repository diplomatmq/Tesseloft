use crate::{child::Running, store::*};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};
use veyra_sdk::*;
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub version: Version,
    pub previous: Option<Version>,
    pub enabled: bool,
    pub values: Values,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub light: bool,
    pub en: bool,
    pub scale: usize,
    pub paused: bool,
    pub plugins: BTreeMap<String, Record>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub dock_themes: BTreeMap<String, Values>,
}
pub enum Work {
    Catalog(Signed),
    Progress(u8),
    Done(Box<Entry>),
    Failure(String),
}
pub struct App {
    pub updates: crate::update::Updates,
    pub root: PathBuf,
    pub dir: PathBuf,
    pub profile: Profile,
    pub catalog: Option<Signed>,
    pub entries: BTreeMap<String, Entry>,
    pub running: BTreeMap<String, Running>,
    pub errors: Vec<String>,
    pub notice: String,
    pub progress: Option<u8>,
    pub bench: bool,
    pub undo: Option<Values>,
    work: Option<Receiver<Work>>,
}
pub fn reset() -> Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    ensure!(
        unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0) } != 0,
        "SPI_SETCURSORS: {}",
        std::io::Error::last_os_error()
    );
    Ok(())
}
impl App {
    pub fn load(root: PathBuf, dir: PathBuf) -> Result<Self> {
        folder(&root)?;
        folder(&root.join("plugins"))?;
        let p = root.join("profile.json");
        let mut err = None;
        let mut profile: Profile = if p.exists() {
            match serde_json::from_slice(&fs::read(&p)?) {
                Ok(v) => v,
                Err(e) => {
                    err = Some(e.to_string());
                    fs::rename(
                        &p,
                        root.join(format!("profile-broken-{}.json", std::process::id())),
                    )?;
                    Profile::default()
                }
            }
        } else {
            Profile::default()
        };
        profile.scale = profile.scale.min(4);
        profile.plugins.retain(|id, _| identifier(id));
        let mut a = Self {
            updates: Default::default(),
            root,
            dir,
            profile,
            catalog: None,
            entries: BTreeMap::new(),
            running: BTreeMap::new(),
            errors: vec![],
            notice: String::new(),
            progress: None,
            work: None,
            bench: false,
            undo: None,
        };
        if let Some(e) = err {
            a.error(e);
        }
        if a.root.join("cursor.dirty").exists() {
            a.recover()?;
        }
        if a.root.join(glowdock::taskbar::JOURNAL).exists() {
            if let Some(r) = a.profile.plugins.get_mut("glowdock") {
                r.values.insert("mode".into(), 0.into());
            }
            a.restore_bar();
        }
        for (id, mut r) in a.profile.plugins.clone() {
            match installed(&a.root, &id, &r.version) {
                Ok(e) => {
                    a.entries.insert(id.clone(), e);
                }
                Err(err) => {
                    a.error(format!("{id}: {err}"));
                    if let Some((v, e)) = r
                        .previous
                        .as_ref()
                        .and_then(|v| installed(&a.root, &id, v).ok().map(|e| (v.clone(), e)))
                    {
                        r.version = v;
                        r.previous = None;
                        a.profile.plugins.insert(id.clone(), r.clone());
                        a.entries.insert(id.clone(), e);
                    } else {
                        a.profile.plugins.get_mut(&id).unwrap().enabled = false;
                        continue;
                    }
                }
            }
            if r.enabled && !a.profile.paused {
                if let Err(err) = a.start(&id) {
                    a.failed(&id, err.to_string());
                }
            }
        }
        a.save()?;
        Ok(a)
    }
    pub fn save(&self) -> Result<()> {
        write(
            &self.root.join("profile.json"),
            &serde_json::to_vec_pretty(&self.profile)?,
        )
    }
    pub fn tr<'a>(&self, ru: &'a str, en: &'a str) -> &'a str {
        if self.profile.en {
            en
        } else {
            ru
        }
    }
    pub fn error(&mut self, s: String) {
        self.notice = s.clone();
        self.errors.insert(0, s.clone());
        self.errors.truncate(25);
        use std::io::Write;
        let path = self.root.join("diagnostics.log");
        if fs::metadata(&path).is_ok_and(|m| m.len() > 524288) {
            let _ = fs::rename(&path, self.root.join("previous.log"));
        }
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{:?} {s}", std::time::SystemTime::now());
        }
    }
    pub fn refresh(&mut self) -> Result<()> {
        self.refresh_store(false)
    }
    pub fn refresh_store(&mut self, manual: bool) -> Result<()> {
        ensure!(self.work.is_none(), "Busy");
        let dir = self.dir.clone();
        let (tx, rx) = mpsc::channel();
        self.work = Some(rx);
        self.progress = Some(0);
        std::thread::spawn(move || {
            let result = if crate::update::ENABLED && !dir.ends_with("update-fixture") {
                Signed::online().or_else(|e| {
                    if manual {
                        Err(e)
                    } else {
                        Signed::load(&dir).with_context(|| format!("GitHub: {e}"))
                    }
                })
            } else {
                Signed::load(&dir)
            };
            let _ = tx.send(match result {
                Ok(c) => Work::Catalog(c),
                Err(e) => Work::Failure(format!("{e:#}")),
            });
        });
        Ok(())
    }
    pub fn offer(&self, id: &str) -> Option<&Entry> {
        self.catalog
            .as_ref()?
            .entries
            .iter()
            .find(|e| e.manifest.id == id)
    }
    pub fn update(&self, id: &str) -> bool {
        self.offer(id).is_some_and(|e| {
            self.profile
                .plugins
                .get(id)
                .is_some_and(|r| r.version < e.manifest.version)
        })
    }
    pub fn install(&mut self, id: &str) -> Result<()> {
        ensure!(self.work.is_none(), "Busy");
        ensure!(
            !self.profile.plugins.contains_key(id) || self.update(id),
            "Already installed"
        );
        let c = self.catalog.clone().context("No catalog")?;
        let (root, dir, id) = (self.root.clone(), self.dir.clone(), id.to_owned());
        let (tx, rx) = mpsc::channel();
        self.work = Some(rx);
        self.progress = Some(0);
        std::thread::spawn(move || {
            let result = c.stage(&dir, &root, &id, |p| {
                let _ = tx.send(Work::Progress(p));
            });
            let _ = tx.send(match result {
                Ok(e) => Work::Done(Box::new(e)),
                Err(e) => Work::Failure(format!("{e:#}")),
            });
        });
        Ok(())
    }
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.work {
            let result = match rx.try_recv() {
                Ok(e) => Some(e),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Work::Failure("Worker stopped".into()))
                }
                _ => None,
            };
            if let Some(e) = result {
                changed = true;
                if !matches!(e, Work::Progress(_)) {
                    self.work = None;
                    self.progress = None;
                }
                match e {
                    Work::Progress(p) => self.progress = Some(p),
                    Work::Failure(s) => self.error(s),
                    Work::Catalog(c) => {
                        self.catalog = Some(c);
                        self.notice.clear();
                    }
                    Work::Done(e) => {
                        if let Err(err) = self.activate(*e) {
                            self.error(err.to_string());
                        }
                    }
                }
            }
        }
        for id in self.running.keys().cloned().collect::<Vec<_>>() {
            let child = self.running.get_mut(&id).unwrap();
            let result = child.tick();
            for (key, value) in std::mem::take(&mut child.edits) {
                if id == "glowdock"
                    && ((key == "mode" && value == 0)
                        || key == "pins"
                            && value
                                .as_str()
                                .and_then(|s| {
                                    serde_json::from_str::<Vec<glowdock::design::Pin>>(s).ok()
                                })
                                .is_some_and(|p| glowdock::design::encode(&p).is_ok()))
                {
                    if let Err(e) = self.set(&id, &key, value) {
                        self.error(e.to_string());
                    }
                    changed = true;
                }
            }
            match result {
                Err(e) => {
                    self.failed(&id, e.to_string());
                    changed = true;
                }
                Ok(Some(s)) => {
                    self.error(s);
                    changed = true;
                }
                _ => (),
            }
        }
        changed
    }
    fn activate(&mut self, e: Entry) -> Result<()> {
        let id = e.manifest.id.clone();
        let prev = self.profile.plugins.get(&id).cloned();
        let values = prev.as_ref().map(|r| r.values.clone()).unwrap_or_default();
        let r = Record {
            version: e.manifest.version.clone(),
            previous: prev.as_ref().map(|p| p.version.clone()),
            enabled: prev.as_ref().is_some_and(|p| p.enabled),
            values: e.manifest.normalize(&values),
        };
        let enabled = r.enabled && !self.profile.paused;
        self.stop(&id);
        let old = self.entries.insert(id.clone(), e);
        self.profile.plugins.insert(id.clone(), r);
        let result = (|| -> Result<()> {
            if enabled {
                self.start(&id)?;
            }
            self.save()
        })();
        if let Err(err) = result {
            self.stop(&id);
            self.entries.remove(&id);
            self.profile.plugins.remove(&id);
            if let (Some(p), Some(e)) = (prev, old) {
                self.entries.insert(id.clone(), e);
                self.profile.plugins.insert(id.clone(), p);
                if enabled {
                    if let Err(e) = self.start(&id) {
                        self.failed(&id, e.to_string());
                    }
                }
            }
            return Err(err);
        }
        self.notice = self.tr("Версия установлена", "Version installed").into();
        Ok(())
    }
    pub fn rollback(&mut self, id: &str) -> Result<()> {
        let v = self
            .profile
            .plugins
            .get(id)
            .and_then(|r| r.previous.clone())
            .context("No rollback")?;
        let e = installed(&self.root, id, &v)?;
        self.activate(e)
    }
    fn start(&mut self, id: &str) -> Result<()> {
        if self.running.contains_key(id) || self.profile.paused {
            return Ok(());
        }
        let r = self.profile.plugins.get(id).context("Not installed")?;
        let e = installed(&self.root, id, &r.version)?;
        if e.manifest.changes_cursors {
            ensure!(
                !self.running.values().any(|r| r.cursors),
                "Cursor provider already active"
            );
        }
        let child = Running::start(
            &slot(&self.root, id, &r.version),
            &e.manifest,
            e.manifest.normalize(&r.values),
            self.bench,
        );
        match child {
            Ok(p) => {
                self.running.insert(id.into(), p);
            }
            Err(err) => {
                if e.manifest.changes_cursors && self.root.join("cursor.dirty").exists() {
                    self.recover()?;
                }
                return Err(err);
            }
        }
        Ok(())
    }
    fn recover(&self) -> Result<()> {
        reset()?;
        let p = self.root.join("cursor.dirty");
        if p.exists() {
            fs::remove_file(p)?;
        }
        Ok(())
    }
    pub fn restore_bar(&mut self) {
        if let Err(e) = glowdock::taskbar::restore(&self.root.join(glowdock::taskbar::JOURNAL)) {
            self.error(format!("Explorer: {e}"));
        }
    }
    pub fn return_windows(&mut self) -> Result<()> {
        if self.profile.plugins.contains_key("glowdock") {
            self.stop("glowdock");
            let r = self.profile.plugins.get_mut("glowdock").unwrap();
            r.values.insert("mode".into(), 0.into());
            self.undo = None;
            self.save()?;
            if self.profile.plugins["glowdock"].enabled && !self.profile.paused {
                self.start("glowdock")?;
            }
        }
        self.restore_bar();
        Ok(())
    }
    fn stop(&mut self, id: &str) {
        if let Some(c) = self.running.remove(id) {
            let cur = c.cursors;
            drop(c);
            if id == "glowdock" {
                self.restore_bar();
            }
            if cur && self.root.join("cursor.dirty").exists() {
                if let Err(e) = self.recover() {
                    self.error(e.to_string());
                }
            }
        }
    }
    fn failed(&mut self, id: &str, why: String) {
        self.stop(id);
        if let Some(r) = self.profile.plugins.get_mut(id) {
            r.enabled = false;
            if id == "glowdock" {
                r.values.insert("mode".into(), 0.into());
            }
        }
        self.error(format!("{id} • {why}"));
        let _ = self.save();
    }
    pub fn enable(&mut self, id: &str, on: bool) -> Result<()> {
        if on {
            self.start(id)?;
        } else {
            self.stop(id);
        }
        self.profile
            .plugins
            .get_mut(id)
            .context("Not installed")?
            .enabled = on;
        self.save()
    }
    pub fn pause(&mut self, pause: bool) -> Result<()> {
        self.profile.paused = pause;
        for (id, r) in self.profile.plugins.clone() {
            if pause {
                self.stop(&id);
            } else if r.enabled {
                if let Err(err) = self.start(&id) {
                    self.failed(&id, err.to_string());
                }
            }
        }
        self.save()
    }
    pub fn restore(&mut self) -> Result<()> {
        self.pause(true)?;
        for r in self.profile.plugins.values_mut() {
            r.enabled = false;
        }
        self.profile.paused = false;
        self.save()?;
        self.recover()
    }
    pub fn remove(&mut self, id: &str) -> Result<()> {
        ensure!(
            self.work.is_none() && identifier(id) && self.profile.plugins.contains_key(id),
            "Operation unavailable"
        );
        self.stop(id);
        let dir = self.root.join("plugins").join(id);
        folder(&dir)?;
        let trash = self
            .root
            .join("plugins")
            .join(format!(".trash-{}-{id}", std::process::id()));
        fs::rename(&dir, &trash)?;
        let prev = self.profile.plugins.remove(id).unwrap();
        if let Err(e) = self.save() {
            fs::rename(&trash, &dir)?;
            self.profile.plugins.insert(id.to_owned(), prev);
            return Err(e);
        }
        self.entries.remove(id);
        if id == "glowdock" {
            self.profile.dock_themes.clear();
            self.undo = None;
            self.save()?;
        }
        fs::remove_dir_all(trash)?;
        Ok(())
    }
    pub fn set(&mut self, id: &str, key: &str, value: serde_json::Value) -> Result<()> {
        let m = &self.entries.get(id).context("Not installed")?.manifest;
        let s = m
            .settings
            .iter()
            .find(|s| s.key == key)
            .context("Setting not found")?;
        ensure!(s.accepts(&value), "Invalid value");
        if id == "glowdock" {
            if glowdock::design::COLORS.contains(&key) {
                ensure!(
                    glowdock::design::valid_color(value.as_str().unwrap_or("")),
                    "Цвет #RRGGBB"
                );
            }
            if key == "name" || key == "groupname" {
                ensure!(
                    value.as_str().unwrap_or("").chars().count()
                        <= if key == "name" { 48 } else { 32 },
                    "Слишком длинное имя"
                );
            }
            let mut values = self.profile.plugins[id].values.clone();
            values.insert(key.into(), value);
            return self.dock_apply(values);
        }
        let r = self.profile.plugins.get_mut(id).context("Not installed")?;
        r.values.insert(key.into(), value);
        if let Some(p) = self.running.get(id) {
            p.send(Request::Configure {
                values: m.normalize(&r.values),
            })?;
        }
        self.save()
    }
    pub fn dock_apply(&mut self, values: Values) -> Result<()> {
        let id = glowdock::design::ID;
        let m = &self.entries.get(id).context("DockGleam missing")?.manifest;
        let values = m.normalize(&values);
        let r = self
            .profile
            .plugins
            .get_mut(id)
            .context("DockGleam missing")?;
        if r.values == values {
            return Ok(());
        }
        if let Some(p) = self.running.get(id) {
            p.send(Request::Configure {
                values: values.clone(),
            })?;
        }
        self.undo = Some(std::mem::replace(&mut r.values, values));
        self.save()
    }
    pub fn command(&self, id: &str, cmd: &str) -> Result<()> {
        if !self.entries[id]
            .manifest
            .commands
            .iter()
            .any(|c| c.id == cmd)
        {
            bail!("Unknown command");
        }
        self.running
            .get(id)
            .context("Plugin disabled")?
            .send(Request::Command { id: cmd.to_owned() })
    }
}
impl Drop for App {
    fn drop(&mut self) {
        for id in self.running.keys().cloned().collect::<Vec<_>>() {
            self.stop(&id);
        }
    }
}

#[cfg(all(test, feature = "test-store"))]
#[test]
#[ignore = "needs original signed 0.4/0.5 and current packages in dist/catalog"]
fn migrate_signed_store() -> Result<()> {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let temp = base.join(format!(
        "target/migration-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
    ));
    fs::create_dir(&temp)?;
    let cat = base.join("dist/catalog");
    let legacy = temp.join("catalog");
    fs::create_dir(&legacy)?;
    for (feed, file, dir) in [
        (
            "plugins.json",
            "cursortails-0.4.1-x64.vypkg",
            cat.join("update-fixture"),
        ),
        ("glowdock.json", "glowdock-0.5.0-x64.vypkg", cat.clone()),
    ] {
        for name in [feed.to_string(), format!("{feed}.sig"), file.to_string()] {
            fs::copy(dir.join(&name), legacy.join(name))?;
        }
    }
    let old = Signed::load(&legacy)?;
    let current = base.join("dist/Tesseloft/catalog");
    let new = Signed::load(&current)?;
    let root = temp.join("profile");
    let mut a = App::load(root.clone(), cat.clone())?;
    for id in ["cursortails", "glowdock"] {
        a.activate(old.stage(&legacy, &root, id, |_| {})?)?;
    }
    a.set("cursortails", "pet", 4.into())?;
    a.set("glowdock", "mode", 1.into())?;
    a.set("glowdock", "reserve", true.into())?;
    a.set("glowdock", "length", 17.into())?;
    let before = a.profile.plugins.clone();
    drop(a);
    let mut a = App::load(root.clone(), cat.clone())?;
    ensure!(
        a.errors.is_empty() && a.entries.len() == 2,
        "legacy load: {:?}",
        a.errors
    );
    for id in ["glowdock", "cursortails"] {
        a.activate(new.stage(&current, &root, id, |_| {})?)?;
        let rec = &a.profile.plugins[id];
        assert!(rec.version == Version::new(0, 6, 2) && !rec.enabled);
        assert_eq!(rec.previous.as_ref(), Some(&before[id].version));
        for (k, v) in &before[id].values {
            assert_eq!(&rec.values[k], v, "{id}.{k}");
        }
        let dir = slot(&root, id, &rec.version);
        assert!(dir.join("module.dat").is_file() && !dir.join("plugin.exe").exists());
        installed(&root, id, &rec.version)?;
    }
    assert!(a.profile.plugins["glowdock"].values["fill"] == true);
    assert!(a.profile.plugins["glowdock"].values["tray"] == true);
    for id in ["glowdock", "cursortails"] {
        a.rollback(id)?;
        assert_eq!(a.profile.plugins[id].version, before[id].version);
        assert_eq!(a.profile.plugins[id].values, before[id].values);
    }
    Ok(())
}
