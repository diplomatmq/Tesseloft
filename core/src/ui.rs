use crate::{app::App, paint::*, store::*, vector::brand};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::collections::HashMap;
use tiny_skia::Pixmap;
use veyra_sdk::{Entry, Kind, Setting};
use windows_sys::Win32::Graphics::Gdi::DT_WORDBREAK;
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Dock(crate::dock::Edit),
    Page(usize),
    Section(usize),
    Spin,
    PlayTrick,
    Refresh,
    UpdateCore,
    Install(String),
    Enable(String),
    Remove(String),
    Rollback(String),
    Settings(String),
    Pause,
    Restore,
    Set(String, Value),
    Pick(Setting),
    Slider(String, i32, i32, i32),
    Command(String),
    Language,
    Theme,
    Scale(usize),
    Clear,
    Open,
    Exit,
    Fixture,
}

use std::time::{Duration, Instant};
use veyra_scene::{Model, Pose, Renderer};
pub struct Ui {
    pub page: usize,
    pub group: usize,
    pub selected: String,
    pub scroll: f32,
    pub max_scroll: f32,
    pub mouse: (f32, f32),
    pub hits: Vec<Hit>,
    pub scale: f32,
    pub frame: usize,
    pub focus: Option<usize>,
    pub spin: f32,
    pub spin_target: f32,
    pub trick_started: Option<Instant>,
    until: Instant,
    pub(crate) images: HashMap<String, Pixmap>,
    models: HashMap<String, Model>,
    renderer: Renderer,
}
const X: f32 = 264.;
pub const SCALES: [f32; 5] = [1., 0.85, 1.1, 1.25, 1.5];
impl Default for Ui {
    fn default() -> Self {
        Self {
            page: 0,
            group: 0,
            selected: String::new(),
            scroll: 0.,
            max_scroll: 0.,
            mouse: (-1., -1.),
            hits: vec![],
            scale: 1.,
            frame: 0,
            focus: None,
            spin: 0.,
            spin_target: 0.,
            trick_started: None,
            until: Instant::now(),
            images: HashMap::new(),
            models: HashMap::new(),
            renderer: Renderer::default(),
        }
    }
}
impl Ui {
    pub fn animate(&mut self) {
        self.until = Instant::now() + Duration::from_millis(1250);
    }
    pub fn animating(&self) -> bool {
        self.trick_started
            .is_some_and(|t| t.elapsed().as_secs_f32() < 3.3)
            || Instant::now() < self.until
            || (self.spin_target - self.spin).abs() > 0.003
    }
    pub fn goto(&mut self, n: usize) {
        self.page = n;
        self.trick_started = None;
        self.group = 0;
        self.scroll = 0.;
        self.spin = 0.;
        self.spin_target = 0.;
        self.focus = None;
        self.animate();
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.has((x / self.scale, y / self.scale)))
            .cloned()
    }
    pub fn release(&mut self) {
        self.images.clear();
        self.hits.clear();
        self.models.clear();
        self.renderer = Renderer::default();
    }
    pub fn focus_next(&mut self, back: bool) {
        let n = self.hits.len();
        if n > 0 {
            let i = self.focus.unwrap_or(if back { 0 } else { n - 1 });
            self.focus = Some((i + if back { n - 1 } else { 1 }) % n);
        }
    }
    fn icon_png(&mut self, p: &mut Paint, e: &Entry, i: usize, r: [f32; 3]) -> bool {
        let Some(s) = e
            .previews
            .iter()
            .find(|pr| pr.frames == 1)
            .and_then(|pr| pr.strips.get(i))
        else {
            return false;
        };
        let key = format!("{}-png-{i}", e.sha256);
        if !self.images.contains_key(&key) {
            let Ok(bytes) = STANDARD.decode(s) else {
                return false;
            };
            if bytes.len() < 24
                || u32::from_be_bytes(bytes[16..20].try_into().unwrap()) > 512
                || u32::from_be_bytes(bytes[20..24].try_into().unwrap()) > 512
            {
                return false;
            }
            let Ok(px) = Pixmap::decode_png(&bytes) else {
                return false;
            };
            self.images.insert(key.clone(), px);
        }
        p.a.blit(&self.images[&key], r[0], r[1], r[2]);
        true
    }
    fn animal(&mut self, p: &mut Paint, e: &Entry, i: usize, r: [f32; 3], yaw: f32) {
        let [x, y, n] = r;
        let Some(s) = e
            .previews
            .iter()
            .find(|pr| pr.frames == 0)
            .and_then(|pr| pr.strips.get(i))
        else {
            if !self.icon_png(p, e, 0, [x - n * 0.22, y - n * 0.22, n * 0.44]) {
                p.icon(x - 18., y - 18., 2, 36., p.pal.muted);
            }
            return;
        };
        let key = format!("{}-{i}", e.sha256);
        if !self.models.contains_key(&key) {
            let Ok(bytes) = STANDARD.decode(s) else {
                return;
            };
            let Ok(m) = Model::load(&bytes) else { return };
            self.models.insert(key.clone(), m);
        }
        let k = (n * p.scale).round().clamp(32., 520.) as u32;
        let mut img = Pixmap::new(k, k).unwrap();
        let t = self.frame as f32 / 30.;
        let angle = if n < 124. { 0. } else { self.spin };
        let mut pose = Pose {
            yaw: yaw + angle,
            turn: (self.spin_target - angle).clamp(-0.8, 0.8),
            time: t,
            walk: if n < 124. {
                0.
            } else {
                (self.spin_target - angle).abs().min(0.7)
            },
            phase: t * 9.,
            blink: (1. - (t % 4.3 - 2.6).abs() * 9.).max(0.),
            ..Default::default()
        };
        let role = self.models[&key].pet;
        if role == veyra_scene::SEMYON {
            if self.page != 3 || n < 124. {
                pose.sit = 1.;
                pose.tongue = 1.;
                pose.blink = pose.blink.max(0.41);
            }
            pose.yaw -= 0.38;
        }
        if self.page == 3 && n > 124. {
            if let Some(start) = self.trick_started {
                let elapsed = start.elapsed().as_secs_f32();
                if elapsed <= 3.25 {
                    let base = pose.yaw;
                    pose = veyra_scene::trick(role, elapsed / 3.25);
                    pose.yaw += base;
                }
            }
        }
        self.renderer.render(
            &self.models[&key],
            pose,
            k as usize,
            if k > 330 && !self.models[&key].sphynx {
                1
            } else {
                2
            },
            img.data_mut(),
        );
        p.a.blit(&img, x - n * 0.5, y - n * 0.5, n);
    }
    fn rail(&self, p: &mut Paint, a: &App) {
        let t = |r, e| a.tr(r, e);
        let h = p.height;
        p.a.rect(0., 0., 232., h, 0., p.pal.rail);
        p.a.rect(231., 0., 1., h, 0., p.pal.line);
        let old = p.a.t;
        p.a.t = old.pre_translate(24., 24.).pre_scale(0.5, 0.5);
        brand(&mut p.a);
        p.a.t = old;
        p.text(68., 23., 126., "Tesseloft", 21, p.pal.text, true);
        p.text(
            24.,
            88.,
            160.,
            t("Рабочий стол", "Desktop"),
            13,
            p.pal.muted,
            false,
        );
        p.text(
            24.,
            300.,
            160.,
            t("Приложение", "Application"),
            13,
            p.pal.muted,
            false,
        );
        let total = a.profile.plugins.len();
        let ups = a.entries.keys().filter(|k| a.update(k)).count();
        for (i, label) in [
            t("Главная", "Home"),
            t("Магазин", "Store"),
            t("Установленные", "Installed"),
            t("Настройка модулей", "Customize"),
            t("Общие настройки", "Preferences"),
            t("Диагностика", "Diagnostics"),
        ]
        .iter()
        .enumerate()
        {
            let y = if i < 4 {
                116. + 40. * i as f32
            } else {
                328. + 40. * (i - 4) as f32
            };
            let selected = i == self.page;
            let hover = p.hit([12., y, 208., 36.], Action::Page(i));
            if selected || hover {
                p.a.rect(
                    12.,
                    y,
                    208.,
                    36.,
                    8.,
                    if selected {
                        p.pal.tint
                    } else {
                        blend(p.pal.rail, p.pal.tint, 0.66)
                    },
                );
            }
            if selected {
                p.a.rect(12., y + 10., 3., 16., 1.5, p.pal.accent);
            }
            p.icon(
                24.,
                y + 9.,
                i,
                18.,
                if selected { p.pal.text } else { p.pal.muted },
            );
            p.text(
                52.,
                y + 7.,
                160.,
                *label,
                14,
                if selected { p.pal.text } else { p.pal.sub },
                selected,
            );
            if i == 2 || i == 1 && ups > 0 {
                p.center(
                    [184., y, 28., 36.],
                    if i == 2 { total } else { ups }.to_string(),
                    13,
                    if i == 2 { p.pal.muted } else { p.pal.accent },
                    false,
                );
            }
        }
        p.a.rect(24., h - 96., 184., 1., 0., p.pal.line);
        let status = if a.profile.paused {
            t("На паузе", "Paused")
        } else {
            t("Работает", "Running")
        };
        p.a.dot(
            28.,
            h - 63.,
            4.,
            if a.profile.paused {
                p.pal.accent
            } else {
                p.pal.green
            },
        );
        p.text(44., h - 74., 158., status, 14, p.pal.sub, true);
        p.text(
            24.,
            h - 44.,
            184.,
            format!("Tesseloft {}    /    x64", version()),
            12,
            p.pal.muted,
            false,
        );
    }
    fn hero(&mut self, p: &mut Paint, e: &Entry, a: &App, y: f32, w: f32, home: bool) {
        let t = |r, e| a.tr(r, e);
        let m = &e.manifest;
        let id = &m.id;
        let x = X + 28.;
        let tw = w * 0.445;
        p.a.rect(X, y, w, 316., 16., 0xe9e7df);
        let dark = 0x242522;
        let gray = 0x54574e;
        p.icon(x, y + 31., 7, 18., gray);
        p.text(
            x + 26.,
            y + 30.,
            tw - 36.,
            m.category.get(a.profile.en),
            14,
            gray,
            false,
        );
        p.text(x, y + 60., tw, super::display_name(m), 36, dark, true);
        p.txt(
            [x, y + 132., tw - 16., 92.],
            m.description.get(a.profile.en),
            16,
            gray,
            false,
            DT_WORDBREAK,
        );
        let r = [x, y + 244., 180., 44.];
        let mut label = t("Установить", "Install");
        let mut act = Action::Install(id.clone());
        if home {
            label = t("Открыть магазин", "Browse store");
            act = Action::Page(1);
        } else if m.check(build(), &version()).is_err() {
            label = t("Несовместимо", "Incompatible");
            act = Action::Page(5);
        } else if a.update(id) {
            label = t("Обновить", "Update");
        } else if a.profile.plugins.contains_key(id) {
            label = t("Установлено", "Installed");
            act = Action::Page(2);
        }
        let hover = p.hit(r, act);
        p.a.rect(
            r[0],
            r[1],
            r[2],
            r[3],
            9.,
            if hover { 0x454640 } else { dark },
        );
        p.center([x + 4., r[1], 144., 44.], label, 15, 0xfaf9f6, true);
        p.icon(x + 144., y + 257., 9, 18., 0xfaf9f6);
        let area = w * 0.51;
        if id == "glowdock" {
            crate::dock::hero(
                p,
                [X + w - area, y + 12., area - 12., 292.],
                e,
                0,
                &mut self.images,
            );
            return;
        }
        let cx = X + w - area * 0.52;
        let unit = area.min(460.);
        let many = e
            .previews
            .iter()
            .any(|pr| pr.frames == 0 && pr.strips.len() >= 5);
        if many {
            let unit = unit.min(386.);
            self.animal(p, e, 1, [cx - unit * 0.315, y + 93., unit * 0.43], 0.77);
            self.animal(p, e, 0, [cx, y + 80., unit * 0.45], 0.33);
            self.animal(p, e, 2, [cx + unit * 0.308, y + 99., unit * 0.46], -0.83);
            if e.previews
                .iter()
                .any(|pr| pr.frames == 0 && pr.strips.len() >= 6)
            {
                for (i, x, yaw) in [(4, -0.31, 0.65), (5, 0., -0.12), (3, 0.30, -0.3)] {
                    self.animal(p, e, i, [cx + unit * x, y + 218., unit * 0.48], yaw);
                }
            } else {
                self.animal(p, e, 4, [cx - unit * 0.172, y + 212., unit * 0.58], 0.74);
                self.animal(p, e, 3, [cx + unit * 0.18, y + 212., unit * 0.59], 0.05);
            }
        } else {
            self.animal(p, e, 1, [cx - unit * 0.311, y + 117., unit * 0.538], 0.68);
            self.animal(p, e, 2, [cx + unit * 0.295, y + 132., unit * 0.52], -0.78);
            self.animal(p, e, 0, [cx - unit * 0.013, y + 194., unit * 0.64], 0.45);
        }
        let hot = p.hit([X + w - area, y, area, 316.], Action::Spin);
        if hot {
            let (mx, my) = p.mouse;
            for i in 1..10 {
                let k = i as f32 * 0.1;
                p.a.dot(
                    mx + (cx - mx) * k,
                    my + (y + 160. - my) * k * k,
                    2. - k,
                    0x88676861,
                );
            }
        }
    }
    fn store(&mut self, p: &mut Paint, a: &App, mut y: f32, w: f32) -> f32 {
        let t = |r, e| a.tr(r, e);
        if let Some(c) = &a.catalog {
            for e in &c.entries {
                self.hero(p, e, a, y, w, false);
                y += 340.;
                let labels = [
                    (t("Версия", "Version"), e.manifest.version.to_string()),
                    (
                        t("Размер пакета", "Download size"),
                        format!("{:.2} MiB", e.size as f32 / 1048576.),
                    ),
                    ("Windows", "10 / 11   ·   x64".to_owned()),
                    (
                        t("Версия ядра", "Core version"),
                        format!("≥ {}", e.manifest.min_core),
                    ),
                ];
                for (i, (k, v)) in labels.iter().enumerate() {
                    let x = X + i as f32 * (w * 0.25);
                    if i > 0 {
                        p.a.rect(x - 16., y + 4., 1., 40., 0., p.pal.line);
                    }
                    p.text(x, y, w * 0.25 - 24., *k, 13, p.pal.muted, false);
                    p.text(x, y + 24., w * 0.25 - 24., v, 16, p.pal.text, true);
                }
                y += 76.;
                p.a.rect(X, y, w, 1., 0., p.pal.line);
                y += 24.;
                p.icon(X, y + 1., 8, 18., p.pal.sub);
                p.text(
                    X + 28.,
                    y - 1.,
                    w - 232.,
                    t("Подпись каталога проверена", "Catalog signature verified"),
                    14,
                    p.pal.sub,
                    false,
                );
                p.text(
                    X + 28.,
                    y + 22.,
                    w - 232.,
                    if TEST && !a.catalog.as_ref().is_some_and(|c| c.online) {
                        t("Локальный каталог", "Offline catalog")
                    } else {
                        "GitHub Releases"
                    },
                    13,
                    p.pal.muted,
                    false,
                );
                if TEST
                    && (a.dir.join("update-fixture").exists() || a.dir.ends_with("update-fixture"))
                {
                    p.btn(
                        [X + w - 172., y, 172., 40.],
                        if a.dir.ends_with("update-fixture") {
                            t("Основной каталог", "Base catalog")
                        } else {
                            t("Тест обновления", "Test update")
                        },
                        false,
                        Action::Fixture,
                    );
                }
                y += 72.;
            }
        } else {
            p.text(
                X,
                y,
                w,
                if a.progress.is_some() {
                    t("Загрузка каталога", "Loading catalog")
                } else {
                    t("Каталог недоступен", "Catalog unavailable")
                },
                21,
                p.pal.text,
                true,
            );
            p.txt(
                [X, y + 56., w, 100.],
                a.dir.display().to_string(),
                14,
                p.pal.sub,
                false,
                DT_WORDBREAK,
            );
            y += 156.;
        }
        y
    }

    fn installed(&mut self, p: &mut Paint, a: &App, mut y: f32, w: f32, home: bool) -> f32 {
        let t = |r, e| a.tr(r, e);
        let en = a.profile.en;
        if home {
            let nums = [
                a.running.len(),
                a.profile.plugins.len(),
                a.entries.keys().filter(|id| a.update(id)).count(),
            ];
            for (i, key) in [
                t("Активно", "Active"),
                t("Установлено", "Installed"),
                t("Обновления", "Updates"),
            ]
            .iter()
            .enumerate()
            {
                let x = X + i as f32 * (w / 3.);
                p.text(x, y, w / 3. - 28., *key, 14, p.pal.muted, false);
                p.text(
                    x,
                    y + 20.,
                    96.,
                    nums[i].to_string(),
                    30,
                    if i == 2 && nums[i] > 0 {
                        p.pal.accent
                    } else {
                        p.pal.text
                    },
                    false,
                );
            }
            y += 84.;
            p.a.rect(X, y, w, 1., 0., p.pal.line);
            y += 28.;
            p.text(
                X,
                y,
                w,
                if a.profile.plugins.is_empty() {
                    t("Первый модуль", "Your first module")
                } else {
                    t("Мои модули", "My modules")
                },
                20,
                p.pal.text,
                true,
            );
            y += 48.;
        }
        if a.profile.plugins.is_empty() {
            if let Some(e) = a.catalog.as_ref().and_then(|c| c.entries.first()) {
                self.hero(p, e, a, y, w, true);
                return y + 340.;
            }
            p.text(
                X,
                y,
                w,
                t("Нет установленных модулей", "No modules installed"),
                18,
                p.pal.sub,
                false,
            );
            p.btn(
                [X, y + 56., 176., 40.],
                t("Открыть магазин", "Browse store"),
                true,
                Action::Page(1),
            );
            return y + 112.;
        }
        for (id, r) in &a.profile.plugins {
            let entry = a.entries.get(id);
            let row = if home { 220. } else { 268. };
            p.card(X, y, w, row);
            let name = entry.map_or(id.as_str(), |e| super::display_name(&e.manifest));
            let x = X + 24.;
            let right = X + w - 24.;
            let tx = x + 200.;
            if let Some(e) = entry {
                p.a.rect(x, y + 24., 176., 172., 12., p.pal.stage);
                let i = e
                    .previews
                    .first()
                    .and_then(|pr| r.values.get(&pr.setting))
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                if id == "glowdock" {
                    crate::dock::hero(p, [x, y + 24., 176., 172.], e, i, &mut self.images);
                    p.hit([x, y + 24., 176., 172.], Action::Settings(id.clone()));
                } else {
                    self.animal(p, e, i, [x + 88., y + 108., 190.], 0.55);
                    p.hit([x, y + 24., 176., 172.], Action::Spin);
                }
                p.toggle(right - 44., y + 32., r.enabled, Action::Enable(id.clone()));
            }
            p.text(tx, y + 24., w - 344., name, 24, p.pal.text, true);
            let running = a.running.contains_key(id);
            let status = if running {
                t("Работает", "Running")
            } else if r.enabled {
                t("На паузе", "Paused")
            } else if entry.is_none() {
                t("Не прошёл проверку", "Verification failed")
            } else {
                t("Отключён", "Disabled")
            };
            p.a.dot(
                tx + 4.,
                y + 81.,
                3.5,
                if running { p.pal.green } else { p.pal.muted },
            );
            p.text(
                tx + 16.,
                y + 70.,
                w - 300.,
                format!("{status}    ·    {}", r.version),
                14,
                p.pal.sub,
                false,
            );
            if let Some(e) = entry {
                if let Some(pr) = e.previews.first() {
                    if let Some(choice) = e.manifest.settings.iter().find(|s| s.key == pr.setting) {
                        if let Kind::Choice { options } = &choice.kind {
                            if let Some(value) = r
                                .values
                                .get(&choice.key)
                                .and_then(Value::as_u64)
                                .and_then(|v| options.get(v as usize))
                            {
                                p.text(
                                    tx,
                                    y + 100.,
                                    w - 280.,
                                    format!("{}    /    {}", choice.label.get(en), value.get(en)),
                                    14,
                                    p.pal.muted,
                                    false,
                                );
                            }
                        }
                    }
                }
                p.btn(
                    [tx, y + 152., 144., 40.],
                    t("Настроить", "Configure"),
                    !a.update(id),
                    Action::Settings(id.clone()),
                );
            }
            if a.update(id) {
                p.btn(
                    [tx + 156., y + 152., 128., 40.],
                    t("Обновить", "Update"),
                    true,
                    Action::Install(id.clone()),
                );
            }
            if !home {
                p.a.rect(x, y + 216., w - 48., 1., 0., p.pal.line);
                if let Some(v) = &r.previous {
                    let hit = p.hit([x, y + 224., 220., 36.], Action::Rollback(id.clone()));
                    p.text(
                        x,
                        y + 231.,
                        228.,
                        format!("{} {v}", t("Откат на", "Roll back to")),
                        14,
                        if hit { p.pal.accent } else { p.pal.sub },
                        true,
                    );
                }
                let hit = p.hit(
                    [right - 100., y + 224., 100., 36.],
                    Action::Remove(id.clone()),
                );
                p.center(
                    [right - 88., y + 224., 88., 36.],
                    t("Удалить", "Remove"),
                    14,
                    if hit { p.pal.text } else { p.pal.red },
                    false,
                );
            }
            y += row + 16.;
        }
        if home {
            p.btn(
                [X, y + 8., 184., 40.],
                t("Открыть магазин", "Browse store"),
                false,
                Action::Page(1),
            );
            y += 60.;
        }
        y
    }
    fn controls(&mut self, p: &mut Paint, a: &App, mut y: f32, w: f32) -> f32 {
        let t = |r, e| a.tr(r, e);
        let en = a.profile.en;
        let Some(e) = a
            .entries
            .get(&self.selected)
            .or_else(|| a.entries.values().next())
        else {
            return self.installed(p, a, y, w, false);
        };
        let id = &e.manifest.id;
        self.selected = id.to_owned();
        if id == "glowdock" {
            return crate::dock::controls(self, p, a, e, X, y, w);
        }
        let r = &a.profile.plugins[id];
        let values = e.manifest.normalize(&r.values);
        if a.entries.len() > 1 {
            p.btn(
                [X, y, 176., 36.],
                t("Сменить модуль", "Switch module"),
                false,
                Action::Page(2),
            );
            y += 52.;
        }
        let width = (w * 0.36).clamp(244., 320.);
        let x = X + width + 28.;
        let q = w - width - 28.;
        let right = X + w;
        let pick = |k: usize| {
            e.previews
                .get(k)
                .and_then(|pr| values.get(&pr.setting))
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize
        };
        let preview_height = width + 12.;
        p.a.rect(X, y, width, preview_height, 16., 0xe9e7df);
        p.text(
            X + 20.,
            y + 16.,
            width - 40.,
            t("Предпросмотр", "Preview"),
            13,
            0x50514e,
            true,
        );
        self.animal(
            p,
            e,
            pick(0),
            [X + width / 2., y + width * 0.50, width * 0.98],
            0.57,
        );
        self.icon_png(
            p,
            e,
            pick(1),
            [X + width * 0.795, y + width * 0.624, width * 0.14],
        );
        p.hit([X, y, width, preview_height], Action::Spin);
        p.center(
            [X, y + preview_height - 42., width, 28.],
            t("Потяните, чтобы повернуть", "Drag to rotate"),
            13,
            0x595953,
            false,
        );
        p.text(
            X,
            y + preview_height + 24.,
            width - 68.,
            super::display_name(&e.manifest),
            18,
            p.pal.text,
            true,
        );
        p.toggle(
            X + width - 44.,
            y + preview_height + 24.,
            r.enabled,
            Action::Enable(id.clone()),
        );
        p.text(
            X,
            y + preview_height + 56.,
            width,
            if a.running.contains_key(id) {
                t("Модуль работает", "Module running")
            } else if r.enabled {
                t("На паузе", "Paused")
            } else {
                t("Модуль отключён", "Module disabled")
            },
            14,
            p.pal.sub,
            false,
        );
        for (i, c) in e.manifest.commands.iter().enumerate() {
            p.btn(
                [X, y + preview_height + 100. + i as f32 * 48., width, 40.],
                c.label.get(en),
                false,
                Action::Command(c.id.clone()),
            );
        }
        let mut bottom = y + preview_height + 100. + e.manifest.commands.len() as f32 * 48.;
        let role = self
            .models
            .get(&format!("{}-{}", e.sha256, pick(0)))
            .map(|m| m.pet);
        let trick = match role {
            Some(veyra_scene::KSAVI) => Some(t("Странный сон Ксави", "Ksavi’s unusual nap")),
            Some(veyra_scene::CHIPSIK) => Some(t("Погоня за хвостом", "Chase tail")),
            Some(veyra_scene::SEMYON) => Some(t("Показать язык", "Stick tongue out")),
            _ => None,
        };
        if let Some(label) = trick {
            p.btn([X, bottom, width, 40.], label, false, Action::PlayTrick);
            bottom += 48.;
        }
        let group = |s: &Setting| {
            s.group
                .clone()
                .map(|g| g.get(en).to_owned())
                .unwrap_or_else(|| t("Параметры", "Options").to_owned())
        };
        let mut tabs = vec![];
        for s in &e.manifest.settings {
            let tab = group(s);
            if !tabs.contains(&tab) {
                tabs.push(tab);
            }
        }
        if self.group >= tabs.len() {
            self.group = 0;
        }
        if tabs.len() > 1 {
            p.a.rect(x, y, q, 44., 10., p.pal.rail);
            let span = (q - 8.) / tabs.len() as f32;
            for (i, k) in tabs.iter().enumerate() {
                let r = [x + 4. + i as f32 * span, y + 4., span, 36.];
                let hover = p.hit(r, Action::Section(i));
                let chosen = self.group == i;
                if chosen || hover {
                    p.a.rect(
                        r[0],
                        r[1],
                        r[2],
                        r[3],
                        7.,
                        if chosen { p.pal.button } else { p.pal.tint },
                    );
                }
                p.center(
                    r,
                    k,
                    14,
                    if chosen { p.pal.text } else { p.pal.sub },
                    chosen,
                );
            }
            y += 60.;
        }
        for s in &e.manifest.settings {
            if tabs.get(self.group) != Some(&group(s)) {
                continue;
            }
            let v = &values[&s.key];
            let label = s.label.get(en);
            let is_models = e
                .previews
                .iter()
                .any(|pr| pr.setting == s.key && pr.frames == 0);
            let is_cursors = e
                .previews
                .iter()
                .any(|pr| pr.setting == s.key && pr.frames == 1);
            let h = match &s.kind {
                Kind::Toggle => 56.,
                Kind::Range { .. } => 80.,
                Kind::Choice { .. } if is_models => 140.,
                Kind::Choice { .. } if is_cursors => 112.,
                Kind::Choice { .. } => 64.,
                _ => 96.,
            };
            if y + h > 0. && y < p.height {
                match &s.kind {
                    Kind::Toggle => {
                        p.text(x, y + 16., q - 60., label, 15, p.pal.text, false);
                        p.toggle(
                            right - 44.,
                            y + 16.,
                            v == true,
                            Action::Set(s.key.clone(), json!(v != true)),
                        );
                    }
                    Kind::Range { min, max, step } => {
                        let n = v.as_i64().unwrap() as i32;
                        p.text(x, y + 12., q - 72., label, 14, p.pal.text, false);
                        p.a.rect(right - 52., y + 10., 52., 26., 6., p.pal.button);
                        p.center(
                            [right - 52., y + 10., 52., 26.],
                            n.to_string(),
                            14,
                            p.pal.text,
                            true,
                        );
                        let len = q - 16.;
                        let tx = x + 8.;
                        let k = (n - min) as f32 / (max - min).max(1) as f32;
                        p.a.rect(tx, y + 51., len, 4., 2., p.pal.line);
                        if k > 0. {
                            p.a.rect(tx, y + 51., len * k, 4., 2., p.pal.accent);
                        }
                        p.a.dot(tx + len * k, y + 53., 8., p.pal.accent);
                        p.a.dot(tx + len * k, y + 53., 3., p.pal.bg);
                        p.hit(
                            [tx, y + 37., len, 32.],
                            Action::Slider(s.key.clone(), *min, *max, *step),
                        );
                    }
                    Kind::Choice { options } if is_models || is_cursors => {
                        p.text(x, y + 10., q, label, 14, p.pal.text, false);
                        let gap = 8.;
                        let span = (q - gap * (options.len() - 1) as f32) / options.len() as f32;
                        for (i, option) in options.iter().enumerate() {
                            let tx = x + i as f32 * (span + gap);
                            let rect = [tx, y + 40., span, h - 52.];
                            let hot = p.hit(rect, Action::Set(s.key.clone(), json!(i)));
                            let on = v == i;
                            p.a.rect(
                                tx,
                                y + 40.,
                                span,
                                h - 52.,
                                10.,
                                if on { p.pal.accent } else { p.pal.line },
                            );
                            p.a.rect(
                                tx + 1.5,
                                y + 41.5,
                                span - 3.,
                                h - 55.,
                                8.5,
                                if on || hot { p.pal.button } else { p.pal.card },
                            );
                            if is_models {
                                self.animal(p, e, i, [tx + span / 2., y + 69., 72.], 0.54);
                            } else if !self.icon_png(p, e, i, [tx + span / 2. - 14., y + 45., 28.])
                            {
                                p.icon(tx + span / 2. - 9., y + 50., 11, 18., p.pal.muted);
                            }
                            p.center(
                                [tx + 2., y + h - 40., span - 4., 24.],
                                option.get(en),
                                if is_models && span >= 71. { 13 } else { 12 },
                                if on { p.pal.accent } else { p.pal.sub },
                                on,
                            );
                        }
                    }
                    Kind::Choice { options } => {
                        let i = v.as_u64().unwrap() as usize;
                        p.text(x, y + 20., q - 166., label, 14, p.pal.text, false);
                        p.btn(
                            [right - 144., y + 12., 144., 40.],
                            &format!("{}    ▾", options[i].get(en)),
                            false,
                            Action::Pick(s.clone()),
                        );
                    }
                    Kind::Text | Kind::File => {
                        p.text(x, y + 12., q, label, 14, p.pal.text, false);
                        let val = v.as_str().unwrap_or_default();
                        let show = if val.is_empty() {
                            if matches!(s.kind, Kind::File) {
                                t("Выбрать файл", "Choose file")
                            } else {
                                t("Добавить исключения…", "Exclude apps…")
                            }
                        } else {
                            val.rsplit('\\').next().unwrap_or(val)
                        };
                        p.btn([x, y + 40., q, 40.], show, false, Action::Pick(s.clone()));
                    }
                }
                p.a.rect(x, y + h - 1., q, 1., 0., p.pal.line);
            }
            y += h;
        }
        y.max(bottom) + 16.
    }

    fn prefs(&self, p: &mut Paint, a: &App, y: f32, w: f32) -> f32 {
        let t = |r, e| a.tr(r, e);
        let right = X + w;
        p.card(X, y, w, 328.);
        for (i, (label, hint)) in [
            (
                t("Светлая тема", "Light theme"),
                t(
                    "Оформление всех разделов Tesseloft",
                    "Applies throughout Tesseloft",
                ),
            ),
            (
                t("Язык", "Language"),
                t("Подписи и элементы управления", "Labels and controls"),
            ),
            (
                t("Масштаб", "Scale"),
                t("С учётом DPI монитора", "Relative to display DPI"),
            ),
            (
                t("Пауза эффектов", "Pause effects"),
                t("Сохраняет выбор модулей", "Keep enabled modules selected"),
            ),
        ]
        .iter()
        .enumerate()
        {
            let top = y + 4. + i as f32 * 80.;
            p.text(X + 24., top + 15., w * 0.40, *label, 16, p.pal.text, true);
            p.text(X + 24., top + 41., w * 0.40, *hint, 13, p.pal.muted, false);
            if i > 0 {
                p.a.rect(X + 24., top, w - 48., 1., 0., p.pal.line);
            }
            match i {
                0 => p.toggle(right - 68., top + 28., a.profile.light, Action::Theme),
                1 => p.btn(
                    [right - 200., top + 20., 176., 40.],
                    t("Русский    /    EN", "English    /    RU"),
                    false,
                    Action::Language,
                ),
                2 => {
                    for (j, k) in [1, 0, 2, 3, 4].iter().enumerate() {
                        p.btn(
                            [right - 376. + j as f32 * 72., top + 22., 64., 36.],
                            &format!("{}%", (SCALES[*k] * 100.).round()),
                            a.profile.scale == *k,
                            Action::Scale(*k),
                        );
                    }
                }
                _ => p.toggle(right - 68., top + 28., a.profile.paused, Action::Pause),
            }
        }
        let y = if crate::update::ENABLED {
            p.card(X, y + 344., w, 76.);
            p.text(
                X + 24.,
                y + 359.,
                w - 290.,
                &format!("Tesseloft {}", version()),
                16,
                p.pal.text,
                true,
            );
            p.text(
                X + 24.,
                y + 385.,
                w - 290.,
                "GitHub Releases   /   Ed25519",
                13,
                p.pal.muted,
                false,
            );
            let label = if a.updates.downloading {
                t("Скачивание…", "Downloading…")
            } else if a.updates.busy() {
                t("Проверка…", "Checking…")
            } else {
                t("Проверить обновления", "Check for updates")
            };
            p.btn(
                [right - 248., y + 362., 224., 40.],
                label,
                true,
                Action::UpdateCore,
            );
            y + 92.
        } else {
            y
        };
        p.text(
            X,
            y + 368.,
            w,
            t("Управление из трея", "Tray controls"),
            18,
            p.pal.text,
            true,
        );
        p.txt([X,y+412.,w,80.],t("Закройте окно, чтобы оставить эффекты включёнными. Для выхода нажмите правой кнопкой на значок Tesseloft в трее и выберите «Выход».","Close this window to keep effects active. To quit, right-click Tesseloft in the system tray and choose Exit."),15,p.pal.sub,false,DT_WORDBREAK);
        y + 504.
    }
    fn diagnostics(&self, p: &mut Paint, a: &App, y: f32, w: f32) -> f32 {
        let t = |r, e| a.tr(r, e);
        p.card(X, y, w, 232.);
        for (i, (k, v)) in [
            (
                t("Система", "System"),
                format!("Windows {}    /    x64", build()),
            ),
            (
                t("Ядро", "Core"),
                format!("Tesseloft {}    /    API {}", version(), veyra_sdk::API),
            ),
            (
                t("Источник", "Source"),
                if TEST && !a.catalog.as_ref().is_some_and(|c| c.online) {
                    t(
                        "Локальный каталог    /    Ed25519",
                        "Local catalog    /    Ed25519",
                    )
                    .to_owned()
                } else {
                    "GitHub Releases".into()
                },
            ),
            (t("Профиль", "Profile"), a.root.display().to_string()),
        ]
        .iter()
        .enumerate()
        {
            let top = y + 4. + i as f32 * 56.;
            if i > 0 {
                p.a.rect(X + 24., top, w - 48., 1., 0., p.pal.line);
            }
            p.text(X + 24., top + 16., 144., *k, 14, p.pal.sub, false);
            p.text(X + 184., top + 16., w - 204., v, 14, p.pal.text, false);
        }
        p.text(
            X,
            y + 268.,
            w,
            t("Восстановление", "Recovery"),
            18,
            p.pal.text,
            true,
        );
        p.text(
            X,
            y + 304.,
            w - 256.,
            t(
                "Отключить модули и вернуть указатели Windows",
                "Disable modules and restore Windows cursors",
            ),
            14,
            p.pal.sub,
            false,
        );
        p.btn(
            [X + w - 228., y + 278., 228., 40.],
            t("Вернуть вид Windows", "Restore appearance"),
            false,
            Action::Restore,
        );
        p.a.rect(X, y + 360., w, 1., 0., p.pal.line);
        p.text(
            X,
            y + 388.,
            w,
            t("События сеанса", "Session events"),
            18,
            p.pal.text,
            true,
        );
        let mut v = y + 432.;
        if a.errors.is_empty() {
            p.text(
                X,
                v,
                w,
                t("Ошибок нет", "No errors reported"),
                14,
                p.pal.green,
                false,
            );
        }
        for msg in &a.errors {
            p.txt([X, v, w, 64.], msg, 14, p.pal.red, false, DT_WORDBREAK);
            v += 68.;
        }
        v + 48.
    }
    pub fn render(&mut self, a: &App, w: u32, h: u32, dpi: f32) -> Vec<u8> {
        self.scale = (dpi * SCALES[a.profile.scale])
            .min(w as f32 / 992.)
            .min(h as f32 / 562.);
        self.spin += (self.spin_target - self.spin) * 0.43;
        let mut p = Paint::new(w, h, self.scale, a.profile.light, self.mouse);
        let width = p.width - X - 32.;
        let right = X + width;
        let y = 28. - self.scroll;
        let t = |r, e| a.tr(r, e);
        self.rail(&mut p, a);
        let title = if self.page == 3 && self.selected == "glowdock" {
            t("Конструктор панели", "Dock studio")
        } else {
            [
                t("Главная", "Home"),
                t("Магазин", "Store"),
                t("Установленные", "Installed"),
                t("Настройка модулей", "Customize modules"),
                t("Общие настройки", "Preferences"),
                t("Диагностика", "Diagnostics"),
            ][self.page]
        };
        p.text(X, y, width - 264., title, 30, p.pal.text, true);
        match self.page {
            0 => p.btn(
                [right - 168., y + 4., 168., 36.],
                if a.profile.paused {
                    t("Продолжить", "Resume")
                } else {
                    t("Пауза эффектов", "Pause effects")
                },
                false,
                Action::Pause,
            ),
            1 => {
                p.btn([right - 40., y + 4., 40., 36.], "", false, Action::Refresh);
                p.icon(right - 29., y + 13., 6, 18., p.pal.text);
                if TEST && !crate::update::ENABLED {
                    p.center(
                        [right - 208., y + 4., 160., 36.],
                        t("Тестовый режим", "Test mode"),
                        14,
                        p.pal.muted,
                        false,
                    );
                }
            }
            2 => p.btn(
                [right - 144., y + 4., 144., 36.],
                t("В магазин", "Browse store"),
                false,
                Action::Page(1),
            ),
            3 => p.center(
                [right - 232., y + 4., 232., 36.],
                t("Сохраняется автоматически", "Changes saved automatically"),
                13,
                p.pal.muted,
                false,
            ),
            _ => (),
        }
        let mut top = y + 72.;
        if let Some(progress) = a.progress {
            p.a.rect(X, top, width, 4., 2., p.pal.line);
            p.a.rect(
                X,
                top,
                width * progress.max(1) as f32 / 100.,
                4.,
                2.,
                p.pal.accent,
            );
            p.text(
                X,
                top + 12.,
                width,
                format!(
                    "{}    {progress}%",
                    t("Загрузка и проверка", "Download and verification")
                ),
                13,
                p.pal.sub,
                false,
            );
            top += 48.;
        } else if !a.notice.is_empty() {
            p.a.rect(X, top, width, 40., 8., p.pal.tint);
            p.text(
                X + 16.,
                top + 9.,
                width - 60.,
                &a.notice,
                14,
                p.pal.text,
                false,
            );
            p.icon(right - 32., top + 11., 10, 18., p.pal.muted);
            p.hit([X, top, width, 40.], Action::Clear);
            top += 56.;
        }
        let end = match self.page {
            0 | 2 => self.installed(&mut p, a, top, width, self.page == 0),
            1 => self.store(&mut p, a, top, width),
            3 => self.controls(&mut p, a, top, width),
            4 => self.prefs(&mut p, a, top, width),
            _ => self.diagnostics(&mut p, a, top, width),
        };
        self.max_scroll = (end + self.scroll + 20. - p.height).max(0.);
        if self.max_scroll > 0. {
            let sh = p.height * p.height / (p.height + self.max_scroll);
            p.a.rect(
                p.width - 8.,
                self.scroll / self.max_scroll * (p.height - sh),
                4.,
                sh,
                2.,
                p.pal.muted,
            );
        }
        if let Some(h) = self.focus.and_then(|i| p.hits.get(i)) {
            let [x, y, w, h] = h.r;
            p.a.line(x + 6., y + h - 1., x + w - 6., y + h - 1., p.pal.accent, 2.);
        }
        let (pixels, hits) = p.finish();
        self.hits = hits;
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaled_install_hit_target() {
        let base = std::env::temp_dir().join(format!(
            "veyra-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        let mut app = App::load(base.clone(), base.clone()).unwrap();
        let bytes = include_bytes!("../../catalog/plugins.json");
        let cat: veyra_sdk::Catalog = serde_json::from_slice(bytes).unwrap();
        app.catalog = Some(Signed {
            online: false,
            dock: None,
            bytes: bytes.to_vec(),
            signature: include_str!("../../catalog/plugins.json.sig").into(),
            entries: cat.plugins,
        });
        let mut ui = Ui::default();
        ui.goto(1);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (w, h) = ((1080. * scale) as u32, (700. * scale) as u32);
            let pixels = ui.render(&app, w, h, scale);
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            assert_eq!(
                ui.hit(370. * scale, 360. * scale).unwrap().action,
                Action::Install("cursortails".into())
            );
        }
        drop(app);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
