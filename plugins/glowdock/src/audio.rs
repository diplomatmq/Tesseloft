//! Small master-volume flyout for the current multimedia render endpoint.
//! Method order follows mmdeviceapi.h and endpointvolume.h in the Windows SDK.
use super::*;
use std::ffi::c_void;
use windows_sys::core::GUID;
type Ptr = *mut c_void;
type Release = unsafe extern "system" fn(Ptr) -> u32;
#[repr(C)]
struct Unknown {
    query: usize,
    add_ref: usize,
    release: Release,
}
#[repr(C)]
struct Enumerator {
    base: Unknown,
    enumerate: usize,
    default_device: unsafe extern "system" fn(Ptr, i32, i32, *mut Ptr) -> i32,
}
#[repr(C)]
struct Device {
    base: Unknown,
    activate: unsafe extern "system" fn(Ptr, *const GUID, u32, Ptr, *mut Ptr) -> i32,
}
#[repr(C)]
struct Endpoint {
    base: Unknown,
    callbacks_and_count: [usize; 3],
    set_db: usize,
    set: unsafe extern "system" fn(Ptr, f32, *const GUID) -> i32,
    get_db: usize,
    get: unsafe extern "system" fn(Ptr, *mut f32) -> i32,
    channel: [usize; 4],
    mute: unsafe extern "system" fn(Ptr, i32, *const GUID) -> i32,
    is_muted: unsafe extern "system" fn(Ptr, *mut i32) -> i32,
}
struct Interface(Ptr);
impl Interface {
    unsafe fn table<T>(&self) -> &T {
        &**(self.0 as *const *const T)
    }
}
impl Drop for Interface {
    fn drop(&mut self) {
        unsafe {
            (self.table::<Unknown>().release)(self.0);
        }
    }
}
fn connect() -> Result<Interface> {
    unsafe {
        let mut ptr = null_mut();
        let class = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
        let iid = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
        ensure!(
            CoCreateInstance(&class, null_mut(), CLSCTX_INPROC_SERVER, &iid, &mut ptr) >= 0
                && !ptr.is_null(),
            "Core Audio"
        );
        let devs = Interface(ptr);
        let mut p = null_mut();
        ensure!(
            (devs.table::<Enumerator>().default_device)(ptr, 0, 1, &mut p) >= 0 && !p.is_null(),
            "Нет устройства вывода"
        );
        let dev = Interface(p);
        let id = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);
        let mut vol = null_mut();
        ensure!(
            (dev.table::<Device>().activate)(p, &id, CLSCTX_ALL, null_mut(), &mut vol) >= 0
                && !vol.is_null(),
            "Нет доступа к громкости"
        );
        Ok(Interface(vol))
    }
}
thread_local! {static LEVEL:Cell<(f32,bool)>=const{Cell::new((0.,false))};}
pub struct Volume {
    pub hwnd: HWND,
    endpoint: Option<Interface>,
    last: Instant,
    pub dragging: bool,
}
impl Volume {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            endpoint: None,
            last: Instant::now(),
            dragging: false,
        }
    }
    pub fn open(&self) -> bool {
        self.endpoint.is_some()
    }
    pub fn close(&mut self) {
        if self.open() {
            unsafe {
                if self.dragging {
                    ReleaseCapture();
                }
                ShowWindow(self.hwnd, SW_HIDE);
            }
            self.dragging = false;
            self.endpoint = None;
        }
    }
    pub fn show(&mut self, screen: RECT, dpi: f32, edge: usize) -> Result<()> {
        unsafe {
            if self.open() {
                self.close();
                return Ok(());
            }
            self.endpoint = Some(connect()?);
            self.sync(None, false)?;
            let mut pt = zeroed();
            GetCursorPos(&mut pt);
            let q = |x: f32| (x * dpi) as i32;
            let (w, h) = (q(292.), q(78.));
            let mut x = pt.x - w / 2;
            let mut y = pt.y - h - q(36.);
            match edge {
                1 => y = pt.y + q(36.),
                2 => x = pt.x + q(40.),
                3 => x = pt.x - w - q(40.),
                _ => (),
            }
            x = x.min(screen.right - w - 6).max(screen.left + 6);
            y = y.min(screen.bottom - h - 6).max(screen.top + 6);
            self.last = Instant::now();
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let r = q(24.);
            SetWindowRgn(self.hwnd, CreateRoundRectRgn(0, 0, w + 1, h + 1, r, r), 1);
            InvalidateRect(self.hwnd, null(), 0);
            Ok(())
        }
    }
    fn sync(&self, value: Option<f32>, toggle: bool) -> Result<()> {
        unsafe {
            let Some(dev) = &self.endpoint else {
                return Ok(());
            };
            let t = dev.table::<Endpoint>();
            let mut muted = 0;
            let mut n = 0.;
            ensure!((t.is_muted)(dev.0, &mut muted) >= 0, "GetMute");
            if toggle || value.is_some() && muted != 0 {
                ensure!((t.mute)(dev.0, (muted == 0) as i32, null()) >= 0, "Mute");
                muted = (muted == 0) as i32;
            }
            if let Some(n) = value {
                ensure!((t.set)(dev.0, n.clamp(0., 1.), null()) >= 0, "SetVolume");
            }
            ensure!((t.get)(dev.0, &mut n) >= 0, "GetVolume");
            if LEVEL.replace((n, muted != 0)) != (n, muted != 0) {
                InvalidateRect(self.hwnd, null(), 0);
            }
            Ok(())
        }
    }
    pub fn handle(&mut self, msg: u32, w: usize, x: f32, y: f32) -> Result<()> {
        unsafe {
            let s = GetDpiForWindow(self.hwnd) as f32 / 96.;
            self.last = Instant::now();
            match msg {
                WM_LBUTTONDOWN if y / s < 35. => return self.sync(None, true),
                WM_LBUTTONDOWN => {
                    SetCapture(self.hwnd);
                    self.dragging = true;
                }
                WM_LBUTTONUP => {
                    self.dragging = false;
                    ReleaseCapture();
                    return Ok(());
                }
                WM_MOUSEWHEEL => {
                    return self.sync(
                        Some(LEVEL.get().0 + if (w >> 16) as i16 > 0 { 0.02 } else { -0.02 }),
                        false,
                    )
                }
                WM_MOUSEMOVE if self.dragging => (),
                _ => return Ok(()),
            }
            self.sync(Some((x / s - 20.) / 252.), false)
        }
    }
    pub fn tick(&mut self) {
        if !self.open() {
            return;
        }
        unsafe {
            let mut p = zeroed();
            GetCursorPos(&mut p);
            if !self.dragging
                && WindowFromPoint(p) != self.hwnd
                && (self.last.elapsed().as_secs() > 3
                    || self.last.elapsed().as_millis() > 150
                        && (GetAsyncKeyState(VK_LBUTTON as i32) < 0
                            || GetAsyncKeyState(VK_ESCAPE as i32) < 0))
            {
                self.close();
                return;
            }
        }
        if self.sync(None, false).is_err() {
            self.close();
        }
    }
}
pub unsafe fn paint(h: HWND) {
    let mut ps = zeroed();
    let dc = BeginPaint(h, &mut ps);
    let s = GetDpiForWindow(h) as f32 / 96.;
    let q = |x: f32| (x * s).round() as i32;
    let (level, mute) = LEVEL.get();
    let bg = CreateSolidBrush(0x252120);
    let track = CreateSolidBrush(0x534c49);
    let gold = CreateSolidBrush(if mute { 0x9a9594 } else { 0x65bdff });
    let mut r = zeroed();
    GetClientRect(h, &mut r);
    FillRect(dc, &r, bg);
    let font = CreateFontW(
        -q(15.),
        0,
        0,
        0,
        600,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        ANTIALIASED_QUALITY as u32,
        0,
        w!("Segoe UI"),
    );
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, 0xf6f5f4);
    r.left = q(19.);
    r.right = q(273.);
    r.top = q(10.);
    r.bottom = q(36.);
    DrawTextW(
        dc,
        if mute {
            w!("Включить звук")
        } else {
            w!("Выключить звук")
        },
        -1,
        &mut r,
        DT_VCENTER | DT_SINGLELINE,
    );
    DrawTextW(
        dc,
        wide(&format!("{}%", (level * 100.).round() as u32)).as_ptr(),
        -1,
        &mut r,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
    );
    r.left = q(20.);
    r.right = q(272.);
    r.top = q(50.);
    r.bottom = q(55.);
    FillRect(dc, &r, track);
    r.right = q(20. + 252. * level);
    FillRect(dc, &r, gold);
    SelectObject(dc, gold);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    Ellipse(dc, r.right - q(8.), q(44.), r.right + q(8.), q(61.));
    SelectObject(dc, pen);
    SelectObject(dc, GetStockObject(WHITE_BRUSH));
    SelectObject(dc, old);
    for obj in [font, bg, track, gold] {
        DeleteObject(obj);
    }
    EndPaint(h, &ps);
}
