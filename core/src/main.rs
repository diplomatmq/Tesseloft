#![windows_subsystem = "windows"]
mod app;
mod child;
mod dock;
mod paint;
#[cfg(feature = "qa")]
mod qa;
mod store;
mod ui;
mod update;
mod vector;
use anyhow::{ensure, Result};
use app::App;
use paint::Hit;
use serde_json::json;
use std::{
    cell::RefCell,
    collections::VecDeque,
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut},
    time::Instant,
};
use store::*;
use ui::{Action, Ui};
use veyra_sdk::Kind;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::*, Threading::*},
        UI::{
            Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
};

// Older signed receipts retain their original name and bytes.
fn display_name(m: &veyra_sdk::Manifest) -> &str {
    if m.id == glowdock::design::ID {
        "DockGleam"
    } else {
        &m.name
    }
}
const TRAY: u32 = WM_APP + 21;
fn wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
struct Frame {
    w: i32,
    h: i32,
    data: Vec<u8>,
}
impl Frame {
    unsafe fn paint(&self, dc: HDC) {
        if self.data.is_empty() {
            return;
        }
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: self.w,
            biHeight: -self.h,
            biPlanes: 1,
            biBitCount: 32,
            ..zeroed()
        };
        SetDIBitsToDevice(
            dc,
            0,
            0,
            self.w as u32,
            self.h as u32,
            0,
            0,
            0,
            self.h as u32,
            self.data.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
    }
}
thread_local! {
 static FRAME:RefCell<Option<Frame>>=const{RefCell::new(None)};
 static QUEUE:RefCell<VecDeque<(u32,usize,isize)>>=const{RefCell::new(VecDeque::new())};
}
unsafe extern "system" fn wnd(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            FRAME.with(|f| {
                if let Some(img) = &*f.borrow() {
                    img.paint(dc)
                }
            });
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_DPICHANGED => {
            let r = &*(l as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        WM_GETMINMAXINFO => {
            let m = &mut *(l as *mut MINMAXINFO);
            m.ptMinTrackSize = POINT { x: 800, y: 525 };
            return 0;
        }
        WM_HOTKEY | WM_CLOSE | WM_SIZE | WM_TIMER | WM_KEYDOWN | WM_LBUTTONDOWN | WM_LBUTTONUP
        | WM_MOUSEMOVE | WM_MOUSEWHEEL | TRAY | WM_ENDSESSION => {}
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    QUEUE.with(|q| q.borrow_mut().push_back((msg, w, l)));
    0
}
unsafe fn tray(hwnd: HWND, icon: HICON, action: u32) -> bool {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = TRAY;
    n.hIcon = icon;
    for (v, c) in n.szTip.iter_mut().zip("Tesseloft".encode_utf16()) {
        *v = c;
    }
    Shell_NotifyIconW(action, &n) != 0
}
unsafe fn menu(hwnd: HWND, list: Vec<(String, Action, bool)>) -> Option<Action> {
    let m = CreatePopupMenu();
    let mut p = zeroed();
    GetCursorPos(&mut p);
    for (i, (label, _, on)) in list.iter().enumerate() {
        AppendMenuW(
            m,
            if *on { MF_CHECKED } else { MF_STRING },
            i + 1,
            wide_str(label).as_ptr(),
        );
    }
    SetForegroundWindow(hwnd);
    let n = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(m);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    if n <= 0 {
        None
    } else {
        Some(list[n as usize - 1].1.clone())
    }
}
unsafe fn tray_menu(hwnd: HWND, a: &App) -> Option<Action> {
    let t = |ru, en| a.tr(ru, en).to_owned();
    let mut list = vec![
        (
            t("Открыть Tesseloft", "Open Tesseloft"),
            Action::Open,
            false,
        ),
        (
            t("Пауза эффектов", "Pause effects"),
            Action::Pause,
            a.profile.paused,
        ),
    ];
    for (id, r) in &a.profile.plugins {
        list.push((
            a.entries
                .get(id)
                .map_or(id.clone(), |e| display_name(&e.manifest).to_owned()),
            Action::Enable(id.clone()),
            r.enabled,
        ));
    }
    list.push((
        t("Восстановить вид Windows", "Restore Windows appearance"),
        Action::Restore,
        false,
    ));
    list.push((t("Выход", "Exit"), Action::Exit, false));
    menu(hwnd, list)
}
unsafe fn select_cursor(hwnd: HWND) -> Option<String> {
    let mut of: OPENFILENAMEW = zeroed();
    let mut buf = [0u16; 4096];
    of.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    of.hwndOwner = hwnd;
    let filter = wide_str("Windows Cursor (*.cur, *.ani)\0*.cur;*.ani\0");
    of.lpstrFilter = filter.as_ptr();
    of.lpstrFile = buf.as_mut_ptr();
    of.nMaxFile = 4096;
    of.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
    if GetOpenFileNameW(&mut of) != 0 {
        Some(String::from_utf16_lossy(
            &buf[..buf.iter().position(|&v| v == 0)?],
        ))
    } else {
        None
    }
}
struct Window {
    hwnd: HWND,
    icon: HICON,
    ui: Ui,
    edit: Option<(HWND, String)>,
    drag: Option<Hit>,
    before_slide: Option<veyra_sdk::Values>,
    visible: bool,
    tray: bool,
    base: PathBuf,
}
impl Window {
    unsafe fn create(base: PathBuf) -> Result<Self> {
        let inst = GetModuleHandleW(null());
        let mut icon = LoadIconW(inst, 1 as _);
        if icon.is_null() {
            icon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        let mut cls: WNDCLASSW = zeroed();
        cls.lpszClassName = w!("Veyra.Main.1");
        cls.lpfnWndProc = Some(wnd);
        cls.hInstance = inst;
        cls.hIcon = icon;
        cls.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        ensure!(
            RegisterClassW(&cls) != 0,
            "RegisterClass: {}",
            std::io::Error::last_os_error()
        );
        let hwnd = CreateWindowExW(
            0,
            cls.lpszClassName,
            w!("Tesseloft"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1092,
            760,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        ensure!(
            !hwnd.is_null(),
            "CreateWindow: {}",
            std::io::Error::last_os_error()
        );
        let enabled = tray(hwnd, icon, NIM_ADD);
        Ok(Self {
            hwnd,
            icon,
            ui: Ui::default(),
            edit: None,
            drag: None,
            before_slide: None,
            visible: true,
            tray: enabled,
            base,
        })
    }
    unsafe fn size(&self, a: &App) {
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(
            MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST),
            &mut info,
        );
        let r = info.rcWork;
        let s = GetDpiForWindow(self.hwnd) as f32 / 96. * ui::SCALES[a.profile.scale];
        let w = (r.right - r.left - 14).min((1080. * s) as i32 + 16);
        let h = (r.bottom - r.top - 14).min((700. * s) as i32 + 40);
        SetWindowPos(
            self.hwnd,
            null_mut(),
            r.left + (r.right - r.left - w) / 2,
            r.top + (r.bottom - r.top - h) / 2,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    unsafe fn render(&mut self, a: &App) {
        if !self.visible || IsIconic(self.hwnd) != 0 {
            return;
        }
        let mut rc = zeroed();
        GetClientRect(self.hwnd, &mut rc);
        let (w, h) = (rc.right, rc.bottom);
        if w <= 0 || h <= 0 {
            return;
        }
        let dpi = GetDpiForWindow(self.hwnd) as f32 / 96.;
        let theme = (!a.profile.light) as i32;
        DwmSetWindowAttribute(self.hwnd, 20, (&theme as *const i32).cast(), 4);
        let data = self.ui.render(a, w as u32, h as u32, dpi);
        FRAME.with(|f| *f.borrow_mut() = Some(Frame { w, h, data }));
        InvalidateRect(self.hwnd, null(), 0);
        UpdateWindow(self.hwnd);
    }
    unsafe fn edit_done(&mut self, a: &mut App, commit: bool) -> Result<()> {
        if let Some((h, k)) = self.edit.take() {
            let mut b = [0u16; 4097];
            let n = GetWindowTextW(h, b.as_mut_ptr(), 4097);
            DestroyWindow(h);
            SetFocus(self.hwnd);
            if commit {
                a.set(
                    &self.ui.selected,
                    &k,
                    json!(String::from_utf16_lossy(&b[..n as usize])),
                )?;
            }
        }
        Ok(())
    }
    unsafe fn slide(&self, a: &mut App, x: f32) -> Result<()> {
        if let Some(Hit {
            r,
            action: Action::Slider(k, min, max, step),
        }) = &self.drag
        {
            let v = ((x / self.ui.scale - r[0]) / r[2]).clamp(0., 1.);
            let n = min + ((v * (max - min) as f32 / (*step as f32)).round() as i32) * step;
            if a.profile.plugins[&self.ui.selected].values.get(k) != Some(&json!(n)) {
                a.set(&self.ui.selected, k, json!(n))?;
            }
        }
        Ok(())
    }
    unsafe fn act(&mut self, a: &mut App, act: Action) -> Result<bool> {
        self.ui.animate();
        let id = &self.ui.selected;
        let hwnd = self.hwnd;
        a.notice.clear();
        match act {
            Action::Dock(e) => dock::action(hwnd, a, e)?,
            Action::Exit => return Ok(false),
            Action::Section(n) => {
                self.ui.group = n;
                self.ui.scroll = 0.;
            }
            Action::Spin => self.ui.spin_target += std::f32::consts::FRAC_PI_4,
            Action::Open => {
                self.visible = true;
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
            Action::Page(n) => {
                self.ui.goto(n);
                if n == 1 && a.catalog.is_none() && a.progress.is_none() {
                    a.refresh()?;
                }
            }
            Action::Settings(s) => {
                self.ui.selected = s;
                self.ui.goto(3);
            }
            Action::Enable(k) => a.enable(&k, !a.profile.plugins[&k].enabled)?,
            Action::Install(k) => {
                self.ui.scroll = 0.;
                a.install(&k)?;
            }
            Action::Rollback(k) => a.rollback(&k)?,
            Action::Remove(k) => {
                if MessageBoxW(
                    hwnd,
                    wide_str(&format!(
                        "{} {k}?",
                        a.tr(
                            "Удалить модуль и его настройки",
                            "Remove module and settings for"
                        )
                    ))
                    .as_ptr(),
                    w!("Tesseloft"),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                ) == IDYES
                {
                    a.remove(&k)?;
                    self.ui.scroll = 0.;
                }
            }
            Action::UpdateCore => a.updates.check(true),
            Action::Refresh => {
                self.ui.scroll = 0.;
                a.refresh_store(true)?;
            }
            Action::Fixture => {
                if TEST {
                    a.dir = if a.dir == self.base {
                        self.base.join("update-fixture")
                    } else {
                        self.base.clone()
                    };
                    a.refresh()?;
                }
            }
            Action::Set(k, v) => {
                self.ui.trick_started = None;
                a.set(id, &k, v)?;
            }
            Action::Pick(s) => match s.kind {
                Kind::Choice { options } => {
                    let cur = a.profile.plugins[id]
                        .values
                        .get(&s.key)
                        .unwrap_or(&s.default);
                    let items = options
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| {
                            id != "glowdock"
                                || s.key != "monitor"
                                || *i < (GetSystemMetrics(SM_CMONITORS).max(1) as usize)
                        })
                        .map(|(i, v)| {
                            (
                                v.get(a.profile.en).to_owned(),
                                Action::Set(s.key.clone(), json!(i)),
                                *cur == i,
                            )
                        })
                        .collect();
                    if let Some(cmd) = menu(hwnd, items) {
                        return self.act(a, cmd);
                    }
                }
                Kind::File => {
                    if let Some(path) = select_cursor(hwnd) {
                        a.set(id, &s.key, json!(path))?;
                    }
                }
                Kind::Text => {
                    let r = self
                        .ui
                        .hits
                        .iter()
                        .find(|h| matches!(&h.action,Action::Pick(v)if v.key==s.key))
                        .unwrap()
                        .r;
                    let q = |v: f32| (v * self.ui.scale) as i32;
                    let txt = a.profile.plugins[id]
                        .values
                        .get(&s.key)
                        .and_then(|v| v.as_str())
                        .unwrap_or_default();
                    let ed = CreateWindowExW(
                        WS_EX_CLIENTEDGE,
                        w!("EDIT"),
                        wide_str(txt).as_ptr(),
                        WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                        q(r[0]),
                        q(r[1]),
                        q(r[2]),
                        q(r[3]),
                        hwnd,
                        null_mut(),
                        GetModuleHandleW(null()),
                        null(),
                    );
                    if !ed.is_null() {
                        SetFocus(ed);
                        self.edit = Some((ed, s.key));
                    }
                }
                _ => (),
            },
            Action::PlayTrick => self.ui.trick_started = Some(Instant::now()),
            Action::Command(cmd) => a.command(id, &cmd)?,
            Action::Language => {
                a.profile.en = !a.profile.en;
                a.save()?;
            }
            Action::Theme => {
                a.profile.light = !a.profile.light;
                a.save()?;
            }
            Action::Scale(k) => {
                a.profile.scale = k;
                a.save()?;
                self.size(a);
            }
            Action::Pause => a.pause(!a.profile.paused)?,
            Action::Restore => a.restore()?,
            Action::Clear | Action::Slider(..) => (),
        }
        Ok(true)
    }
    unsafe fn run(&mut self, a: &mut App) -> Result<()> {
        self.size(a);
        self.render(a);
        ShowWindow(self.hwnd, SW_SHOW);
        let taskbar = RegisterWindowMessageW(w!("TaskbarCreated"));
        let mut shortcut = false;
        SetTimer(self.hwnd, 1, 90, None);
        let begin = Instant::now();
        let mut probing = std::env::args().nth(1).as_deref() == Some("--updated");
        let mut last_check = Instant::now();
        if update::ENABLED && !probing && std::env::args().nth(1).is_none() {
            a.updates.check(false);
        }

        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == taskbar {
                self.tray = tray(self.hwnd, self.icon, NIM_ADD);
                a.restore_bar();
            }
            if msg.message == WM_KEYDOWN && self.edit.is_some() && matches!(msg.wParam, 13 | 27) {
                if let Err(e) = self.edit_done(a, msg.wParam == 13) {
                    a.error(e.to_string());
                }
                self.render(a);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            let mut repaint = false;
            while let Some((msg, w, l)) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
                let x = l as i16 as f32;
                let y = (l >> 16) as i16 as f32;
                let mut act = None;
                match msg {
                    WM_HOTKEY if w == 77 => act = Some(Action::Dock(dock::Edit::Restore)),
                    WM_ENDSESSION if w != 0 => return Ok(()),
                    WM_TIMER => {
                        let busy = a.progress.is_some();
                        let changed = a.tick();
                        if probing && begin.elapsed().as_secs() >= 3 {
                            ensure!(a.errors.is_empty(), "Module startup failed");
                            use std::io::Write;
                            let mut out = std::io::stdout().lock();
                            out.write_all(b"READY")?;
                            out.flush()?;
                            probing = false;
                            update::cleanup();
                            if a.progress.is_none() {
                                a.refresh()?;
                            }
                        }
                        if update::ENABLED && last_check.elapsed().as_secs() >= 86400 {
                            last_check = Instant::now();
                            a.updates.check(false);
                        }
                        if !probing
                            && a.progress.is_none()
                            && self.edit.is_none()
                            && self.drag.is_none()
                        {
                            if let Some(event) = a.updates.poll() {
                                use update::Event;
                                repaint = true;
                                let manual = std::mem::take(&mut a.updates.manual);
                                match event {
                                    Event::Available(offer, v) => {
                                        let question = a.tr(
                                            "Скачать обновление и перезапустить приложение? Настройки и плагины сохранятся.",
                                            "Download the update and restart? Settings and plugins will be kept.",
                                        );
                                        let prompt =
                                            format!("Tesseloft {} → {v}\n\n{question}", version());
                                        if MessageBoxW(
                                            self.hwnd,
                                            wide_str(&prompt).as_ptr(),
                                            w!("Tesseloft"),
                                            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                                        ) == IDYES
                                        {
                                            a.updates.accept(offer);
                                        }
                                    }
                                    Event::Ready(offer, exe) => {
                                        match a.save().and_then(|_| update::handoff(offer, exe)) {
                                            Ok(()) => return Ok(()),
                                            Err(e) => a.error(format!("{e:#}")),
                                        }
                                    }
                                    Event::Current if manual => {
                                        a.notice = a
                                            .tr(
                                                "Установлена последняя версия",
                                                "Already up to date",
                                            )
                                            .into()
                                    }
                                    Event::Error(e) if manual => a.error(format!(
                                        "{} {e}",
                                        a.tr("Обновление недоступно.", "Update unavailable.")
                                    )),
                                    _ => {}
                                }
                            }
                        }
                        let wants = a.running.contains_key("glowdock");
                        if wants != shortcut {
                            if wants {
                                if RegisterHotKey(
                                    self.hwnd,
                                    77,
                                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                                    VK_F11 as u32,
                                ) == 0
                                {
                                    a.error("Ctrl+Alt+F11 занято. Используйте Tesseloft.exe --restore-taskbar".into());
                                    repaint = true;
                                }
                            } else {
                                UnregisterHotKey(self.hwnd, 77);
                            }
                            shortcut = wants;
                        }
                        if changed {
                            repaint = true;
                            if busy && a.progress.is_none() {
                                self.ui.scroll = 0.;
                            }
                        }
                        let anim = self.visible && self.ui.animating() && self.ui.page < 4;
                        if anim {
                            self.ui.frame = (begin.elapsed().as_millis() / 33) as usize;
                            repaint = true;
                        }
                        let ms = if a.progress.is_some() {
                            15
                        } else if !self.visible {
                            500
                        } else if anim {
                            33
                        } else {
                            250
                        };
                        SetTimer(self.hwnd, 1, ms, None);
                    }
                    WM_SIZE => {
                        if self.edit.is_some() {
                            self.edit_done(a, true)?;
                        }
                        repaint = true;
                    }
                    WM_CLOSE => {
                        self.edit_done(a, true)?;
                        if !self.tray {
                            return Ok(());
                        }
                        ShowWindow(self.hwnd, SW_HIDE);
                        self.visible = false;
                        self.ui.release();
                        FRAME.with(|f| *f.borrow_mut() = None);
                    }
                    TRAY => match l as u32 {
                        WM_LBUTTONUP => act = Some(Action::Open),
                        WM_RBUTTONUP => act = tray_menu(self.hwnd, a),
                        _ => (),
                    },
                    WM_KEYDOWN if w == 9 => {
                        self.ui.focus_next(GetKeyState(16) < 0);
                        repaint = true;
                    }
                    WM_KEYDOWN if matches!(w, 13 | 32 | 37 | 39) && self.ui.focus.is_some() => {
                        if let Some(hit) = self.ui.focus.and_then(|i| self.ui.hits.get(i)) {
                            match &hit.action {
                                Action::Slider(key, min, max, step) => {
                                    if let Some(r) = a.profile.plugins.get(&self.ui.selected) {
                                        let v = r
                                            .values
                                            .get(key)
                                            .and_then(|v| v.as_i64())
                                            .unwrap_or_default()
                                            as i32;
                                        act = Some(Action::Set(
                                            key.clone(),
                                            json!((v + if w == 37 { -step } else { *step })
                                                .clamp(*min, *max)),
                                        ));
                                    }
                                }
                                Action::Spin => {
                                    self.ui.spin_target += if w == 37 { -0.72 } else { 0.72 };
                                    self.ui.animate();
                                    repaint = true;
                                }
                                _ if w == 13 || w == 32 => act = Some(hit.action.clone()),
                                _ => (),
                            }
                        }
                    }
                    WM_MOUSEWHEEL | WM_KEYDOWN => {
                        if self.edit.is_some() {
                            self.edit_done(a, true)?;
                        }
                        let step = if msg == WM_MOUSEWHEEL {
                            -((w >> 16) as i16 as f32) / 120. * 76.
                        } else {
                            match w {
                                34 => 390.,
                                33 => -390.,
                                38 => -58.,
                                40 => 58.,
                                _ => 0.,
                            }
                        };
                        self.ui.scroll = (self.ui.scroll + step).clamp(0., self.ui.max_scroll);
                        repaint = true;
                    }
                    WM_MOUSEMOVE => {
                        let old = self
                            .ui
                            .hit(self.ui.mouse.0, self.ui.mouse.1)
                            .map(|h| h.action);
                        let dx = x - self.ui.mouse.0;
                        self.ui.mouse = (x, y);
                        if matches!(self.drag.as_ref().map(|h| &h.action), Some(Action::Spin)) {
                            self.ui.spin_target += dx / (self.ui.scale * 44.);
                            self.ui.animate();
                            SetTimer(self.hwnd, 1, 33, None);
                        }
                        let new = self.ui.hit(x, y).map(|h| h.action);
                        if old != new {
                            repaint = true;
                        }
                        if new.is_some() {
                            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                        }
                        if self.drag.is_some()
                            && !matches!(self.drag.as_ref().map(|h| &h.action), Some(Action::Spin))
                        {
                            if let Err(e) = self.slide(a, x) {
                                a.error(e.to_string());
                            }
                            repaint = true;
                        }
                    }
                    WM_LBUTTONUP => {
                        if let Some(values) = self.before_slide.take() {
                            if a.profile
                                .plugins
                                .get("glowdock")
                                .is_some_and(|r| r.values != values)
                            {
                                a.undo = Some(values);
                            }
                        }
                        self.drag = None;
                        ReleaseCapture();
                    }
                    WM_LBUTTONDOWN => {
                        self.ui.focus = None;
                        self.ui.mouse = (x, y);
                        if let Err(e) = self.edit_done(a, true) {
                            a.error(e.to_string());
                        }
                        repaint = true;
                        if let Some(hit) = self.ui.hit(x, y) {
                            if matches!(hit.action, Action::Spin) {
                                self.drag = Some(hit);
                                SetCapture(self.hwnd);
                                self.ui.animate();
                            } else if matches!(hit.action, Action::Slider(..)) {
                                if self.ui.selected == "glowdock" {
                                    self.before_slide =
                                        a.profile.plugins.get("glowdock").map(|r| r.values.clone());
                                }
                                self.drag = Some(hit);
                                SetCapture(self.hwnd);
                                if let Err(e) = self.slide(a, x) {
                                    a.error(e.to_string());
                                }
                            } else {
                                act = Some(hit.action);
                            }
                        }
                    }
                    _ => (),
                }
                if let Some(cmd) = act {
                    SetTimer(self.hwnd, 1, 24, None);
                    match self.act(a, cmd) {
                        Ok(false) => return Ok(()),
                        Err(e) => a.error(format!("{e:#}")),
                        Ok(true) => (),
                    }
                    repaint = true;
                }
            }
            if repaint {
                self.render(a);
            }
        }
        Ok(())
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            tray(self.hwnd, self.icon, NIM_DELETE);
            DestroyWindow(self.hwnd);
        }
    }
}
fn run() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let dir = std::env::current_exe()?.parent().unwrap().join("catalog");
        #[cfg(feature = "qa")]
        if std::env::args().nth(1).as_deref() == Some("--qa") {
            return qa::run(dir);
        }
        #[cfg(feature = "qa")]
        if std::env::args().nth(1).as_deref() == Some("--desktop-qa") {
            return qa::desktop_run(dir);
        }
        #[cfg(feature = "qa")]
        if std::env::args().nth(1).as_deref() == Some("--dock-qa") {
            return qa::dock_run(dir);
        }
        let root = PathBuf::from(
            std::env::var_os("LOCALAPPDATA")
                .ok_or_else(|| anyhow::anyhow!("LOCALAPPDATA unavailable"))?,
        )
        .join(if TEST { "Veyra-Test" } else { "Veyra" });
        let mode = std::env::args().nth(1);
        if mode.as_deref() == Some("--install-update") {
            return update::install(&root.join("profile.json"));
        }
        let probing = mode.as_deref() == Some("--updated");
        if !probing && mode.as_deref() != Some("--rolled-back") && update::ENABLED {
            let updating = OpenMutexW(
                SYNCHRONIZATION_SYNCHRONIZE,
                0,
                w!("Local\\Tesseloft.Updating"),
            );
            if !updating.is_null() {
                CloseHandle(updating);
                return Ok(());
            }
        }
        if probing {
            ensure!(
                std::env::args().nth(2) == Some(version().to_string()),
                "Wrong installed version"
            );
        }
        let recover = std::env::args().nth(1).as_deref() == Some("--restore-taskbar");
        let guard = CreateMutexW(null(), 0, w!("Local\\Veyra-0.1"));
        ensure!(!guard.is_null(), "Mutex failure");
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let hwnd = FindWindowW(w!("Veyra.Main.1"), null());
            if recover {
                PostMessageW(hwnd, WM_HOTKEY, 77, 0);
            } else {
                PostMessageW(hwnd, TRAY, 0, WM_LBUTTONUP as isize);
            }
            CloseHandle(guard);
            return Ok(());
        }
        if recover {
            glowdock::taskbar::restore(&root.join(glowdock::taskbar::JOURNAL))?;
            let path = root.join("profile.json");
            if path.exists() {
                let mut profile: app::Profile = serde_json::from_slice(&std::fs::read(&path)?)?;
                if let Some(r) = profile.plugins.get_mut("glowdock") {
                    r.values.insert("mode".into(), 0.into());
                    write(&path, &serde_json::to_vec_pretty(&profile)?)?;
                }
            }
            CloseHandle(guard);
            return Ok(());
        }
        let mut a = App::load(root, dir.clone())?;
        if probing {
            ensure!(a.errors.is_empty(), "Failed to restore plugins");
            a.notice = a.tr("Tesseloft обновлён", "Tesseloft updated").into();
        } else if TEST || option_env!("VEYRA_CATALOG_URL").is_some() {
            a.refresh()?;
        }
        if update::ENABLED && !probing {
            update::cleanup();
        }
        if mode.as_deref() == Some("--rolled-back") {
            a.error(
                a.tr(
                    "Обновление не запустилось. Вернули прежнюю версию.",
                    "Update failed. Restored the previous version.",
                )
                .into(),
            );
        }
        let mut window = Window::create(dir)?;
        let result = window.run(&mut a);
        drop(window);
        drop(a);
        CloseHandle(guard);
        result
    }
}
fn module() -> Result<()> {
    let id = std::env::args().nth(2).unwrap_or_default();
    let version: veyra_sdk::Version = std::env::args().nth(3).unwrap_or_default().parse()?;
    ensure!(
        version.major == 0 && version.minor == 6,
        "Unsupported data version"
    );
    let data = std::fs::read("module.dat")?;
    ensure!(data.len() <= veyra_sdk::MAX_PACKAGE, "Data size");
    match id.as_str() {
        "glowdock" => glowdock::run(version, &data),
        "cursortails" => cursortails::run(version, &data),
        _ => anyhow::bail!("Unknown module"),
    }
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--veyra-module") {
        if let Err(e) = module() {
            let _ = veyra_sdk::send(
                std::io::stdout().lock(),
                &veyra_sdk::Event::Error {
                    message: e.to_string(),
                },
            );
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = run() {
        if std::env::args().nth(1).as_deref() == Some("--updated") {
            std::process::exit(1)
        }
        #[cfg(feature = "qa")]
        if matches!(
            std::env::args().nth(1).as_deref(),
            Some("--qa" | "--dock-qa" | "--desktop-qa")
        ) {
            let _ = std::fs::write("qa-error.txt", format!("{e:#}"));
            std::process::exit(1);
        }
        unsafe {
            MessageBoxW(
                null_mut(),
                wide_str(&format!("{e:#}")).as_ptr(),
                w!("Tesseloft"),
                MB_ICONERROR,
            );
        }
    }
}
