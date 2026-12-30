//! Device independent layout shared by the native bar, the editor and the catalog.
use crate::design::*;
use std::collections::HashMap;
use tiny_skia::*;
use veyra_sdk::Values;

#[derive(Clone, Debug, PartialEq)]
pub enum Icon {
    Start,
    Search,
    File(String),
    Group(Vec<String>),
    Clock(String),
    Tray,
    Volume,
    System,
    Art(usize),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub icon: Icon,
    pub block: usize,
    pub count: usize,
    pub active: bool,
}
impl Tile {
    pub fn new(icon: Icon, block: usize) -> Self {
        Self {
            icon,
            block,
            active: false,
            count: 0,
        }
    }
}
pub type Cache = HashMap<String, Pixmap>;
#[derive(Clone, Debug)]
pub struct Slot {
    pub mid: f32,
    pub size: f32,
    pub span: f32,
}
pub fn filled(v: &Values) -> bool {
    v["reserve"] == true && v["fill"] == true
}
pub struct Layout {
    pub slots: Vec<Slot>,
    pub panels: Vec<(f32, f32)>,
    pub breaks: Vec<f32>,
    pub length: f32,
    pub thick: f32,
    pub pad: f32,
    pub vertical: bool,
    pub edge: usize,
    pub scale: f32,
    pub w: u32,
    pub h: u32,
}
impl Layout {
    pub fn new(v: &Values, tiles: &[Tile], dpi: f32, available: f32) -> Self {
        let n = |k| number(v, k) as f32;
        let edge = number(v, "edge");
        let vertical = edge > 1;
        let icon = n("icon");
        let gap = n("gap");
        let pad = n("padding") + 3.;
        let thick = n(if vertical { "width" } else { "height" })
            .max(icon + 2. * n("padding"))
            .max(icon + 12.);
        let islands = v["layout"] == 4 && !filled(v);
        let mut panels = vec![];
        let mut breaks = vec![];
        let mut slots = vec![];
        let mut pos = pad;
        let mut start = 0.;
        let mut block = 0;
        for (i, t) in tiles.iter().enumerate() {
            if i > 0 {
                if t.block != block {
                    if islands {
                        panels.push((start, pos + pad - start));
                        start = pos + pad + n("groupgap");
                        pos = start + pad;
                    } else {
                        let space = gap + n("groupgap") + if v["separator"] == 0 { 0. } else { 6. };
                        breaks.push(pos + space / 2.);
                        pos += space;
                    }
                } else {
                    pos += gap;
                }
            }
            block = t.block;
            let size = if matches!(
                t.icon,
                Icon::Start | Icon::Search | Icon::Clock(_) | Icon::Volume | Icon::System
            ) {
                icon * n("widget") / 100.
            } else {
                icon
            };
            let span = if matches!(t.icon, Icon::Clock(_)) {
                let cw = n("clocksize")
                    * if v["seconds"] == true && v["hours"] == 1 {
                        6.5
                    } else if v["seconds"] == true || v["hours"] == 1 {
                        4.88
                    } else if v["date"] == true {
                        4.2
                    } else {
                        3.35
                    };
                if vertical {
                    size.max(n("clocksize") * 2.35)
                } else {
                    cw
                }
            } else if matches!(t.icon, Icon::Tray) {
                size * 0.58
            } else {
                size
            };
            slots.push(Slot {
                mid: pos + span / 2.,
                size,
                span,
            });
            pos += span;
        }
        let natural = pos + pad;
        panels.push((start, natural - start));
        let room = (available / dpi - 32.).max(32.);
        let length = if filled(v) {
            natural.max(available / dpi)
        } else {
            natural.max(room * n("length") / 100.)
        };
        let extra = length - natural;
        if islands {
            let last = (panels.len() - 1) as f32;
            let mut j = 0.;
            for (i, s) in slots.iter_mut().enumerate() {
                if i > 0 && tiles[i].block != tiles[i - 1].block {
                    j += 1.;
                }
                s.mid += if last > 0. {
                    extra * j / last
                } else {
                    extra / 2.
                };
            }
            for (i, p) in panels.iter_mut().enumerate() {
                if last > 0. {
                    p.0 += extra * i as f32 / last;
                } else {
                    p.1 += extra;
                }
            }
        } else {
            panels[0].1 = length;
            let weights = |b: usize| {
                if (v["layout"] == 5 && b <= 1) || b == 0 {
                    0.
                } else if b == 3 {
                    1.
                } else {
                    0.5
                }
            };
            for (i, s) in slots.iter_mut().enumerate() {
                s.mid += extra * weights(tiles[i].block);
            }
            if extra > 0. {
                breaks.clear();
                for i in 1..tiles.len() {
                    if tiles[i].block != tiles[i - 1].block {
                        breaks.push(
                            slots[i].mid - slots[i].span / 2. - gap / 2. - n("groupgap") / 2. - 3.,
                        );
                    }
                }
            }
        }
        let scale = dpi.min(available.max(1.) / (length + if filled(v) { 0. } else { 32. }));
        let pad = 16. + icon * (n("zoom") / 100. - 1.) * 0.8 + icon * 0.4;
        let long = ((length + 32.) * scale).ceil().max(1.) as u32;
        let cross = ((thick + pad + 16.) * scale).ceil().max(1.) as u32;
        let (w, h) = if vertical {
            (cross, long)
        } else {
            (long, cross)
        };
        Self {
            slots,
            panels,
            breaks,
            length,
            thick,
            pad,
            vertical,
            edge,
            scale,
            w,
            h,
        }
    }
    pub fn side(&self) -> f32 {
        if matches!(self.edge, 0 | 3) {
            -1.
        } else {
            1.
        }
    }
    pub fn xy(&self, u: f32, offset: f32) -> (f32, f32) {
        let v =
            if self.side() < 0. { self.pad } else { 16. } + self.thick / 2. + offset * self.side();
        if self.vertical {
            (v, 16. + u)
        } else {
            (16. + u, v)
        }
    }
    pub fn rect(&self, u: f32, width: f32) -> [f32; 4] {
        let (x, y) = self.xy(u, 0.);
        let d = self.thick;
        if self.vertical {
            [x - d / 2., y, d, width]
        } else {
            [x, y - d / 2., width, d]
        }
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let (u, b) = if self.vertical { (y, x) } else { (x, y) };
        let center = if self.vertical {
            self.xy(0., 0.).0
        } else {
            self.xy(0., 0.).1
        };
        if (b / self.scale - center).abs() > self.thick / 2. + 8. {
            return None;
        }
        let along = u / self.scale - 16.;
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, s)| (s.mid - along).abs() <= s.span / 2. + 12.)
            .min_by(|(_, a), (_, b)| (a.mid - along).abs().total_cmp(&(b.mid - along).abs()))
            .map(|x| x.0)
    }
    pub fn position(&self, area: [i32; 4], v: &Values, dpi: f32) -> (i32, i32) {
        let [l, t, r, b] = area;
        let margin = if filled(v) {
            0
        } else {
            (number(v, "margin") as f32 * dpi) as i32
        };
        let edge = margin - (16. * self.scale).round() as i32;
        let align = |space: i32| match number(v, "align") {
            1 => edge.min(space / 2),
            2 => space - edge.min(space / 2),
            _ => space / 2,
        };
        let dx = r - l - self.w as i32;
        let dy = b - t - self.h as i32;
        match self.edge {
            1 => (l + align(dx), t + edge),
            2 => (l + edge, t + align(dy)),
            3 => (l + dx - edge, t + align(dy)),
            _ => (l + align(dx), t + dy - edge),
        }
    }
}

fn rgba(c: u32, a: u8) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, a)
}
fn rounded([x, y, w, h]: [f32; 4], r: f32) -> Path {
    let r = r.min(w / 2.).min(h / 2.);
    let d = r * 0.448;
    let (u, v) = (x + w, y + h);
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(u - r, y);
    b.cubic_to(u - d, y, u, y + d, u, y + r);
    b.line_to(u, v - r);
    b.cubic_to(u, v - d, u - d, v, u - r, v);
    b.line_to(x + r, v);
    b.cubic_to(x + d, v, x, v - d, x, v - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + d, x + d, y, x + r, y);
    b.close();
    b.finish().unwrap()
}
struct Canvas<'a> {
    p: &'a mut Pixmap,
    t: Transform,
}
impl Canvas<'_> {
    fn boxy(&mut self, r: [f32; 4], radius: f32, c: u32, a: u8) {
        if r[2] <= 0. || r[3] <= 0. || a == 0 {
            return;
        }
        let mut q = Paint::default();
        q.set_color(rgba(c, a));
        self.p
            .fill_path(&rounded(r, radius), &q, FillRule::Winding, self.t, None);
    }
    fn gradient(&mut self, r: [f32; 4], radius: f32, c: u32, d: u32, a: u8) {
        let [x, y, w, h] = r;
        let mut q = Paint::default();
        q.shader = LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x + w, y + h),
            vec![
                GradientStop::new(0., rgba(c, a)),
                GradientStop::new(1., rgba(d, a)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        self.p
            .fill_path(&rounded(r, radius), &q, FillRule::Winding, self.t, None);
    }
    fn line(&mut self, pts: &[(f32, f32)], width: f32, c: u32, a: u8) {
        let mut q = Paint::default();
        q.set_color(rgba(c, a));
        let mut b = PathBuilder::new();
        b.move_to(pts[0].0, pts[0].1);
        for &(x, y) in &pts[1..] {
            b.line_to(x, y)
        }
        self.p.stroke_path(
            &b.finish().unwrap(),
            &q,
            &Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            },
            self.t,
            None,
        );
    }
    fn ring(&mut self, x: f32, y: f32, r: f32, l: f32, c: u32) {
        let mut q = Paint::default();
        q.set_color(rgba(c, 255));
        self.p.stroke_path(
            &PathBuilder::from_circle(x, y, r).unwrap(),
            &q,
            &Stroke {
                width: l,
                ..Default::default()
            },
            self.t,
            None,
        );
    }
    fn glyph(&mut self, icon: &Icon, x: f32, y: f32, s: f32, c: u32, cache: &Cache) {
        let prev = self.t;
        self.t = prev
            .pre_translate(x - s / 2., y - s / 2.)
            .pre_scale(s / 40., s / 40.);
        let white = 0xffffff;
        match icon {
            Icon::Start => {
                for i in [4., 21.5] {
                    for j in [4., 21.5] {
                        self.gradient([i, j, 14.5, 14.5], 2., 0x6adeff, 0x128aff, 255);
                    }
                }
            }
            Icon::Search => {
                self.ring(17., 17., 11., 3.2, c);
                self.line(&[(25., 25.), (34., 34.)], 3.5, c, 255);
            }
            Icon::System => {
                for k in [10., 20., 30.] {
                    let x = if k == 20. { 24. } else { 15. };
                    self.line(&[(6., k), (34., k)], 2.5, c, 220);
                    self.boxy([x - 2., k - 4., 4., 8.], 2., c, 255);
                }
            }
            Icon::Tray => {
                self.line(&[(7., 25.), (20., 12.), (33., 25.)], 4., c, 255);
            }
            Icon::Volume => {
                self.line(
                    &[
                        (6., 16.),
                        (11., 16.),
                        (19., 9.),
                        (19., 31.),
                        (11., 24.),
                        (6., 24.),
                        (6., 16.),
                    ],
                    3.,
                    c,
                    255,
                );
                self.line(&[(25., 15.), (27., 20.), (25., 25.)], 2.7, c, 255);
                self.line(
                    &[(30., 10.), (33., 15.), (34., 20.), (33., 25.), (30., 30.)],
                    2.7,
                    c,
                    220,
                );
            }
            Icon::Clock(_) => {} // Drawn using the cached typeface in compose().
            Icon::Group(paths) => {
                self.boxy([1., 1., 38., 38.], 9., white, 56);
                for (i, path) in paths.iter().take(4).enumerate() {
                    self.glyph(
                        &Icon::File(path.clone()),
                        12. + 16. * (i % 2) as f32,
                        12. + 16. * (i / 2) as f32,
                        15.,
                        c,
                        cache,
                    )
                }
            }
            Icon::File(path) if path == "explorer.exe" => self.art(0),
            Icon::File(path) if path == "notepad.exe" => self.art(1),
            Icon::File(path) if path == "calc.exe" => {
                self.gradient([3., 1., 34., 38.], 8., 0x6e7093, 0x252945, 255);
                self.boxy([7., 5., 26., 9.], 3., 0xbeffef, 255);
                for i in 0..9 {
                    self.boxy(
                        [
                            7. + 9.5 * (i % 3) as f32,
                            17. + 6.5 * (i / 3) as f32,
                            7.,
                            5.,
                        ],
                        1.5,
                        if i % 3 == 2 { 0xffae45 } else { white },
                        230,
                    )
                }
            }
            Icon::File(path) => {
                if let Some(pic) = cache.get(path) {
                    let s = 40. / pic.width() as f32;
                    self.p.draw_pixmap(
                        0,
                        0,
                        pic.as_ref(),
                        &PixmapPaint {
                            quality: FilterQuality::Bilinear,
                            ..Default::default()
                        },
                        self.t.pre_scale(s, s),
                        None,
                    );
                } else {
                    self.art(1)
                }
            }
            Icon::Art(i) => self.art(*i),
        }
        self.t = prev;
    }
    fn art(&mut self, i: usize) {
        let w = 0xffffff;
        match i % 6 {
            0 => {
                self.boxy([1., 5., 19., 12.], 3., 0xfca33f, 255);
                self.gradient([1., 9., 38., 27.], 4., 0xffdf80, 0xffaa22, 255);
                self.boxy([7., 21., 26., 13.], 3., 0x358aff, 255);
                self.boxy([1., 14., 38., 12.], 2., 0xffdb61, 255);
            }
            1 => {
                self.gradient([5., 1., 30., 38.], 5., 0xffffff, 0xaeccff, 255);
                self.boxy([5., 1., 30., 9.], 4., 0x40c8ff, 255);
                for y in [16., 22., 28.] {
                    self.line(&[(11., y), (28., y)], 1.9, 0x4172c6, 255)
                }
            }
            2 => {
                self.gradient([1., 1., 38., 38.], 19., 0x6ff1de, 0x0872f4, 255);
                self.ring(20., 20., 13., 1.3, w);
                self.line(&[(13., 27.), (21., 20.), (27., 12.)], 4., w, 255);
                self.line(&[(20., 20.), (27., 12.)], 4., 0xff644e, 255);
            }
            3 => {
                self.gradient([1., 1., 38., 38.], 10., 0xff895e, 0xdd2166, 255);
                self.line(
                    &[(14., 28.), (14., 13.), (29., 10.), (29., 25.)],
                    3.,
                    w,
                    255,
                );
                for (x, y) in [(10., 29.), (25., 26.)] {
                    self.boxy([x - 4., y - 4., 9., 7.], 4., w, 255)
                }
            }
            4 => {
                self.gradient([1., 1., 38., 38.], 10., 0x344867, 0x15142b, 255);
                self.line(&[(8., 12.), (16., 20.), (8., 28.)], 3., 0x8affde, 255);
                self.line(&[(20., 28.), (30., 28.)], 3., w, 255);
            }
            _ => {
                self.gradient([1., 1., 38., 38.], 12., 0xb96dff, 0x583cff, 255);
                self.ring(20., 20., 10., 5., w);
                self.boxy([25., 5., 9., 9.], 5., 0xffba42, 255);
            }
        }
    }
}
#[derive(Default, Clone, Copy)]
pub struct Fx {
    pub hover: f32,
    pub lift: f32,
    pub shift: f32,
    pub active: f32,
    pub scale: f32,
}
pub fn ink(v: &Values) -> u32 {
    let b = color(v, "bg");
    if ((b >> 16) * 3 + ((b >> 8) & 255) * 6 + (b & 255)) > 1650 {
        0x202337
    } else {
        0xffffff
    }
}
pub fn background(v: &Values, l: &Layout) -> Pixmap {
    let mut pix = Pixmap::new(l.w, l.h).unwrap();
    let mut a = Canvas {
        p: &mut pix,
        t: Transform::from_scale(l.scale, l.scale),
    };
    let n = |k| number(v, k) as f32;
    let r = n("radius");
    let style = number(v, "layout");
    let bg = color(v, "bg");
    let fg = ink(v);
    let accent = color(v, "accent");
    let edge = color(v, "border");
    for &(u, len) in &l.panels {
        let mut rect = l.rect(u, len);
        if filled(v) {
            let axis = if l.vertical { 0 } else { 1 };
            if matches!(l.edge, 1 | 2) {
                rect[axis] -= 4.;
            }
            rect[axis + 2] += 4.;
            a.gradient(
                rect,
                0.,
                bg,
                if v["gradient"] == true {
                    color(v, "end")
                } else {
                    bg
                },
                (2.55 * n("opacity")).round() as u8,
            );
            if n("stroke") > 0. {
                a.line(
                    &[l.xy(u, l.thick / 2.), l.xy(u + len, l.thick / 2.)],
                    n("stroke"),
                    edge,
                    98,
                );
            }
            continue;
        }
        let [x, y, w, h] = rect;
        if n("shadow") > 0. {
            for i in (1..=10).rev() {
                let d = i as f32;
                a.boxy(
                    [x - d, y + 3. - d, w + 2. * d, h + 2. * d],
                    r + d,
                    0x090921,
                    (n("shadow") * (12. - d) * 0.019) as u8,
                )
            }
        }
        a.gradient(
            rect,
            r,
            bg,
            if v["gradient"] == true {
                color(v, "end")
            } else {
                bg
            },
            (2.55 * n("opacity")).round() as u8,
        );
        if v["glass"] == true {
            a.gradient(
                [x + 2., y + 2., w - 4., h * 0.47],
                r.min(h * 0.24),
                0xf5faff,
                0x98beff,
                27,
            );
        }
        let sw = n("stroke");
        if sw > 0. {
            let mut q = Paint::default();
            q.set_color(rgba(edge, if style == 5 { 255 } else { 135 }));
            a.p.stroke_path(
                &rounded(rect, r),
                &q,
                &Stroke {
                    width: sw,
                    ..Default::default()
                },
                a.t,
                None,
            );
        }
        if style == 5 {
            a.line(&[(x, y + h), (x + w, y + h), (x + w, y)], 2., 0x67636a, 255);
        }
        if style == 2 {
            a.line(
                &[
                    l.xy(u + 25., -l.thick / 2. + 1.),
                    l.xy(u + len - 25., -l.thick / 2. + 1.),
                ],
                1.75,
                accent,
                155,
            );
        }
        if style == 6 {
            for j in 0..9 {
                let (px, py) = l.xy(u + len * (j as f32 + 0.5) / 9., l.thick * 0.36);
                let d = 2. + (j % 3) as f32;
                a.boxy([px - d, py - d, d * 2., d * 2.], d, 0xffdfce, 88);
            }
        }
    }
    for &u in &l.breaks {
        let d = n("divide");
        let size = l.thick * 0.23;
        if v["separator"] == 1 {
            a.line(&[l.xy(u, -size), l.xy(u, size)], d, fg, 90);
        }
        if v["separator"] == 2 {
            for j in [-1., 0., 1.] {
                let (x, y) = l.xy(u, j * (4. + d));
                a.boxy([x - d / 2., y - d / 2., d, d], d, fg, 160)
            }
        }
    }
    pix
}
pub fn compose(
    v: &Values,
    l: &Layout,
    tiles: &[Tile],
    fx: &[Fx],
    cache: &Cache,
    mut pix: Pixmap,
) -> Pixmap {
    let mut a = Canvas {
        p: &mut pix,
        t: Transform::from_scale(l.scale, l.scale),
    };
    let n = |k| number(v, k) as f32;
    let r = n("radius");
    let style = number(v, "layout");
    let bg = color(v, "bg");
    let fg = ink(v);
    let accent = color(v, "accent");
    let mut order: Vec<_> = (0..tiles.len()).collect();
    order.sort_by_key(|&i| (fx[i].hover * 100.) as i32);
    for i in order {
        let t = &tiles[i];
        let f = fx[i];
        let s = &l.slots[i];
        let u = s.mid + f.shift;
        let lift = f.lift
            + (if style == 6 {
                (i as f32 * 1.6).sin() * 4.
            } else {
                0.
            });
        let (x, y) = l.xy(u, lift);
        let sz = s.size * (1. + f.scale).max(0.1);
        let d = sz + (n("gap") - 1.).clamp(3., 11.);
        let strength = (f.active * 0.8 + f.hover * 0.65).min(1.);
        if style == 5 && t.block != 3 {
            a.boxy([x - d / 2., y - d / 2., d, d], 1., 0x575757, 170);
            a.boxy(
                [x - d / 2. + 1., y - d / 2. + 1., d - 2., d - 2.],
                1.,
                bg,
                255,
            );
        }
        if style == 6 {
            a.boxy(
                [x - d / 2., y - d / 2., d, d],
                d * 0.35,
                if i % 2 == 0 { 0xffffff } else { 0x312959 },
                44,
            );
        }
        if strength > 0.01 {
            if style == 2 {
                for i in 0..4 {
                    let e = d + 4. * i as f32;
                    a.boxy(
                        [x - e / 2., y - e / 2., e, e],
                        e,
                        accent,
                        (strength * 13.) as u8,
                    );
                }
            }
            match number(v, "shape") {
                0 | 1 => a.boxy(
                    [x - d / 2., y - d / 2., d, d],
                    if v["shape"] == 1 { d } else { r.min(d * 0.27) },
                    accent,
                    (strength * 82.) as u8,
                ),
                2 => a.line(
                    &[
                        l.xy(u - d * 0.3, l.thick * 0.45),
                        l.xy(u + d * 0.3, l.thick * 0.45),
                    ],
                    2.,
                    accent,
                    (strength * 255.) as u8,
                ),
                _ => (),
            }
        }
        let size = if matches!(t.icon, Icon::Clock(_)) {
            if l.vertical {
                (l.thick - 8.).min(sz * 1.45)
            } else {
                s.span
            }
        } else {
            sz
        };
        if let Icon::Clock(text) = &t.icon {
            if let Some(pic) = cache.get(text) {
                let width = if l.vertical { l.thick - 6. } else { s.span };
                let height = pic.height() as f32 * width / pic.width() as f32;
                let factor = width / pic.width() as f32;
                a.p.draw_pixmap(
                    0,
                    0,
                    pic.as_ref(),
                    &PixmapPaint {
                        quality: FilterQuality::Bilinear,
                        ..Default::default()
                    },
                    a.t.pre_translate(x - width / 2., y - height / 2.)
                        .pre_scale(factor, factor),
                    None,
                );
            }
        } else if let Icon::Group(paths) = &t.icon {
            if v["groupstyle"] == 0 && !paths.is_empty() {
                a.boxy(
                    [x - sz * 0.44, y - sz * 0.55, sz * 0.94, sz * 0.91],
                    8.,
                    fg,
                    70,
                );
                a.boxy(
                    [x - sz * 0.52, y - sz * 0.43, sz * 0.94, sz * 0.91],
                    8.,
                    fg,
                    96,
                );
                a.glyph(&Icon::File(paths[0].clone()), x, y, sz * 0.78, fg, cache);
            } else {
                a.glyph(&t.icon, x, y, size, fg, cache)
            }
        } else {
            a.glyph(&t.icon, x, y, size, fg, cache)
        }
        if t.count > 0 {
            let count = t.count.min(3);
            let width = if v["indicator"] == 1 {
                6. + 6. * f.active
            } else {
                3.5 + f.active
            };
            for j in 0..count {
                let m = u + (j as f32 - (count - 1) as f32 / 2.) * (width + 2.);
                let (x, y) = l.xy(m, 4. - l.thick / 2.);
                let c = if t.active { accent } else { fg };
                match number(v, "indicator") {
                    1 => a.line(
                        &[
                            l.xy(m - width / 2., 4. - l.thick / 2.),
                            l.xy(m + width / 2., 4. - l.thick / 2.),
                        ],
                        2.6,
                        c,
                        235,
                    ),
                    2 => a.line(
                        &[
                            (x - 2., y),
                            (x, y - 2.),
                            (x + 2., y),
                            (x, y + 2.),
                            (x - 2., y),
                        ],
                        1.7,
                        c,
                        255,
                    ),
                    3 => a.ring(x, y, 2., 1.5, c),
                    _ => a.boxy(
                        [x - width / 2., y - width / 2., width, width],
                        width,
                        c,
                        230,
                    ),
                }
            }
        }
    }
    pix
}
pub fn sample(v: &Values, scale: f32, hover: Option<usize>) -> Pixmap {
    let mut tiles = vec![];
    if v["start"] == true {
        tiles.push(Tile::new(Icon::Start, 0))
    }
    if v["search"] == true {
        tiles.push(Tile::new(Icon::Search, 0))
    }
    for i in 0..6 {
        tiles.push(Tile {
            icon: Icon::Art(i),
            block: if i < 4 { 1 } else { 2 },
            count: [1, 0, 2, 1, 0, 1][i],
            active: i == 2,
        })
    }
    for (k, icon) in [
        ("tray", Icon::Tray),
        ("volume", Icon::Volume),
        ("clock", Icon::Clock(crate::runtime::clock_sample(v))),
        ("system", Icon::System),
    ] {
        if v[k] == true {
            tiles.push(Tile::new(icon, 3))
        }
    }
    let l = Layout::new(v, &tiles, scale, scale * 820.);
    let fx = tiles
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let h = hover.map_or(0., |j| match i.abs_diff(j) {
                0 => 1.,
                1 => 0.35,
                _ => 0.,
            });
            Fx {
                hover: h,
                active: t.active as u8 as f32,
                lift: h * 11.,
                scale: h * (number(v, "zoom") as f32 / 100. - 1.),
                ..Default::default()
            }
        })
        .collect::<Vec<_>>();
    let mut cache = Cache::new();
    let label = crate::runtime::clock_sample(v);
    crate::runtime::cache_clock(&mut cache, v, &label);
    compose(v, &l, &tiles, &fx, &cache, background(v, &l))
}
// Original layered landscape, sized in normalized coordinates so cards can be recropped.
pub fn landscape(p: &mut Pixmap, r: [f32; 4], scale: f32, index: usize) {
    let [x, y, w, h] = r;
    let mut a = Canvas {
        p,
        t: Transform::from_scale(scale, scale)
            .pre_translate(x, y)
            .pre_scale(w / 500., h / 200.),
    };
    let (sky, glow, far, mid, near) = [
        (0x4356a6, 0xffb9a7, 0x886f9f, 0x4b4981, 0x253460),
        (0x9bcad4, 0xffeed5, 0x94b4bb, 0x647d8b, 0x30475a),
        (0x141236, 0x95249c, 0x442d80, 0x242568, 0x121738),
        (0x558bd5, 0xffd9bf, 0xa481aa, 0x636bb0, 0x334482),
        (0x6157a2, 0xffbc77, 0xb7688a, 0x764470, 0x402a54),
        (0x4b98c1, 0xbaedf3, 0x88bb8f, 0x408881, 0x226465),
        (0x6333ae, 0xff9361, 0xcc5981, 0x8b407c, 0x482866),
    ][index % 7];
    a.gradient([0., 0., 500., 200.], 0., sky, glow, 255);
    let old = a.t;
    a.t = Transform::from_scale(scale, scale).pre_translate(x + w * 0.72, y + h * 0.28);
    for i in 0..5 {
        let rad = h.min(w * 0.45) * (0.127 + i as f32 * 0.032);
        a.boxy(
            [-rad, -rad, rad * 2., rad * 2.],
            rad,
            0xffefc2,
            if i == 0 { 238 } else { 14 },
        )
    }
    a.t = old;
    for j in 0..3 {
        let y = 100. + j as f32 * 27.;
        let mut b = PathBuilder::new();
        b.move_to(0., 200.);
        b.line_to(0., y - 40.);
        b.cubic_to(75., y + 10., 96., y - 75. + j as f32 * 26., 175., y - 23.);
        b.cubic_to(320., y + 60., 350., y - 10., 500., y - 51. + j as f32 * 13.);
        b.line_to(500., 200.);
        b.close();
        let mut q = Paint::default();
        q.set_color(rgba([far, mid, near][j], 255));
        a.p.fill_path(&b.finish().unwrap(), &q, FillRule::Winding, a.t, None);
    }
}
