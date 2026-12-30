use crate::{ui::Action, vector::*};
use std::{
    collections::HashMap,
    mem::{size_of, zeroed},
    ptr::null_mut,
};
use tiny_skia::*;
use windows_sys::{
    core::w,
    Win32::{Foundation::RECT, Graphics::Gdi::*},
};
pub const WHITE: u32 = 0xffffff;
pub struct Palette {
    pub bg: u32,
    pub muted: u32,
    pub stage: u32,
    pub light: bool,
    pub rail: u32,
    pub card: u32,
    pub line: u32,
    pub text: u32,
    pub sub: u32,
    pub tint: u32,
    pub accent: u32,
    pub green: u32,
    pub red: u32,
    pub button: u32,
}
impl Palette {
    fn new(light: bool) -> Self {
        if light {
            Self {
                bg: 0xf8f8f6,
                rail: 0xefefec,
                card: 0xffffff,
                line: 0xe2e2de,
                text: 0x20211f,
                sub: 0x555650,
                muted: 0x686a64,
                tint: 0xe3e3de,
                accent: 0x97510c,
                green: 0x23684e,
                red: 0xaa3e32,
                button: 0xefefeb,
                stage: 0xe9e7df,
                light,
            }
        } else {
            Self {
                bg: 0x181918,
                rail: 0x121312,
                card: 0x202120,
                line: 0x333532,
                text: 0xf3f2ee,
                sub: 0xbcbdb7,
                muted: 0x9b9d96,
                tint: 0x282a27,
                accent: 0xffbc5e,
                green: 0x80c7a7,
                red: 0xf99783,
                button: 0x30322f,
                stage: 0x363734,
                light,
            }
        }
    }
}
#[derive(Clone)]
pub struct Hit {
    pub r: [f32; 4],
    pub action: Action,
}
impl Hit {
    pub fn has(&self, (x, y): (f32, f32)) -> bool {
        let [i, j, w, h] = self.r;
        x >= i && x < i + w && y >= j && y < j + h
    }
}
struct Text {
    r: [f32; 4],
    s: String,
    sz: i32,
    c: u32,
    weight: i32,
    flags: u32,
}
pub struct Paint {
    pub a: Art,
    pub pal: Palette,
    pub scale: f32,
    pub width: f32,
    pub height: f32,
    pub hits: Vec<Hit>,
    texts: Vec<Text>,
    pub mouse: (f32, f32),
}
const PATHS:[&str;12]=[
 "M 3 10 L 12 3 L 21 10 L 21 20 L 15 20 L 15 14 L 9 14 L 9 20 L 3 20 Z",
 "M 4 8 L 20 8 L 21 21 L 3 21 Z M 8 10 L 8 7 C 8 1 16 1 16 7 L 16 10",
 "M 3 3 L 10 3 L 10 10 L 3 10 Z M 14 3 L 21 3 L 21 10 L 14 10 Z M 3 14 L 10 14 L 10 21 L 3 21 Z M 14 14 L 21 14 L 21 21 L 14 21 Z",
 "M 3 6 L 7 6 M 12 6 L 21 6 M 3 12 L 13 12 M 18 12 L 21 12 M 3 18 L 6 18 M 11 18 L 21 18 M 7 4 L 11 4 L 11 8 L 7 8 Z M 13 10 L 17 10 L 17 14 L 13 14 Z M 6 16 L 10 16 L 10 20 L 6 20 Z",
 "M 10 2 L 14 2 L 15 5 L 19 5 L 21 9 L 19 12 L 21 15 L 19 19 L 15 19 L 14 22 L 10 22 L 9 19 L 5 19 L 3 15 L 5 12 L 3 9 L 5 5 L 9 5 Z M 12 8 C 17 8 17 16 12 16 C 7 16 7 8 12 8 Z",
 "M 2 12 L 7 12 L 10 4 L 14 20 L 17 12 L 22 12",
 "M 5 8 C 10 -1 22 5 21 13 M 5 3 L 5 8 L 10 8 M 19 16 C 15 25 2 20 3 11 M 19 21 L 19 16 L 14 16",
 "M 3 3 L 21 12 L 13 14 L 10 22 Z",
 "M 12 2 L 20 5 L 20 12 Q 19 18 12 22 Q 5 18 4 12 L 4 5 Z M 8 12 L 11 15 L 16 9",
 "M 6 12 L 18 12 M 12 6 L 18 12 L 12 18",
 "M 4 4 L 20 20 M 4 20 L 20 4",
 "M 12 3 L 12 21 M 3 12 L 21 12"
];
pub fn blend(a: u32, b: u32, t: f32) -> u32 {
    let mut out = 0;
    for i in [0, 8, 16] {
        out |= ((((a >> i) & 255) as f32 * (1. - t) + ((b >> i) & 255) as f32 * t) as u32) << i;
    }
    out
}
impl Paint {
    pub fn new(w: u32, h: u32, s: f32, light: bool, mouse: (f32, f32)) -> Self {
        let mut a = Art::new(w, h);
        a.t = Transform::from_scale(s, s);
        let pal = Palette::new(light);
        a.p.fill(color(pal.bg));
        Self {
            a,
            pal,
            scale: s,
            width: w as f32 / s,
            height: h as f32 / s,
            hits: vec![],
            texts: vec![],
            mouse: (mouse.0 / s, mouse.1 / s),
        }
    }
    pub fn icon(&mut self, x: f32, y: f32, i: usize, size: f32, c: u32) {
        let old = self.a.t;
        self.a.t = old.pre_translate(x, y).pre_scale(size / 24., size / 24.);
        self.a.shape(PATHS[i], 0, c, 1.9);
        self.a.t = old;
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: f32, y: f32, w: f32, s: impl Into<String>, sz: i32, c: u32, b: bool) {
        self.txt(
            [x, y, w, sz as f32 * 1.5],
            s,
            sz,
            c,
            b,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        )
    }
    pub fn txt(&mut self, r: [f32; 4], s: impl Into<String>, sz: i32, c: u32, b: bool, flags: u32) {
        self.texts.push(Text {
            r,
            s: s.into(),
            sz,
            c,
            weight: if b { 600 } else { 400 },
            flags: flags | DT_END_ELLIPSIS | DT_NOPREFIX,
        });
    }
    pub fn center(&mut self, r: [f32; 4], s: impl Into<String>, sz: i32, c: u32, b: bool) {
        self.txt(r, s, sz, c, b, DT_CENTER | DT_VCENTER | DT_SINGLELINE)
    }
    pub fn hit(&mut self, r: [f32; 4], action: Action) -> bool {
        let h = Hit { r, action };
        let hover = h.has(self.mouse);
        self.hits.push(h);
        hover
    }
    pub fn btn(&mut self, r: [f32; 4], s: &str, primary: bool, action: Action) {
        let [x, y, w, h] = r;
        let hover = self.hit(r, action);
        let bg = if primary {
            if self.pal.light {
                0x232421
            } else {
                0xf4f3eb
            }
        } else {
            self.pal.button
        };
        let fg = if primary {
            if self.pal.light {
                WHITE
            } else {
                0x181916
            }
        } else {
            self.pal.text
        };
        self.a
            .rect(x, y, w, h, 8., if hover { blend(bg, fg, 0.14) } else { bg });
        self.center(r, s, 14, fg, true)
    }
    pub fn toggle(&mut self, x: f32, y: f32, on: bool, action: Action) {
        let hover = self.hit([x - 3., y - 5., 49., 34.], action);
        let c = if on {
            self.pal.accent
        } else {
            blend(self.pal.line, self.pal.sub, 0.4)
        };
        self.a.rect(
            x,
            y,
            44.,
            24.,
            12.,
            if hover { blend(c, WHITE, 0.2) } else { c },
        );
        self.a.dot(
            x + if on { 32. } else { 12. },
            y + 12.,
            8.,
            if on && !self.pal.light {
                0x232421
            } else {
                WHITE
            },
        );
    }
    pub fn card(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.a.rect(x, y, w, h, 16., self.pal.line);
        self.a
            .rect(x + 1., y + 1., w - 2., h - 2., 15., self.pal.card);
    }
    pub fn finish(mut self) -> (Vec<u8>, Vec<Hit>) {
        unsafe {
            let p = &mut self.a.p;
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: p.width() as i32,
                biHeight: -(p.height() as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..zeroed()
            };
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                return (vec![], self.hits);
            }
            let old = SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as i32);
            let data = std::slice::from_raw_parts_mut(bits.cast::<u8>(), p.data().len());
            for c in p.data_mut().as_chunks_mut::<4>().0 {
                c.swap(0, 2);
            }
            data.copy_from_slice(p.data());
            let mut fonts = HashMap::new();
            for t in self.texts {
                let [x, y, w, h] = t.r;
                if t.s.is_empty() || y + h < 0. || y > self.height {
                    continue;
                }
                let s = self.scale;
                let q = |v: f32| (v * s).round() as i32;
                let mut r = RECT {
                    left: q(x),
                    top: q(y),
                    right: q(x + w),
                    bottom: q(y + h),
                };
                let font = fonts.entry((t.sz, t.weight)).or_insert_with(|| {
                    CreateFontW(
                        -q(t.sz as f32),
                        0,
                        0,
                        0,
                        t.weight,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        0,
                        0,
                        ANTIALIASED_QUALITY as u32,
                        0,
                        w!("Segoe UI"),
                    )
                });
                let before = SelectObject(dc, *font);
                SetTextColor(dc, t.c.swap_bytes() >> 8);
                let v: Vec<u16> = t.s.encode_utf16().chain([0]).collect();
                DrawTextW(dc, v.as_ptr(), -1, &mut r, t.flags);
                SelectObject(dc, before);
            }
            GdiFlush();
            let pixels = data.to_vec();
            for f in fonts.values() {
                DeleteObject(*f);
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            (pixels, self.hits)
        }
    }
}
