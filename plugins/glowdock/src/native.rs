use super::*;
use std::path::Path;
use tiny_skia::Pixmap;
use windows_sys::Win32::{
    Graphics::Dwm::*,
    System::{SystemInformation::GetLocalTime, Threading::*},
    UI::{Controls::MARGINS, Input::KeyboardAndMouse::*},
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn time(v: &Values) -> String {
    unsafe {
        let mut t = zeroed();
        GetLocalTime(&mut t);
        time_label(v, t.wHour, t.wMinute, t.wSecond, t.wDay, t.wMonth, t.wYear)
    }
}
#[test]
fn clock_at_day_boundaries() {
    let mut v = super::super::design::manifest().normalize(&Values::new());
    assert_eq!(time_label(&v, 0, 5, 9, 1, 2, 2026), "00:05");
    v.insert("hours".into(), 1.into());
    v.insert("seconds".into(), true.into());
    v.insert("date".into(), true.into());
    assert_eq!(
        time_label(&v, 0, 5, 9, 1, 2, 2026),
        "12:05:09 AM\n01.02.2026"
    );
    assert_eq!(
        time_label(&v, 12, 35, 2, 31, 12, 2026),
        "12:35:02 PM\n31.12.2026"
    );
}
fn time_label(v: &Values, h: u16, m: u16, s: u16, d: u16, mon: u16, y: u16) -> String {
    let mut text = if v["hours"] == 1 {
        format!("{}:{m:02}", (h + 11) % 12 + 1)
    } else {
        format!("{h:02}:{m:02}")
    };
    if v["seconds"] == true {
        text.push_str(&format!(":{s:02}"));
    }
    if v["hours"] == 1 {
        text.push_str(if h >= 12 { " PM" } else { " AM" });
    }
    if v["date"] == true {
        text.push_str(&format!("\n{d:02}.{mon:02}.{y}"));
    }
    text
}
pub(crate) fn clock_sample(v: &Values) -> String {
    time_label(v, 19, 28, 35, 28, 12, 2026)
}
pub(crate) fn cache_clock(cache: &mut Cache, v: &Values, label: &str) {
    unsafe {
        let font = number(v, "clocksize") as i32 * 3;
        let rows = label.lines().count() as i32;
        let width = font
            * if v["seconds"] == true && v["hours"] == 1 {
                7
            } else if v["hours"] == 1 || v["seconds"] == true || rows == 2 {
                5
            } else {
                4
            };
        let height = font * rows;
        let Ok(d) = Dib::new(width, height) else {
            return;
        };
        let buffer = std::slice::from_raw_parts_mut(d.bits, (width * height * 4) as usize);
        buffer.fill(0);
        let face = wide(["Segoe UI", "Consolas", "Georgia"][number(v, "clockfont")]);
        SetBkMode(d.dc, TRANSPARENT as i32);
        SetTextColor(d.dc, 0xffffff);
        for (i, line) in label.lines().enumerate() {
            let font_h = if i > 0 { font * 72 / 100 } else { font };
            let f = CreateFontW(
                -font_h,
                0,
                0,
                0,
                if v["clockbold"] == true { 600 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                face.as_ptr(),
            );
            let old = SelectObject(d.dc, f);
            let mut r = RECT {
                left: 0,
                right: width,
                top: i as i32 * font,
                bottom: (i as i32 + 1) * font,
            };
            DrawTextW(
                d.dc,
                wide(line).as_ptr(),
                -1,
                &mut r,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
            );
            SelectObject(d.dc, old);
            DeleteObject(f);
        }
        GdiFlush();
        let c = ink(v);
        let mut pic = Pixmap::new(width as u32, height as u32).unwrap();
        for (src, px) in buffer
            .chunks_exact(4)
            .zip(pic.data_mut().chunks_exact_mut(4))
        {
            let a = src[1] as u32;
            for i in 0..3 {
                px[i] = (((c >> (16 - 8 * i)) & 255) * a / 255) as u8;
            }
            px[3] = a as u8;
        }
        cache.insert(label.into(), pic);
    }
}
pub fn rect(r: RECT) -> [i32; 4] {
    [r.left, r.top, r.right, r.bottom]
}
pub fn name(h: HWND) -> String {
    unsafe {
        let mut b = [0; 128];
        let n = GetClassNameW(h, b.as_mut_ptr(), 128);
        String::from_utf16_lossy(&b[..n as usize])
    }
}
pub fn caption(h: HWND) -> String {
    unsafe {
        let mut b = [0; 512];
        let n = GetWindowTextW(h, b.as_mut_ptr(), 512);
        String::from_utf16_lossy(&b[..n as usize])
    }
}
pub fn path(h: HWND) -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !p.is_null() {
            let mut buf = [0; 2048];
            let mut n = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n);
            CloseHandle(p);
            if ok != 0 {
                return String::from_utf16_lossy(&buf[..n as usize]);
            }
        }
        format!("@{pid}")
    }
}
pub fn windows() -> Vec<(HWND, String)> {
    unsafe extern "system" fn each(h: HWND, data: isize) -> i32 {
        if IsWindowVisible(h) == 0
            || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
            || (!GetWindow(h, GW_OWNER).is_null()
                && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_APPWINDOW == 0)
        {
            return 1;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            4,
        );
        if cloaked != 0
            || GetWindowTextLengthW(h) == 0
            || matches!(
                name(h).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            )
        {
            return 1;
        }
        let list = &mut *(data as *mut Vec<(HWND, String)>);
        list.push((h, path(h)));
        1
    }
    let mut list: Vec<(HWND, String)> = vec![];
    unsafe {
        EnumWindows(Some(each), (&mut list as *mut Vec<(HWND, String)>) as isize);
    }
    list.sort_by_key(|x| x.0 as usize);
    list
}
pub fn fullscreen(m: RECT, auto: bool) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        let mut r = zeroed();
        if h.is_null()
            || IsIconic(h) != 0
            || GetWindowRect(h, &mut r) == 0
            || matches!(
                name(h).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            )
        {
            return false;
        }
        let extra = if auto { (m.bottom - m.top) / 12 } else { 1 };
        let covers = r.left <= m.left + extra
            && r.right >= m.right - extra
            && r.top <= m.top + extra
            && r.bottom >= m.bottom - extra;
        covers
            && (auto || IsZoomed(h) == 0 || GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION == 0)
    }
}
pub fn monitor(i: usize) -> (MONITORINFO, f32) {
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, p: isize) -> i32 {
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..zeroed()
        };
        if GetMonitorInfoW(h, &mut m) != 0 {
            (&mut *(p as *mut Vec<(HMONITOR, MONITORINFO)>)).push((h, m));
        }
        1
    }
    unsafe {
        let mut v: Vec<(HMONITOR, MONITORINFO)> = vec![];
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(each),
            (&mut v as *mut Vec<(HMONITOR, MONITORINFO)>) as isize,
        );
        v.sort_by_key(|(_, m)| (m.dwFlags & 1 == 0, m.rcMonitor.left, m.rcMonitor.top));
        let &(h, m) = v.get(i).unwrap_or(&v[0]);
        let (mut x, mut y) = (96, 96);
        GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (m, (x as f32 / 96.).clamp(0.75, 4.))
    }
}

pub fn fullpath(p: &str) -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    match p {
        "explorer.exe" => format!(r"{root}\explorer.exe"),
        "notepad.exe" | "calc.exe" => format!(r"{root}\System32\{p}"),
        _ => p.into(),
    }
}
pub fn launch(s: &str) -> Result<()> {
    let p = fullpath(s);
    ensure!(
        p.starts_with("ms-settings:") || valid_path(&p) && Path::new(&p).exists(),
        "Недоступно: {p}"
    );
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            wide(&p).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(result as usize > 32, "Не удалось открыть {p}");
    Ok(())
}
pub fn switch(h: HWND) {
    unsafe {
        if IsIconic(h) != 0 {
            ShowWindowAsync(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
    }
}
pub fn open_tray() {
    unsafe {
        let shell = FindWindowW(w!("Shell_TrayWnd"), null());
        if shell.is_null() {
            return;
        }
        ShowWindowAsync(shell, SW_SHOWNOACTIVATE);
        let notify = FindWindowExW(shell, null_mut(), w!("TrayNotifyWnd"), null());
        let arrow = if !notify.is_null() {
            FindWindowExW(notify, null_mut(), w!("Button"), null())
        } else {
            null_mut()
        };
        // Windows 10 exposes the overflow button. The shell keyboard focus is
        // also available on newer builds using the XAML notification area.
        shortcut(b'B');
        if !arrow.is_null() {
            PostMessageW(arrow, BM_CLICK, 0, 0);
        }
    }
}
pub fn tray_in_use() -> bool {
    unsafe {
        let mut pt = zeroed();
        GetCursorPos(&mut pt);
        let hovered = GetAncestor(WindowFromPoint(pt), GA_ROOT);
        let overflow = FindWindowW(w!("NotifyIconOverflowWindow"), null());
        (!overflow.is_null() && IsWindowVisible(overflow) != 0)
            || matches!(
                name(hovered).as_str(),
                "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "TopLevelWindowForOverflowXamlIsland"
                    | "#32768"
            )
    }
}
pub fn calendar() {
    unsafe {
        keybd_event(VK_MENU as u8, 0, 0, 0);
        shortcut(b'D');
        keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}
pub fn shortcut(key: u8) {
    unsafe {
        let win = VK_LWIN as u8;
        let mut keys = vec![(win, 0)];
        if key != 0 {
            keys.extend([(key, 0), (key, KEYEVENTF_KEYUP)]);
        }
        keys.push((win, KEYEVENTF_KEYUP));
        let keys = keys
            .into_iter()
            .map(|(k, f)| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: k as u16,
                        dwFlags: f,
                        ..zeroed()
                    },
                },
            })
            .collect::<Vec<_>>();
        SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32);
    }
}
pub struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}
impl Dib {
    pub fn new(w: i32, h: i32) -> Result<Self> {
        unsafe {
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..zeroed()
            };
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                anyhow::bail!("DIB allocation")
            }
            let old = SelectObject(dc, bmp);
            Ok(Self {
                dc,
                bmp,
                old,
                bits: bits.cast(),
                w,
                h,
            })
        }
    }
    pub fn show(&mut self, h: HWND, pic: &Pixmap, at: (i32, i32), alpha: u8) -> Result<()> {
        unsafe {
            if (self.w, self.h) != (pic.width() as i32, pic.height() as i32) {
                *self = Self::new(pic.width() as i32, pic.height() as i32)?;
            }
            let data = std::slice::from_raw_parts_mut(self.bits, pic.data().len());
            data.copy_from_slice(pic.data());
            for p in data.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
            PRINT.set((h, self.dc, self.w, self.h));
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            ensure!(
                UpdateLayeredWindow(
                    h,
                    null_mut(),
                    &POINT { x: at.0, y: at.1 },
                    &SIZE {
                        cx: self.w,
                        cy: self.h
                    },
                    self.dc,
                    &POINT { x: 0, y: 0 },
                    0,
                    &blend,
                    ULW_ALPHA
                ) != 0,
                "UpdateLayeredWindow: {}",
                std::io::Error::last_os_error()
            );
            Ok(())
        }
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
pub fn load_icon(path: &str, cache: &mut Cache) {
    unsafe {
        if cache.contains_key(path) || matches!(path, "explorer.exe" | "notepad.exe" | "calc.exe") {
            return;
        }
        let mut s: SHFILEINFOW = zeroed();
        let original = fullpath(path);
        if SHGetFileInfoW(
            wide(&original).as_ptr(),
            0,
            &mut s,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        ) == 0
        {
            return;
        }
        let icon = s.hIcon;
        let n = 48;
        if let Ok(d) = Dib::new(n, n) {
            let b = std::slice::from_raw_parts_mut(d.bits, (n * n * 4) as usize);
            b.fill(0);
            DrawIconEx(d.dc, 0, 0, icon, n, n, 0, null_mut(), DI_NORMAL);
            GdiFlush();
            let alpha = b.chunks_exact(4).any(|c| c[3] > 0);
            for c in b.as_chunks_mut::<4>().0 {
                c.swap(0, 2);
                if !alpha && c[..3] != [0; 3] {
                    c[3] = 255;
                }
                for j in 0..3 {
                    c[j] = c[j].min(c[3]);
                }
            }
            let mut p = Pixmap::new(n as u32, n as u32).unwrap();
            p.data_mut().copy_from_slice(b);
            cache.insert(path.to_owned(), p);
        }
        DestroyIcon(icon);
    }
}
pub struct Reserve {
    hwnd: HWND,
    registered: bool,
    last: Option<([i32; 4], u32, i32)>,
    result: [i32; 4],
}
impl Reserve {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            registered: false,
            last: None,
            result: [0; 4],
        }
    }
    pub fn clear(&mut self) {
        unsafe {
            if self.registered {
                SHAppBarMessage(
                    ABM_REMOVE,
                    &mut APPBARDATA {
                        cbSize: size_of::<APPBARDATA>() as u32,
                        hWnd: self.hwnd,
                        ..zeroed()
                    },
                );
                self.registered = false;
            }
            self.last = None;
        }
    }
    pub fn place(
        &mut self,
        m: MONITORINFO,
        l: &Layout,
        margin: i32,
        reserve: bool,
    ) -> Result<[i32; 4]> {
        unsafe {
            if !reserve {
                self.clear();
                return Ok(rect(m.rcWork));
            }
            let edge = [ABE_BOTTOM, ABE_TOP, ABE_LEFT, ABE_RIGHT][l.edge];
            let d = (l.thick * l.scale).ceil() as i32 + margin;
            let key = (rect(m.rcMonitor), edge, d);
            if self.last == Some(key) {
                return Ok(self.result);
            }
            let mut app = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: self.hwnd,
                uEdge: edge,
                rc: m.rcMonitor,
                uCallbackMessage: BAR,
                ..zeroed()
            };
            if !self.registered {
                self.registered = SHAppBarMessage(ABM_NEW, &mut app) != 0;
                ensure!(self.registered, "Windows AppBar недоступен");
            }
            for stage in [ABM_QUERYPOS, ABM_SETPOS] {
                let r = &mut app.rc;
                match edge {
                    ABE_LEFT => r.right = r.left + d,
                    ABE_RIGHT => r.left = r.right - d,
                    ABE_TOP => r.bottom = r.top + d,
                    _ => r.top = r.bottom - d,
                }
                ensure!(
                    SHAppBarMessage(stage, &mut app) != 0,
                    "AppBar: ошибка размещения"
                );
            }
            let r = app.rc;
            self.last = Some(key);
            self.result = rect(r);
            SetWindowPos(
                self.hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            Ok(self.result)
        }
    }
    pub fn invalidate(&mut self) {
        self.last = None;
    }
}
impl Drop for Reserve {
    fn drop(&mut self) {
        self.clear()
    }
}
pub fn backdrop(h: HWND, main: HWND, l: &Layout, pos: (i32, i32), v: &Values) -> bool {
    unsafe {
        let kind = DWMSBT_TRANSIENTWINDOW;
        if v["blur"] != true
            || DwmSetWindowAttribute(
                h,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                (&kind as *const i32).cast(),
                4,
            ) < 0
            || DwmExtendFrameIntoClientArea(
                h,
                &MARGINS {
                    cxLeftWidth: -1,
                    ..zeroed()
                },
            ) < 0
        {
            ShowWindow(h, SW_HIDE);
            return false;
        }
        let region = CreateRectRgn(0, 0, 0, 0);
        let q = |n: f32| (n * l.scale).round() as i32;
        for &(x, w) in &l.panels {
            let [x, y, w, h] = l.rect(x, w);
            let d = q(number(v, "radius") as f32 * 2.);
            let sub = CreateRoundRectRgn(q(x), q(y), q(x + w) + 1, q(y + h) + 1, d, d);
            CombineRgn(region, region, sub, RGN_OR);
            DeleteObject(sub);
        }
        if SetWindowRgn(h, region, 0) == 0 {
            DeleteObject(region);
            return false;
        }
        SetWindowPos(
            h,
            main,
            pos.0,
            pos.1,
            l.w as i32,
            l.h as i32,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        true
    }
}
pub struct Peek {
    pub hwnd: HWND,
    thumb: isize,
    props: DWM_THUMBNAIL_PROPERTIES,
}
impl Peek {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            thumb: 0,
            props: unsafe { zeroed() },
        }
    }
    pub fn hide(&mut self) {
        unsafe {
            if self.thumb != 0 {
                DwmUnregisterThumbnail(self.thumb);
                self.thumb = 0;
            }
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }
    pub fn show(&mut self, h: HWND, l: &Layout, pos: (i32, i32), index: usize, area: RECT) -> bool {
        unsafe {
            self.hide();
            let mut id = 0;
            if DwmRegisterThumbnail(self.hwnd, h, &mut id) < 0 {
                return false;
            }
            self.thumb = id;
            let mut sz = zeroed();
            if DwmQueryThumbnailSourceSize(id, &mut sz) < 0 || sz.cx <= 0 || sz.cy <= 0 {
                self.hide();
                return false;
            }
            let scale = (260. / sz.cx as f32).min(162. / sz.cy as f32) * l.scale;
            let (w, h) = ((scale * sz.cx as f32) as i32, (scale * sz.cy as f32) as i32);
            let (x, y) = l.xy(
                l.slots[index].mid,
                l.thick / 2. + 14. + (if l.vertical { w } else { h }) as f32 / 2. / l.scale,
            );
            let x = (pos.0 + (x * l.scale) as i32 - w / 2)
                .min(area.right - w - 8)
                .max(area.left + 4);
            let y = (pos.1 + (y * l.scale) as i32 - h / 2)
                .min(area.bottom - h - 8)
                .max(area.top + 4);
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            self.props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY,
                rcDestination: RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                },
                fVisible: 1,
                ..zeroed()
            };
            if !self.fade(0) {
                self.hide();
                return false;
            }
            true
        }
    }
    pub fn fade(&mut self, a: u8) -> bool {
        self.props.opacity = a;
        unsafe { DwmUpdateThumbnailProperties(self.thumb, &self.props) >= 0 }
    }
}
impl Drop for Peek {
    fn drop(&mut self) {
        self.hide()
    }
}
