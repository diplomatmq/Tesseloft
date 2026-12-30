#[path = "audio.rs"]
mod audio;
#[path = "menu.rs"]
mod menu;
#[path = "model.rs"]
mod model;
#[path = "native.rs"]
mod native;
use crate::{design::*, draw::*, taskbar::Guard};
use anyhow::{ensure, Result};
use menu::{Choice, Menu};
use model::*;
use native::*;
pub(crate) use native::{cache_clock, clock_sample};
use std::{
    cell::Cell,
    io,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use veyra_sdk::*;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::*},
        UI::{
            Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
};
const BAR: u32 = WM_APP + 1;
const WAKE: u32 = WM_APP + 2;
const LEAVE: u32 = 0x2a3;
thread_local! {
 static WINDOWS:Cell<bool>=const{Cell::new(true)};
 static DISPLAY:Cell<bool>=const{Cell::new(true)};
 static SHELL:Cell<u32>=const{Cell::new(0)};
 static RESTART:Cell<bool>=const{Cell::new(false)};
 static PRINT:Cell<(HWND,HDC,i32,i32)>=const{Cell::new((null_mut(),null_mut(),0,0))};
 static VOLUME:Cell<HWND>=const{Cell::new(null_mut())};
 static MENU:Cell<HWND>=const{Cell::new(null_mut())};
}
fn event(e: Event) -> Result<()> {
    send(io::stdout().lock(), &e)
}
fn warn(s: impl ToString) {
    let _ = event(Event::Error {
        message: s.to_string(),
    });
}
unsafe extern "system" fn changes(
    _: HWINEVENTHOOK,
    ev: u32,
    h: HWND,
    obj: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if obj == 0
        && !h.is_null()
        && (ev == EVENT_SYSTEM_FOREGROUND
            || ev == EVENT_OBJECT_DESTROY
            || GetAncestor(h, GA_ROOT) == h)
    {
        WINDOWS.set(true);
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == SHELL.get() && msg != 0 {
        RESTART.set(true);
    }
    match msg {
        WM_PRINT | WM_PRINTCLIENT if PRINT.get().0 == h => {
            let (_, dc, width, height) = PRINT.get();
            BitBlt(w as HDC, 0, 0, width, height, dc, 0, 0, SRCCOPY);
            GdiFlush();
            return 1;
        }
        WM_PAINT if VOLUME.get() == h => {
            audio::paint(h);
            return 0;
        }
        WM_PAINT if MENU.get() == h => {
            menu::paint(h);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => DISPLAY.set(true),
        BAR if w as u32 == ABN_POSCHANGED => DISPLAY.set(true),
        WM_ENDSESSION if w != 0 => PostQuitMessage(0),
        WM_CLOSE => {
            PostQuitMessage(0);
            return 0;
        }
        _ => (),
    }
    DefWindowProcW(h, msg, w, l)
}
unsafe fn create(label: &str, extra: u32) -> Result<HWND> {
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extra,
        w!("Veyra.GlowDock"),
        wide(label).as_ptr(),
        WS_POPUP,
        0,
        0,
        1,
        1,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    ensure!(
        !h.is_null(),
        "CreateWindow: {}",
        std::io::Error::last_os_error()
    );
    Ok(h)
}
struct Dock {
    hwnd: HWND,
    glass: HWND,
    peek: Peek,
    menu: Menu,
    volume: audio::Volume,
    tray_at: Option<Instant>,
    reserve: Reserve,
    guard: Option<Guard>,
    surface: Dib,
    v: Values,
    pins: Vec<Pin>,
    wins: Vec<(HWND, String)>,
    items: Vec<Item>,
    tiles: Vec<Tile>,
    layout: Layout,
    icons: Cache,
    fx: Vec<Fx>,
    back: Option<tiny_skia::Pixmap>,
    screen: MONITORINFO,
    dpi: f32,
    pos: (i32, i32),
    over: Option<usize>,
    since: Instant,
    drag: Option<(usize, f32, f32)>,
    launch: Option<(usize, Instant)>,
    preview: Option<(HWND, Instant)>,
    peek_index: usize,
    dirty: bool,
    geometry: bool,
    hidden: bool,
    show_at: Instant,
    clock: String,
    active: HWND,
    old_full: bool,
    checked: Instant,
}
impl Dock {
    unsafe fn new(v: Values) -> Result<Self> {
        SHELL.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let cls = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("Veyra.GlowDock"),
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            ..zeroed()
        };
        ensure!(RegisterClassW(&cls) != 0, "RegisterClass");
        let glass = create("DockGleam • Glass", WS_EX_TOPMOST | WS_EX_TRANSPARENT)?;
        let hwnd = create(
            "DockGleam",
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_ACCEPTFILES,
        )?;
        let peek = Peek::new(create("DockGleam • Preview", WS_EX_TOPMOST)?);
        let menu = Menu::new(create("DockGleam • Menu", WS_EX_TOPMOST | WS_EX_LAYERED)?);
        MENU.set(menu.hwnd);
        let volume = audio::Volume::new(create("DockGleam • Volume", WS_EX_TOPMOST)?);
        VOLUME.set(volume.hwnd);
        let reserve = Reserve::new(create("DockGleam • AppBar", 0)?);
        for (from, to) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(
                from,
                to,
                null_mut(),
                Some(changes),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
        }
        let (screen, dpi) = monitor(number(&v, "monitor"));
        let layout = Layout::new(&v, &[], dpi, 1000.);
        let now = Instant::now();
        let clock = time(&v);
        Ok(Self {
            hwnd,
            glass,
            peek,
            menu,
            volume,
            tray_at: None,
            reserve,
            guard: None,
            surface: Dib::new(1, 1)?,
            pins: pins(&v),
            v,
            wins: vec![],
            items: vec![],
            tiles: vec![],
            layout,
            icons: Cache::new(),
            fx: vec![],
            back: None,
            screen,
            dpi,
            pos: (0, 0),
            over: None,
            since: now,
            drag: None,
            launch: None,
            preview: None,
            peek_index: 0,
            dirty: true,
            geometry: true,
            hidden: true,
            show_at: now,
            clock,
            active: null_mut(),
            old_full: true,
            checked: now,
        })
    }
    fn motion(&self) -> (usize, f32, f32) {
        let n = |k| number(&self.v, k);
        let power = n("power") as f32 / 100.;
        if n("motion") == 0 || power == 0. {
            (0, 0., 0.)
        } else {
            (n("motion"), n("speed") as f32 / 100., power)
        }
    }
    fn configure(&mut self, v: Values) {
        if self.v == v {
            return;
        }
        if v["mode"] != 1 {
            self.guard = None;
            self.tray_at = None;
        }
        self.back = None;
        self.clock = time(&v);
        self.pins = pins(&v);
        self.v = v;
        self.layout_changed();
        self.menu.close();
        self.hover(None);
        self.drag = None;
    }
    fn layout_changed(&mut self) {
        self.geometry = true;
        self.dirty = true;
        self.hide_peek();
    }
    fn restore(&mut self) {
        self.guard = None;
        self.tray_at = None;
        self.v.insert("mode".into(), 0.into());
        self.layout_changed();
        let _ = event(Event::Edit {
            key: "mode".into(),
            value: 0.into(),
        });
    }
    fn hover(&mut self, i: Option<usize>) {
        if i != self.over {
            self.over = i;
            self.since = Instant::now();
            self.peek_index = 0;
            self.hide_peek();
            self.dirty = true;
        }
    }
    fn hide_peek(&mut self) {
        if self.preview.take().is_some() {
            self.peek.hide();
        }
    }
    fn choose(&mut self, act: Choice) -> Result<()> {
        self.menu.close();
        self.hide_peek();
        match act {
            Choice::Open(s) => launch(&s)?,
            Choice::Focus(h) => switch(h),
            Choice::Key(k) => shortcut(k),
            Choice::Veyra => unsafe {
                let host = FindWindowW(w!("Veyra.Main.1"), null());
                if !host.is_null() {
                    PostMessageW(host, WM_APP + 21, 0, WM_LBUTTONUP as isize);
                }
            },
            Choice::Restore => self.restore(),
            Choice::Pins(p) => {
                let s = encode(&p)?;
                event(Event::Edit {
                    key: "pins".into(),
                    value: s.clone().into(),
                })?;
                self.v.insert("pins".into(), s.into());
                self.pins = p;
                self.layout_changed();
                self.hover(None);
            }
        }
        Ok(())
    }
    fn click(&mut self, i: usize, right: bool, new: bool) -> Result<()> {
        let Some(t) = self.items.get(i) else {
            return Ok(());
        };
        let mut rows = vec![];
        if right || matches!(t.icon, Icon::System | Icon::Group(_)) || t.wins.len() > 1 && !new {
            for &h in &t.wins {
                rows.push((caption(h), Choice::Focus(h)));
            }
            for &j in &t.pins {
                let p = &self.pins[j];
                let label = if p.group.is_empty() {
                    format!("Открыть • {}", title(&p.path))
                } else {
                    format!("{} / {}", p.group, title(&p.path))
                };
                rows.push((label, Choice::Open(p.path.clone())));
            }
            if right {
                if !t.pins.is_empty() {
                    let list = self
                        .pins
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| !t.pins.contains(j))
                        .map(|(_, p)| p.clone())
                        .collect();
                    rows.push(("Открепить".into(), Choice::Pins(list)));
                } else if let Icon::File(p) = &t.icon {
                    if valid_path(p) {
                        let mut list = self.pins.clone();
                        list.push(Pin {
                            path: p.clone(),
                            ..Default::default()
                        });
                        rows.push(("Закрепить".into(), Choice::Pins(list)));
                    }
                }
            }
            if right || matches!(t.icon, Icon::System) {
                rows.extend([
                    ("Tesseloft".into(), Choice::Veyra),
                    ("Быстрые настройки".into(), Choice::Key(b'A')),
                    ("Параметры Windows".into(), Choice::Key(b'I')),
                    ("Системное меню Win + X".into(), Choice::Key(b'X')),
                    ("Рабочий стол".into(), Choice::Key(b'D')),
                    ("Вернуть панель Windows".into(), Choice::Restore),
                ]);
            }
            self.hide_peek();
            self.menu
                .show(rows, self.screen.rcWork, self.dpi, self.layout.edge);
            return Ok(());
        }
        self.launch = Some((i, Instant::now()));
        self.dirty = true;
        if let Some(&h) = t.wins.first().filter(|_| !new) {
            switch(h);
            return Ok(());
        }
        match &t.icon {
            Icon::Start => shortcut(0),
            Icon::Search => shortcut(b'S'),
            Icon::Clock(_) => calendar(),
            Icon::Volume => self
                .volume
                .show(self.screen.rcWork, self.dpi, self.layout.edge)?,
            Icon::Tray => {
                if self.guard.is_some() {
                    self.tray_at = Some(Instant::now());
                }
                open_tray();
            }
            Icon::File(p) => launch(p)?,
            _ => (),
        }
        Ok(())
    }
    unsafe fn input(&mut self, m: &MSG) -> Result<()> {
        let msg = m.message;
        let w = m.wParam;
        let (x, y) = (m.lParam as i16 as f32, (m.lParam >> 16) as i16 as f32);
        if m.hwnd == self.volume.hwnd {
            return self.volume.handle(msg, w, x, y);
        }
        if m.hwnd == self.menu.hwnd {
            if let Some(act) = self.menu.handle(msg, w, y as i32) {
                self.choose(act)?;
            }
            return Ok(());
        }
        if m.hwnd == self.peek.hwnd {
            if msg == WM_LBUTTONUP {
                if let Some((h, _)) = self.preview {
                    self.choose(Choice::Focus(h))?;
                }
            }
            return Ok(());
        }
        if m.hwnd != self.hwnd {
            return Ok(());
        }
        let hit = self.layout.hit(x, y);
        let along = if self.layout.vertical { y } else { x } / self.layout.scale;
        match msg {
            WM_MOUSEMOVE => {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    ..zeroed()
                };
                TrackMouseEvent(&mut track);
                if let Some((i, from, _)) = self.drag {
                    self.drag = Some((i, from, along));
                    self.dirty = true;
                }
                self.hover(hit);
            }
            LEAVE => {
                if self.preview.is_none() {
                    self.hover(None)
                }
            }
            WM_LBUTTONDOWN => {
                self.menu.close();
                if !hit.is_some_and(|i| matches!(self.items[i].icon, Icon::Volume)) {
                    self.volume.close();
                }
                self.hover(hit);
                self.hide_peek();
                if let Some(i) = hit {
                    SetCapture(self.hwnd);
                    self.drag = Some((i, along, along));
                }
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                if let Some((src, start, _)) = self.drag.take() {
                    self.dirty = true;
                    if let Some((a, b)) =
                        self.items.get(src).zip(hit.and_then(|i| self.items.get(i)))
                    {
                        if (along - start).abs() > 5. {
                            if !a.pins.is_empty() && !b.pins.is_empty() {
                                let new = reorder(&self.pins, &a.pins, &b.pins);
                                self.choose(Choice::Pins(new))?;
                            }
                        } else if hit == Some(src) {
                            self.click(src, false, false)?
                        }
                    }
                }
            }
            WM_RBUTTONUP | WM_MBUTTONUP => {
                if let Some(i) = hit {
                    self.click(i, msg == WM_RBUTTONUP, msg == WM_MBUTTONUP)?
                }
            }
            WM_MOUSEWHEEL => {
                if let Some(t) = self.over.and_then(|i| self.items.get(i)) {
                    if matches!(t.icon, Icon::Volume) {
                        let key = if (w >> 16) as i16 > 0 {
                            VK_VOLUME_UP
                        } else {
                            VK_VOLUME_DOWN
                        };
                        keybd_event(key as u8, 0, 0, 0);
                        keybd_event(key as u8, 0, KEYEVENTF_KEYUP, 0);
                    } else if t.wins.len() > 1 {
                        self.peek_index = (self.peek_index + 1) % t.wins.len();
                        self.hide_peek();
                    }
                }
            }
            WM_DROPFILES => {
                let drop = w as HDROP;
                let mut p = self.pins.clone();
                for i in 0..DragQueryFileW(drop, u32::MAX, null_mut(), 0).min(48) {
                    let mut b = [0; 2048];
                    let n = DragQueryFileW(drop, i, b.as_mut_ptr(), 2048);
                    let path = String::from_utf16_lossy(&b[..n as usize]);
                    if !p.iter().any(|q| q.path == path) {
                        p.push(Pin {
                            path,
                            ..Default::default()
                        })
                    }
                }
                DragFinish(drop);
                self.choose(Choice::Pins(p))?;
            }
            _ => (),
        }
        Ok(())
    }
    fn rebuild(&mut self) {
        let old = std::mem::take(&mut self.items);
        self.items = items(&self.v, &self.pins, &self.wins, &self.clock);
        cache_clock(&mut self.icons, &self.v, &self.clock);
        self.tiles = self.items.iter().map(|it| it.tile(self.active)).collect();
        let oldfx = std::mem::take(&mut self.fx);
        if self.icons.len() > 192 {
            self.icons.clear();
        }
        let (m, dpi) = monitor(number(&self.v, "monitor"));
        self.screen = m;
        self.dpi = dpi;
        let r = m.rcMonitor;
        let available = if number(&self.v, "edge") > 1 {
            r.bottom - r.top
        } else {
            r.right - r.left
        };
        let l = Layout::new(&self.v, &self.tiles, dpi, available as f32);
        for (i, it) in self.items.iter().enumerate() {
            match &it.icon {
                Icon::File(p) => load_icon(p, &mut self.icons),
                Icon::Group(paths) => {
                    for p in paths.iter().take(4) {
                        load_icon(p, &mut self.icons)
                    }
                }
                _ => (),
            }
            let mut f = Fx::default();
            if let Some(j) = old.iter().position(|t| t.icon == it.icon) {
                f = oldfx[j];
                if j != i {
                    f.shift += self.layout.slots[j].mid - l.slots[i].mid;
                }
            }
            self.fx.push(f);
        }
        if old != self.items {
            self.hover(None);
            self.drag = None;
            unsafe {
                if GetCapture() == self.hwnd {
                    ReleaseCapture();
                }
            }
        }
        let place = self.reserve.place(
            m,
            &l,
            if filled(&self.v) {
                0
            } else {
                (number(&self.v, "margin") as f32 * dpi) as i32
            },
            self.v["reserve"] == true,
        );
        let area = place.unwrap_or_else(|e| {
            self.reserve.clear();
            warn(e);
            rect(m.rcWork)
        });
        self.pos = l.position(area, &self.v, dpi);
        if self
            .back
            .as_ref()
            .is_none_or(|p| p.width() != l.w || p.height() != l.h)
            || self.layout.panels != l.panels
        {
            self.back = None;
        }
        self.layout = l;
        self.dirty = true;
        self.geometry = false;
    }
    fn update(&mut self, dt: f32) -> Result<bool> {
        let poll = self.checked.elapsed() >= Duration::from_millis(450);
        if RESTART.replace(false) {
            self.reserve.clear();
            if self.guard.is_some() {
                self.restore();
                warn("Перезапуск Explorer • включён совместный режим");
            }
            DISPLAY.set(true);
        }
        if DISPLAY.replace(false) {
            self.reserve.invalidate();
            self.layout_changed();
            self.screen = monitor(number(&self.v, "monitor")).0;
        }
        let windows_changed = WINDOWS.replace(false);
        self.volume.tick();
        if let Some(t) = self.tray_at {
            if t.elapsed().as_millis() > 2200 && !tray_in_use() {
                self.tray_at = None;
                if let Some(g) = &self.guard {
                    g.hide_again();
                }
            }
        }
        if self.tray_at.is_none() && windows_changed {
            if let Some(g) = &self.guard {
                g.hide_again();
            }
        }
        if poll {
            self.checked = Instant::now();
            if let Some(g) = &self.guard {
                match g.check() {
                    Ok(full) => {
                        if !full && self.tray_at.is_none() {
                            g.hide_again();
                            if !self.old_full {
                                warn("Explorer вернул панель. Доступно системное автоскрытие Windows.");
                            }
                        }
                        self.old_full = full || self.tray_at.is_some();
                    }
                    Err(e) => {
                        self.restore();
                        warn(e);
                    }
                }
            }
        }
        let now = Instant::now();
        let (motion, speed, power) = self.motion();
        if poll || windows_changed || self.geometry || self.hidden {
            let full = fullscreen(self.screen.rcMonitor, self.v["mode"] == 2);
            if full {
                if !self.hidden {
                    self.volume.close();
                    self.hide_peek();
                    self.menu.close();
                    self.hover(None);
                    self.drag = None;
                    unsafe {
                        ShowWindow(self.hwnd, SW_HIDE);
                        ShowWindow(self.glass, SW_HIDE);
                    }
                    self.hidden = true;
                }
                return Ok(false);
            }
            if self.hidden {
                self.hidden = false;
                self.show_at = now;
                self.layout_changed();
                WINDOWS.set(true);
            }
            let active = unsafe { GetForegroundWindow() };
            if active != self.active {
                self.active = active;
                self.dirty = true;
                for (t, item) in self.tiles.iter_mut().zip(&self.items) {
                    t.active = item.wins.contains(&active);
                }
            }
            if windows_changed {
                let wins = windows();
                if self.wins != wins {
                    self.wins = wins;
                    self.layout_changed();
                }
            }
            if poll && self.v["clock"] == true {
                let t = time(&self.v);
                if self.clock != t {
                    self.icons.remove(&self.clock);
                    self.clock = t;
                    cache_clock(&mut self.icons, &self.v, &self.clock);
                    for (item, tile) in self.items.iter_mut().zip(&mut self.tiles) {
                        if matches!(item.icon, Icon::Clock(_)) {
                            item.icon = Icon::Clock(self.clock.clone());
                            tile.icon = item.icon.clone();
                        }
                    }
                    self.dirty = true;
                }
            }
        }
        let geometry = self.geometry;
        if geometry {
            self.rebuild();
        }
        let mut anim = self.menu.tick(speed, power);
        if let Some(i) = self.over.filter(|&i| i < self.items.len()) {
            if self.drag.is_none()
                && !self.menu.open()
                && !self.volume.open()
                && self.v["preview"] == true
                && !self.items[i].wins.is_empty()
            {
                if self.since.elapsed().as_millis() >= 380 {
                    if self.preview.is_none() {
                        let h = self.items[i].wins[self.peek_index % self.items[i].wins.len()];
                        if self
                            .peek
                            .show(h, &self.layout, self.pos, i, self.screen.rcMonitor)
                        {
                            self.preview = Some((h, now));
                        } else {
                            self.since = now;
                        }
                    }
                    if let Some((_, t)) = self.preview {
                        let mut pt = unsafe { zeroed() };
                        unsafe {
                            GetCursorPos(&mut pt);
                        }
                        let h = unsafe { WindowFromPoint(pt) };
                        if h != self.hwnd && h != self.peek.hwnd {
                            let mut r: RECT = unsafe { zeroed() };
                            unsafe {
                                GetWindowRect(self.peek.hwnd, &mut r);
                            }
                            if pt.x < r.left - 48
                                || pt.x > r.right + 48
                                || pt.y < r.top - 48
                                || pt.y > r.bottom + 48
                            {
                                self.hover(None);
                            }
                        }
                        let a = if speed == 0. {
                            1.
                        } else {
                            (t.elapsed().as_secs_f32() * speed * 7.).min(1.)
                        };
                        if t.elapsed().as_secs_f32() * speed < 1. || speed == 0. {
                            self.peek.fade((a * 255.) as u8);
                        }
                        anim |= a < 1.;
                    }
                } else {
                    anim = true;
                }
            }
        }
        let mut draw = self.dirty;
        let z = number(&self.v, "zoom") as f32 / 100. - 1.;
        let rate = [1., 15., 12., 20., 13.][motion];
        let k = if motion == 0 {
            1.
        } else {
            1. - (-rate * dt * speed).exp()
        };
        for (i, f) in self.fx.iter_mut().enumerate() {
            let h = match self.over.map(|x| x.abs_diff(i)) {
                Some(0) => 1.,
                Some(1) => 0.42,
                Some(2) => 0.11,
                _ => 0.,
            };
            let active = self.tiles[i].active as u8 as f32;
            let mut hover = h * power;
            let mut lift = 0.;
            if let Some((id, start)) = self.launch {
                let t = start.elapsed().as_secs_f32() * speed * 2.6;
                if motion == 0 || t >= 1. {
                    self.launch = None
                } else if i == id {
                    lift = (t * std::f32::consts::PI).sin() * 14. * power;
                    anim = true;
                }
            }
            let t = self.since.elapsed().as_secs_f32() * speed;
            if motion == 3 && t < 0.5 && h > 0. {
                hover *= 1. + (t * 19.).sin() * (-6. * t).exp() * 0.65;
                anim = true
            }
            if motion == 4 && t < 0.7 && h > 0. {
                lift += ((t * 11.) - i as f32).sin() * hover * 4.;
                anim = true
            }
            let mut shift = 0.;
            if let Some((src, a, b)) = self.drag {
                if i == src && (a - b).abs() > 4. {
                    shift = b - a;
                    lift = 10.;
                    hover = 1.;
                } else if let Some(dst) = self.over {
                    if i > src && i <= dst {
                        shift = -8.
                    } else if i < src && i >= dst {
                        shift = 8.
                    }
                }
            }
            let scale = hover * z;
            lift += if motion == 2 { hover * 13. } else { hover * 5. }
                + scale * self.layout.slots[i].size * 0.42;
            for (val, target) in [
                (&mut f.hover, hover),
                (&mut f.active, active),
                (&mut f.shift, shift),
                (&mut f.scale, scale),
                (&mut f.lift, lift),
            ] {
                let delta = target - *val;
                if delta != 0. {
                    draw = true;
                    if delta.abs() < 0.004 || motion == 0 {
                        *val = target;
                    } else {
                        *val += k * delta;
                        anim = true;
                    }
                }
            }
        }
        let fade = if speed == 0. {
            1.
        } else {
            (self.show_at.elapsed().as_secs_f32() * speed * 5.).min(1.)
        };
        if fade < 1. {
            anim = true;
            draw = true;
        }
        if draw {
            let base = self
                .back
                .get_or_insert_with(|| background(&self.v, &self.layout));
            let pic = compose(
                &self.v,
                &self.layout,
                &self.tiles,
                &self.fx,
                &self.icons,
                base.clone(),
            );
            self.surface.show(
                self.hwnd,
                &pic,
                self.pos,
                (255. * (1. - (1. - fade).powi(3))) as u8,
            )?;
            if geometry {
                unsafe {
                    SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
                    );
                }
                backdrop(self.glass, self.hwnd, &self.layout, self.pos, &self.v);
            }
            self.dirty = fade < 1.;
        }
        if self.v["mode"] == 1 && self.guard.is_none() && fade >= 1. {
            match Guard::arm() {
                Ok(g) => {
                    self.guard = Some(g);
                    self.old_full = true;
                    self.checked = Instant::now();
                    self.layout_changed();
                }
                Err(e) => {
                    self.restore();
                    warn(e);
                }
            }
        }
        Ok(anim)
    }
    fn finish(&mut self) {
        self.guard = None;
        self.reserve.clear();
        self.hide_peek();
        self.menu.close();
        unsafe {
            ShowWindow(self.glass, SW_HIDE);
        }
        let (_, speed, power) = self.motion();
        if !self.hidden && speed > 0. {
            let pic = compose(
                &self.v,
                &self.layout,
                &self.tiles,
                &self.fx,
                &self.icons,
                background(&self.v, &self.layout),
            );
            let frames = (8. * power / speed).clamp(3., 16.) as u8;
            for i in (0..frames).rev() {
                let _ = self.surface.show(
                    self.hwnd,
                    &pic,
                    self.pos,
                    (255. * i as f32 / frames as f32) as u8,
                );
                thread::sleep(Duration::from_millis(13));
            }
        }
    }
}
pub fn run(version: Version, data: &[u8]) -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let (tx, rx) = mpsc::channel();
        let tid = windows_sys::Win32::System::Threading::GetCurrentThreadId();
        let mut msg: MSG = zeroed();
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        thread::spawn(move || {
            let mut input = io::stdin().lock();
            while let Ok(m) = receive::<_, Request>(&mut input) {
                if tx.send(m).is_err() {
                    return;
                }
                PostThreadMessageW(tid, WAKE, 0, 0);
            }
            let _ = tx.send(Request::Stop);
            PostThreadMessageW(tid, WAKE, 0, 0);
        });
        let Request::Init { api, values } = rx.recv_timeout(Duration::from_secs(6))? else {
            anyhow::bail!("Tesseloft required")
        };
        ensure!(api == API, "API");
        let m: Manifest = serde_json::from_slice(data)?;
        ensure!(
            m.id == ID && m.version == version,
            "DockGleam module mismatch"
        );
        let mut dock = Dock::new(m.normalize(&values))?;
        event(Event::Ready {
            api,
            id: ID.into(),
            version,
        })?;
        let mut last = Instant::now();
        let mut ping = last;
        let mut next_frame = last;
        'outer: loop {
            for _ in 0..128 {
                if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                if let Err(e) = dock.input(&msg) {
                    warn(e)
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            for req in rx.try_iter() {
                match req {
                    Request::Ping => {
                        ping = Instant::now();
                        event(Event::Pong)?;
                    }
                    Request::Configure { values } => {
                        dock.configure(m.normalize(&values));
                        event(Event::Applied)?;
                    }
                    Request::Command { id } if id == "restore" => dock.restore(),
                    Request::Stop => break 'outer,
                    _ => warn("Unknown request"),
                }
            }
            if ping.elapsed().as_secs() > 12 {
                break;
            }
            let now = Instant::now();
            if now >= next_frame {
                let anim = dock.update((now - last).as_secs_f32().clamp(0.001, 0.045))?;
                last = now;
                next_frame = if anim {
                    now + Duration::from_millis(15)
                } else {
                    now
                };
            }
            let delay = if next_frame > now {
                next_frame
                    .saturating_duration_since(Instant::now())
                    .as_millis()
                    .max(1) as u32
            } else if dock.volume.open() || dock.menu.open() || dock.preview.is_some() {
                65
            } else {
                460
            };
            MsgWaitForMultipleObjectsEx(0, null(), delay, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
        dock.finish();
        drop(dock);
        event(Event::Stopped)?;
        Ok(())
    }
}
