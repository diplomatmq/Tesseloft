use tiny_skia::*;
pub struct Art {
    pub p: Pixmap,
    pub t: Transform,
}
pub fn color(c: u32) -> Color {
    Color::from_rgba8(
        (c >> 16) as u8,
        (c >> 8) as u8,
        c as u8,
        if c >> 24 == 0 { 255 } else { (c >> 24) as u8 },
    )
}
pub fn path(s: &str) -> Path {
    let mut b = PathBuilder::new();
    let mut it = s.split_whitespace();
    while let Some(op) = it.next() {
        let mut n = || it.next().unwrap().parse::<f32>().unwrap();
        match op {
            "M" => b.move_to(n(), n()),
            "L" => b.line_to(n(), n()),
            "C" => b.cubic_to(n(), n(), n(), n(), n(), n()),
            "Q" => b.quad_to(n(), n(), n(), n()),
            "Z" => b.close(),
            _ => panic!("bad path {op}"),
        }
    }
    b.finish().unwrap()
}
impl Art {
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            p: Pixmap::new(w, h).unwrap(),
            t: Transform::identity(),
        }
    }
    pub fn draw(&mut self, p: &Path, c: u32, l: u32, w: f32) {
        let mut paint = Paint::default();
        if c != 0 {
            paint.set_color(color(c));
            self.p.fill_path(p, &paint, FillRule::Winding, self.t, None);
        }
        if w > 0.0 {
            paint.set_color(color(l));
            self.p.stroke_path(
                p,
                &paint,
                &Stroke {
                    width: w,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                },
                self.t,
                None,
            );
        }
    }
    pub fn shape(&mut self, s: &str, c: u32, l: u32, w: f32) {
        self.draw(&path(s), c, l, w)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn e(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: u32, l: u32, w: f32) {
        self.draw(
            &PathBuilder::from_oval(Rect::from_xywh(x - rx, y - ry, 2. * rx, 2. * ry).unwrap())
                .unwrap(),
            c,
            l,
            w,
        )
    }
    pub fn dot(&mut self, x: f32, y: f32, r: f32, c: u32) {
        self.e(x, y, r, r, c, 0, 0.)
    }
    pub fn line(&mut self, x: f32, y: f32, x2: f32, y2: f32, l: u32, w: f32) {
        let mut b = PathBuilder::new();
        b.move_to(x, y);
        b.line_to(x2, y2);
        self.draw(&b.finish().unwrap(), 0, l, w)
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        let r = r.min(w / 2.).min(h / 2.);
        let mut b = PathBuilder::new();
        let (u, v) = (x + w, y + h);
        let d = r * 0.45;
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
        self.draw(&b.finish().unwrap(), c, 0, 0.)
    }
    pub fn blit(&mut self, src: &Pixmap, x: f32, y: f32, size: f32) {
        let f = size / src.width() as f32;
        self.p.draw_pixmap(
            0,
            0,
            src.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            },
            self.t.pre_concat(Transform::from_row(f, 0., 0., f, x, y)),
            None,
        );
    }
}
pub fn brand(a: &mut Art) {
    // Folded T. The gaps stay open down to the 16 px notification icon.
    a.rect(0., 0., 64., 64., 16., 0x1c1b23);
    a.rect(1.4, 1.4, 61.2, 61.2, 15., 0x292732);
    a.shape(
        "M 8 26 L 15 14 Q 16 12 19 12 L 56 12 L 49 24 Q 48 26 45 26 Z",
        0xffba52,
        0,
        0.,
    );
    a.shape(
        "M 8 26 L 15 14 Q 16 12 19 12 L 32 12 L 24 26 Z",
        0xffe6a1,
        0,
        0.,
    );
    a.shape("M 32 12 L 56 12 L 40 26 L 24 26 Z", 0xffcc69, 0, 0.);
    a.shape(
        "M 25 30 L 40 30 L 40 44 L 28 53 Q 25 55 25 52 Z",
        0xffb13c,
        0,
        0.,
    );
    a.shape("M 25 30 L 40 30 L 25 43 Z", 0xffde88, 0, 0.);
    a.shape("M 25 43 L 40 30 L 40 44 Z", 0xff9042, 0, 0.);
}
