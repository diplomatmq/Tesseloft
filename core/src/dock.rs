//! DockGleam's embedded settings page. The plugin never opens a separate editor.
use super::*;
use glowdock::{design::*, draw};
use veyra_sdk::{Entry, Values};

use paint::Paint;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Theme(usize),
    Undo,
    Save,
    Copy,
    Load(String),
    Import,
    Export,
    Color(String),
    Add(bool),
    Delete(usize),
    Move(usize, i32),
    Group(usize),
    Restore,
}

unsafe fn dialog(hwnd: HWND, save: bool, all: bool) -> Option<PathBuf> {
    let mut of: OPENFILENAMEW = zeroed();
    let mut buf = [0; 4096];
    let filter = wide_str(if all {
        "Файлы и приложения\0*.*\0"
    } else {
        "DockGleam (*.json)\0*.json\0"
    });
    of.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    of.hwndOwner = hwnd;
    of.lpstrFilter = filter.as_ptr();
    of.lpstrFile = buf.as_mut_ptr();
    of.nMaxFile = 4096;
    of.Flags = OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER | OFN_NODEREFERENCELINKS;
    let ok = if save {
        of.lpstrDefExt = w!("json");
        of.Flags |= OFN_OVERWRITEPROMPT;
        GetSaveFileNameW(&mut of)
    } else {
        of.Flags |= OFN_FILEMUSTEXIST;
        GetOpenFileNameW(&mut of)
    };
    (ok != 0).then(|| {
        PathBuf::from(String::from_utf16_lossy(
            &buf[..buf.iter().position(|x| *x == 0).unwrap_or(0)],
        ))
    })
}
unsafe fn folder_dialog(hwnd: HWND) -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::*;
    let init = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    let mut buf = [0; 260];
    let info = BROWSEINFOW {
        hwndOwner: hwnd,
        lpszTitle: w!("DockGleam"),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        ..zeroed()
    };
    let item = SHBrowseForFolderW(&info);
    let ok = !item.is_null() && SHGetPathFromIDListW(item, buf.as_mut_ptr()) != 0;
    CoTaskMemFree(item.cast());
    if init >= 0 {
        CoUninitialize();
    }
    ok.then(|| {
        PathBuf::from(String::from_utf16_lossy(
            &buf[..buf.iter().position(|x| *x == 0).unwrap_or(0)],
        ))
    })
}
pub fn import(path: &Path) -> Result<Theme> {
    use std::io::Read;
    ensure!(
        path.extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("json")),
        "Ожидается .json"
    );
    let mut b = vec![];
    std::fs::File::open(path)?.take(16385).read_to_end(&mut b)?;
    Theme::parse(&b)
}
fn save(a: &mut App, t: Theme) -> Result<()> {
    t.check()?;
    a.profile.dock_themes.insert(t.name.clone(), t.style);
    a.save()?;
    a.notice = a.tr("Тема сохранена", "Theme saved").into();
    Ok(())
}
pub unsafe fn action(hwnd: HWND, a: &mut App, e: Edit) -> Result<()> {
    if e == Edit::Restore {
        return a.return_windows();
    }
    let Some(r) = a.profile.plugins.get(ID) else {
        return Ok(());
    };
    let mut v = r.values.clone();
    let mut list = pins(&v);
    let name = v["name"].as_str().unwrap_or("").trim();
    let group = v["groupname"].as_str().unwrap_or("").trim().to_owned();
    let mut changed = false;
    match e {
        Edit::Theme(i) => {
            v.extend(preset(i));
            v.insert("name".into(), json!(""));
        }
        Edit::Undo => {
            if let Some(prev) = a.undo.take() {
                a.dock_apply(prev)?;
                a.undo = None;
            }
            return Ok(());
        }
        Edit::Save => return save(a, Theme::new(name, &v)?),
        Edit::Copy => {
            let base = if name.is_empty() {
                THEMES
                    .get(number(&v, "theme"))
                    .copied()
                    .unwrap_or("DockGleam")
            } else {
                name
            };
            let mut count = 2;
            let copy = loop {
                let s = format!("{} {count}", base.chars().take(40).collect::<String>());
                if !a.profile.dock_themes.contains_key(&s) {
                    break s;
                }
                count += 1;
            };
            save(a, Theme::new(&copy, &v)?)?;
            v.insert("name".into(), json!(copy));
        }
        Edit::Load(name) => {
            if let Some(style) = a.profile.dock_themes.get(&name) {
                let t = Theme {
                    name,
                    style: style.clone(),
                }
                .validated()?;
                v.extend(t.style);
                v.insert("name".into(), json!(t.name));
            }
        }
        Edit::Export => {
            if let Some(path) = dialog(hwnd, true, false) {
                ensure!(
                    path.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("json")),
                    "Ожидается .json"
                );
                let t = Theme::new(if name.is_empty() { "DockGleam" } else { name }, &v)?;
                write(&path, &serde_json::to_vec_pretty(&t)?)?;
                a.notice = a.tr("Тема экспортирована", "Theme exported").into();
            }
        }
        Edit::Import => {
            if let Some(path) = dialog(hwnd, false, false) {
                let t = import(&path)?;
                v.extend(t.style);
                v.insert("name".into(), json!(t.name));
            }
        }
        Edit::Color(k) => {
            let mut colors = [0u32; 16];
            for (j, c) in colors.iter_mut().enumerate() {
                *c = color(&v, COLORS[j % 4]).swap_bytes() >> 8;
            }
            let mut cc = CHOOSECOLORW {
                lStructSize: size_of::<CHOOSECOLORW>() as u32,
                hwndOwner: hwnd,
                rgbResult: color(&v, &k).swap_bytes() >> 8,
                lpCustColors: colors.as_mut_ptr(),
                Flags: CC_FULLOPEN | CC_RGBINIT,
                ..zeroed()
            };
            if ChooseColorW(&mut cc) != 0 {
                v.insert(k, json!(format!("#{:06X}", cc.rgbResult.swap_bytes() >> 8)));
            }
        }
        Edit::Add(folder) => {
            if let Some(p) = if folder {
                folder_dialog(hwnd)
            } else {
                dialog(hwnd, false, true)
            } {
                list.push(Pin {
                    path: p.to_string_lossy().into_owned(),
                    group,
                });
                changed = true;
            }
        }
        Edit::Delete(j) => {
            if j < list.len() {
                list.remove(j);
                changed = true;
            }
        }
        Edit::Move(j, d) => {
            let other = (j as i32 + d) as usize;
            if j < list.len() && other < list.len() {
                list.swap(j, other);
                changed = true;
            }
        }
        Edit::Group(j) => {
            if let Some(p) = list.get_mut(j) {
                p.group = if p.group == group {
                    String::new()
                } else {
                    group
                };
                changed = true;
            }
        }
        Edit::Restore => unreachable!(),
    }
    if changed {
        v.insert("pins".into(), json!(encode(&list)?));
    }
    a.dock_apply(v)
}

fn art(p: &mut Paint, r: [f32; 4], i: usize) {
    draw::landscape(&mut p.a.p, r, p.scale, i);
}
fn fit(p: &mut Paint, pic: &tiny_skia::Pixmap, [x, y, w, h]: [f32; 4], align: usize) {
    let aspect = pic.height() as f32 / pic.width() as f32;
    let width = w.min(h / aspect);
    let offset = |s| match align {
        1 => 0.,
        2 => s,
        _ => s / 2.,
    };
    p.a.blit(
        pic,
        x + offset(w - width),
        y + (h - aspect * width) * 0.5,
        width,
    );
}
pub fn hero(
    p: &mut Paint,
    r: [f32; 4],
    e: &Entry,
    i: usize,
    cache: &mut std::collections::HashMap<String, tiny_skia::Pixmap>,
) {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let [x, y, w, h] = r;
    art(p, r, i);
    let count = if w > 200. { 3 } else { 2 };
    for j in 0..count {
        let ix = [i.min(6), 4, 2][j];
        let key = format!("{}-dock-{ix}", e.sha256);
        if !cache.contains_key(&key) {
            if let Some(pic) = e
                .previews
                .iter()
                .find(|s| s.setting == "theme")
                .and_then(|s| s.strips.get(ix))
                .and_then(|s| STANDARD.decode(s).ok())
                .and_then(|b| tiny_skia::Pixmap::decode_png(&b).ok())
            {
                cache.insert(key.clone(), pic);
            }
        }
        if let Some(pic) = cache.get(&key) {
            let dh = h * 0.72 / count as f32;
            fit(
                p,
                pic,
                [x + w * 0.035, y + h * 0.19 + dh * j as f32, w * 0.93, dh],
                0,
            );
        }
    }
}
fn btn(p: &mut Paint, r: [f32; 4], s: &str, e: Edit) {
    p.btn(r, s, false, Action::Dock(e));
}

pub fn controls(ui: &mut Ui, p: &mut Paint, a: &App, e: &Entry, x: f32, mut y: f32, w: f32) -> f32 {
    let t = |r, b| a.tr(r, b);
    let en = a.profile.en;
    let r = &a.profile.plugins[ID];
    let v = manifest().normalize(&r.values);
    let th = number(&v, "theme");
    let right = x + w;
    let bar = y;
    p.text(x, bar, w - 440., "DockGleam", 21, p.pal.text, true);
    p.toggle(x + 135., bar + 5., r.enabled, Action::Enable(ID.into()));
    p.btn(
        [right - 423., bar, 104., 34.],
        t("К модулям", "Modules"),
        false,
        Action::Page(2),
    );
    btn(
        p,
        [right - 310., bar, 125., 34.],
        t("Отменить", "Undo"),
        Edit::Undo,
    );
    btn(
        p,
        [right - 175., bar, 175., 34.],
        t("Сбросить тему", "Reset theme"),
        Edit::Theme(th),
    );
    y += 48.;
    let banner = [x, y, w, 127.];
    art(p, banner, th);
    let vertical = number(&v, "edge") > 1;
    let hover = if p.hit(banner, Action::Clear) {
        Some((((p.mouse.0 - x) / w) * 11.).max(0.) as usize)
    } else {
        None
    };
    let pic = draw::sample(&v, 1.5, hover);
    let h = 111. - (number(&v, "margin") as f32 * 0.24);
    let mut area = [x + 8., y + 6., w - 16., h];
    match number(&v, "edge") {
        0 => area[1] += 115. - h,
        2 | 3 => {
            area[3] = 122.;
            area[2] = w * 0.35;
            if v["edge"] == 3 {
                area[0] += w * 0.64;
            }
        }
        _ => (),
    }
    fit(
        p,
        &pic,
        area,
        if vertical { 0 } else { number(&v, "align") },
    );
    if vertical {
        p.center(
            [x + w * 0.28, y + 36., w * 0.44, 60.],
            t("Вертикальная панель", "Vertical dock"),
            18,
            0xffffff,
            true,
        );
    }
    y += 142.;
    let mut tabs = vec![];
    for s in &e.manifest.settings {
        if let Some(g) = s.group.as_ref() {
            if !tabs.contains(g) {
                tabs.push(g.clone())
            }
        }
    }
    if ui.group >= tabs.len() {
        ui.group = 0
    }
    let span = w / tabs.len() as f32;
    for (i, g) in tabs.iter().enumerate() {
        let tx = x + span * i as f32;
        let on = i == ui.group;
        let r = [tx, y, span, 37.];
        let hot = p.hit(r, Action::Section(i));
        if on || hot {
            p.a.rect(
                tx + 1.,
                y,
                span - 2.,
                37.,
                8.,
                if on { p.pal.button } else { p.pal.tint },
            );
        }
        p.center(
            r,
            g.get(en),
            if span < 92. {
                12
            } else if span < 104. {
                13
            } else {
                14
            },
            if on { p.pal.accent } else { p.pal.sub },
            on,
        );
    }
    y += 53.;
    let settings: Vec<_> = e
        .manifest
        .settings
        .iter()
        .filter(|s| s.group.as_ref() == tabs.get(ui.group))
        .collect();
    if ui.group == 0 {
        let width = (w - 36.) / 4.;
        for i in 0..8 {
            let tx = x + (width + 12.) * (i % 4) as f32;
            let ty = y + (i / 4) as f32 * 121.;
            let on = i == th;
            let hot = p.hit([tx, ty, width, 109.], Action::Dock(Edit::Theme(i)));
            p.a.rect(
                tx,
                ty,
                width,
                109.,
                10.,
                if on {
                    p.pal.accent
                } else if hot {
                    p.pal.sub
                } else {
                    p.pal.line
                },
            );
            p.a.rect(tx + 1.5, ty + 1.5, width - 3., 106., 9., p.pal.card);
            let rect = [tx + 6., ty + 6., width - 12., 68.];
            if i < 7 {
                art(p, rect, i);
                let mut preview = manifest().normalize(&Values::new());
                preview.extend(preset(i));
                let key = format!("preset-{i}");
                let pic = ui
                    .images
                    .entry(key)
                    .or_insert_with(|| draw::sample(&preview, 1.25, Some(4)));
                fit(p, pic, [tx + 7., ty + 13., width - 14., 58.], 0);
            } else {
                p.icon(tx + width / 2. - 14., ty + 26., 11, 28., p.pal.accent);
            }
            p.text(
                tx + 13.,
                ty + 79.,
                width - 34.,
                THEMES.get(i).copied().unwrap_or(t("С нуля", "Blank")),
                14,
                if on { p.pal.accent } else { p.pal.text },
                true,
            );
            if on {
                p.a.dot(tx + width - 17., ty + 90., 4., p.pal.accent);
            }
        }
        y += 246.;
        let label = v["name"].as_str().unwrap_or("");
        p.btn(
            [x, y, w - 467., 38.],
            if label.is_empty() {
                t("Имя пресета…", "Preset name…")
            } else {
                label
            },
            false,
            Action::Pick(settings[1].clone()),
        );
        for (i, (s, e)) in [
            (t("Сохранить", "Save"), Edit::Save),
            (t("Дубликат", "Duplicate"), Edit::Copy),
            (t("Импорт", "Import"), Edit::Import),
            (t("Экспорт", "Export"), Edit::Export),
        ]
        .into_iter()
        .enumerate()
        {
            btn(p, [right - 456. + i as f32 * 116., y, 108., 38.], s, e);
        }
        y += 52.;
        for name in a.profile.dock_themes.keys() {
            btn(p, [x, y, w, 38.], name, Edit::Load(name.clone()));
            y += 46.;
        }
        return y;
    }
    if ui.group == 5 {
        let name = v["groupname"].as_str().unwrap_or("");
        p.btn(
            [x, y, w - 422., 40.],
            if name.is_empty() {
                t("Имя группы…", "Group name…")
            } else {
                name
            },
            false,
            Action::Pick(settings[1].clone()),
        );
        btn(
            p,
            [right - 408., y, 126., 40.],
            t("+ Файл / .lnk", "+ File / .lnk"),
            Edit::Add(false),
        );
        btn(
            p,
            [right - 272., y, 106., 40.],
            t("+ Папка", "+ Folder"),
            Edit::Add(true),
        );
        p.text(
            right - 151.,
            y + 9.,
            100.,
            t("Окна", "Windows"),
            14,
            p.pal.sub,
            false,
        );
        p.toggle(
            right - 44.,
            y + 8.,
            v["running"] == true,
            Action::Set("running".into(), json!(v["running"] != true)),
        );
        y += 54.;
        p.text(x,y,w,t("Введите имя, нажмите Enter и «В группу». Повторный щелчок выведет значок из группы.","Enter a name, press Enter and choose Group. Click again to ungroup."),13,p.pal.sub,false);
        y += 33.;
        for (i, pin) in pins(&v).iter().enumerate() {
            p.a.rect(x, y, w, 1., 0., p.pal.line);
            p.text(
                x,
                y + 6.,
                w - 310.,
                format!(
                    "{}   {}",
                    title(&pin.path),
                    if pin.group.is_empty() {
                        String::new()
                    } else {
                        format!("/ {}", pin.group)
                    }
                ),
                15,
                p.pal.text,
                true,
            );
            p.text(x, y + 29., w - 310., &pin.path, 12, p.pal.muted, false);
            btn(
                p,
                [right - 294., y + 9., 99., 35.],
                if !pin.group.is_empty() && (name == pin.group || name.is_empty()) {
                    t("Из группы", "Ungroup")
                } else {
                    t("В группу", "Group")
                },
                Edit::Group(i),
            );
            for (j, (label, edit)) in [
                ("↑", Edit::Move(i, -1)),
                ("↓", Edit::Move(i, 1)),
                ("×", Edit::Delete(i)),
            ]
            .into_iter()
            .enumerate()
            {
                btn(
                    p,
                    [right - 181. + j as f32 * 63., y + 9., 54., 35.],
                    label,
                    edit,
                );
            }
            y += 56.;
        }
        return y + 8.;
    }
    if ui.group == 6 {
        btn(
            p,
            [x, y, 251., 40.],
            t("Вернуть панель Windows", "Restore Windows taskbar"),
            Edit::Restore,
        );
        p.text(
            x + 270.,
            y + 9.,
            w - 270.,
            t(
                "Быстрое восстановление   Ctrl + Alt + F11",
                "Quick restore   Ctrl + Alt + F11",
            ),
            15,
            p.pal.accent,
            true,
        );
        y += 54.;
    }
    let cw = (w - 25.) / 2.;
    for (i, s) in settings.iter().enumerate() {
        let tx = x + (cw + 25.) * (i % 2) as f32;
        let ty = y + (i / 2) as f32 * 65.;
        let value = &v[&s.key];
        let label = s.label.get(en);
        p.a.rect(tx, ty + 61., cw, 1., 0., p.pal.line);
        match &s.kind {
            veyra_sdk::Kind::Toggle => {
                p.text(tx, ty + 19., cw - 52., label, 14, p.pal.text, false);
                p.toggle(
                    tx + cw - 44.,
                    ty + 17.,
                    value == true,
                    Action::Set(s.key.clone(), json!(value != true)),
                );
            }
            veyra_sdk::Kind::Choice { options } => {
                p.text(tx, ty + 19., cw - 177., label, 14, p.pal.text, false);
                p.btn(
                    [tx + cw - 173., ty + 11., 173., 37.],
                    &format!("{}  ▾", options[number(&v, &s.key)].get(en)),
                    false,
                    Action::Pick((*s).clone()),
                );
            }
            veyra_sdk::Kind::Range { min, max, step } => {
                let n = number(&v, &s.key) as i32;
                p.text(tx, ty + 3., cw - 54., label, 14, p.pal.text, false);
                p.center(
                    [tx + cw - 48., ty + 1., 48., 26.],
                    n.to_string(),
                    14,
                    p.pal.accent,
                    true,
                );
                let len = cw - 18.;
                let k = (n - min) as f32 / (max - min) as f32;
                p.a.rect(tx + 9., ty + 39., len, 4., 2., p.pal.line);
                if k > 0. {
                    p.a.rect(tx + 9., ty + 39., len * k, 4., 2., p.pal.accent);
                }
                p.a.dot(tx + 9. + len * k, ty + 41., 7., p.pal.accent);
                p.hit(
                    [tx + 9., ty + 27., len, 29.],
                    Action::Slider(s.key.clone(), *min, *max, *step),
                );
            }
            _ => {
                p.text(tx, ty + 19., cw - 169., label, 14, p.pal.text, false);
                let rect = [tx + cw - 156., ty + 12., 45., 36.];
                p.hit(rect, Action::Dock(Edit::Color(s.key.clone())));
                p.a.rect(rect[0], rect[1], 45., 36., 8., color(&v, &s.key));
                p.btn(
                    [tx + cw - 103., ty + 12., 103., 36.],
                    value.as_str().unwrap_or(""),
                    false,
                    Action::Pick((*s).clone()),
                );
            }
        }
    }
    y += settings.len().div_ceil(2) as f32 * 65. + 10.;
    if ui.group == 7 {
        p.text(
            x,
            y,
            w,
            t(
                "Щелчок по часам открывает календарь Windows.",
                "Click the clock to open the Windows calendar.",
            ),
            14,
            p.pal.sub,
            false,
        );
        y += 35.;
    }
    if ui.group == 6 {
        p.txt([x,y,w,92.],t("Замена скрывает системные панели. Если Explorer возвращает их, действует автоскрытие Windows. В полноэкранных играх док скрыт всегда. Режим «Автоскрытие» также скрывает его у развёрнутых окон. Кнопка ⌃ временно открывает родной трей. «Заполнить край» закрывает полосу при резервировании места.","Replacement hides taskbars, falling back to Windows auto-hide if Explorer reshowed them. The dock hides in full screen. Auto-hide also covers maximized windows. Use the chevron for the native tray. Fill reserved edge covers the full strip."),14,p.pal.sub,false,DT_WORDBREAK);
        y += 96.;
    }
    if ui.group == 1 {
        p.text(
            x,
            y,
            w,
            t(
                "Если DWM не поддерживает размытие, остаются прозрачность и блики.",
                "Transparency and reflections remain when DWM blur is unavailable.",
            ),
            13,
            p.pal.sub,
            false,
        );
        y += 32.;
    }
    y
}
