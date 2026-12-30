//! Modeless chooser. It never nests a blocking shell menu in the SDK heartbeat.
use super::*;
use std::cell::RefCell;
#[derive(Clone)]
pub enum Choice {
    Open(String),
    Focus(HWND),
    Pins(Vec<Pin>),
    Restore,
    Veyra,
    Key(u8),
}
#[derive(Default)]
struct Rows {
    labels: Vec<String>,
    first: usize,
    over: Option<usize>,
    height: i32,
}
thread_local! {static ROWS:RefCell<Rows>=RefCell::default();}
pub unsafe fn paint(h: HWND) {
    let mut ps = zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut client = zeroed();
    GetClientRect(h, &mut client);
    let bg = CreateSolidBrush(0x28211f);
    let hot = CreateSolidBrush(0x584539);
    FillRect(dc, &client, bg);
    ROWS.with(|state| {
        let rows = state.borrow();
        let line = rows.height;
        let font = CreateFontW(
            -line * 4 / 10,
            0,
            0,
            0,
            500,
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
        SetTextColor(dc, 0xfff6f0);
        for (i, s) in rows.labels.iter().enumerate().skip(rows.first).take(10) {
            let top = (i - rows.first) as i32 * line;
            let mut r = RECT {
                left: 0,
                right: client.right,
                top,
                bottom: top + line,
            };
            if Some(i) == rows.over {
                FillRect(dc, &r, hot);
            }
            r.left += line / 2;
            r.right -= line / 3;
            DrawTextW(
                dc,
                wide(s).as_ptr(),
                -1,
                &mut r,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
        }
        SelectObject(dc, old);
        DeleteObject(font);
    });
    DeleteObject(bg);
    DeleteObject(hot);
    EndPaint(h, &ps);
}
pub struct Menu {
    pub hwnd: HWND,
    actions: Vec<Choice>,
    at: Instant,
    origin: (i32, i32),
    down: bool,
}
impl Menu {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            actions: vec![],
            at: Instant::now(),
            origin: (0, 0),
            down: false,
        }
    }
    pub fn open(&self) -> bool {
        !self.actions.is_empty()
    }
    pub fn show(&mut self, choices: Vec<(String, Choice)>, area: RECT, dpi: f32, edge: usize) {
        unsafe {
            self.close();
            if choices.is_empty() {
                return;
            }
            let line = (36. * dpi) as i32;
            let width = (272. * dpi) as i32;
            let height = line * choices.len().min(10) as i32;
            let mut p = zeroed();
            GetCursorPos(&mut p);
            let x = match edge {
                2 => p.x + 16,
                3 => p.x - width - 16,
                _ => p.x - width / 2,
            };
            let y = match edge {
                0 => p.y - height - 22,
                1 => p.y + 22,
                _ => p.y - height / 2,
            };
            self.origin = (
                (x.min(area.right - width - 4)).max(area.left + 4),
                (y.min(area.bottom - height - 4)).max(area.top + 4),
            );
            let (labels, acts) = choices.into_iter().unzip();
            self.actions = acts;
            self.at = Instant::now();
            ROWS.with(|s| {
                *s.borrow_mut() = Rows {
                    labels,
                    height: line,
                    ..Default::default()
                }
            });
            self.down = false;
            SetLayeredWindowAttributes(self.hwnd, 0, 0, LWA_ALPHA);
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                self.origin.0,
                self.origin.1,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let r = (18. * dpi) as i32;
            SetWindowRgn(
                self.hwnd,
                CreateRoundRectRgn(0, 0, width + 1, height + 1, r, r),
                1,
            );
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    pub fn tick(&mut self, motion: f32, power: f32) -> bool {
        unsafe {
            if !self.open() {
                return false;
            }
            let mut pt = zeroed();
            GetCursorPos(&mut pt);
            let h = WindowFromPoint(pt);
            if h != self.hwnd
                && self.at.elapsed().as_millis() > 140
                && (GetAsyncKeyState(VK_LBUTTON as i32) < 0
                    || GetAsyncKeyState(VK_RBUTTON as i32) < 0
                    || GetAsyncKeyState(VK_ESCAPE as i32) < 0)
            {
                self.close();
                return false;
            }
            let t = if motion == 0. {
                1.
            } else {
                (self.at.elapsed().as_secs_f32() * motion * 7.).min(1.)
            };
            let a = 1. - (1. - t).powi(3);
            if !self.down {
                SetLayeredWindowAttributes(self.hwnd, 0, (a * 255.) as u8, LWA_ALPHA);
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    self.origin.0,
                    self.origin.1 + ((1. - a) * 12. * power) as i32,
                    0,
                    0,
                    SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                self.down = t >= 1.;
            }
            !self.down
        }
    }
    pub fn handle(&mut self, msg: u32, w: usize, y: i32) -> Option<Choice> {
        if !self.open() {
            return None;
        }
        let selected = ROWS.with(|s| {
            let mut r = s.borrow_mut();
            if msg == WM_MOUSEWHEEL {
                r.first = if (w >> 16) as i16 > 0 {
                    r.first.saturating_sub(1)
                } else {
                    (r.first + 1).min(r.labels.len().saturating_sub(10))
                };
            }
            let i = r.first + (y.max(0) / r.height) as usize;
            if r.over != Some(i) || msg == WM_MOUSEWHEEL {
                r.over = Some(i);
                unsafe {
                    InvalidateRect(self.hwnd, null(), 0);
                }
            }
            if msg == WM_LBUTTONUP {
                self.actions.get(i).cloned()
            } else {
                None
            }
        });
        if selected.is_some() {
            self.close();
        }
        selected
    }
    pub fn close(&mut self) {
        if self.open() {
            self.actions.clear();
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}
