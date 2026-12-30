use crate::vector::*;
use tiny_skia::*;
pub const ROLES: [&str; 11] = [
    "arrow",
    "hand",
    "text",
    "wait",
    "horizontal",
    "vertical",
    "diagonal1",
    "diagonal2",
    "move",
    "no",
    "busy",
];
pub fn cursor(set: usize, role: usize) -> (Pixmap, u16, u16) {
    let mut a = Art::new(64, 64);
    let (fill, ink, mark) = [
        (0x161622, 0xffffff, 0xffffff),
        (0xffeb82, 0x3b2141, 0xff6845),
        (0x152249, 0x50ffed, 0xff50fc),
        (0xb184ff, 0x31185b, 0xf7e3ff),
        (0xffbad6, 0x633a56, 0xffffff),
    ][set];
    let edge = if set == 0 { 0x11111a } else { 0xffffff };
    let icon = |a: &mut Art, s: &str| {
        a.shape(s, fill, edge, 6.);
        a.shape(s, fill, ink, 3.);
    };
    let mut hot = (32, 32);
    match role{
 0|10=>{
 hot=(7,6);
 icon(&mut a,[
 "M 6 5 L 49 35 L 30 36 L 42 54 L 32 60 L 21 40 L 7 54 Z",
 "M 6 5 L 13 5 L 13 11 L 20 11 L 20 17 L 27 17 L 27 23 L 34 23 L 34 29 L 41 29 L 41 36 L 27 36 L 27 43 L 34 43 L 34 56 L 22 56 L 22 43 L 16 43 L 16 49 L 6 49 Z",
 "M 6 5 L 54 34 L 32 37 L 27 58 Z",
 "M 6 5 L 49 30 L 36 39 L 27 59 L 14 40 Z",
 "M 6 5 Q 13 3 47 32 Q 56 40 32 39 Q 47 58 35 58 Q 31 58 22 42 Q 8 59 8 48 Z"
 ][set]);
 if set==3{a.shape("M 7 6 L 36 39 L 14 40 L 29 31 L 49 30 M 26 52 L 20 40 L 34 39 Z",mark,0,0.);}
 if set==4{a.shape("M 22 26 C 11 14 8 31 22 35 C 38 29 28 20 22 26",mark,0,0.);}
 if set==2{a.shape("M 16 17 L 40 31 L 29 32 L 26 42 Z",mark,0,0.);}
 if set==1{a.rect(12.,23.,6.,13.,0.,mark);}
 if role==10{a.e(48.,14.,10.,10.,mark,ink,4.);a.dot(48.,14.,5.,fill);}
 },
 1=>{hot=(24,6);icon(&mut a,"M 19 33 L 19 10 Q 24 0 29 10 L 29 24 Q 35 18 39 26 Q 46 21 49 30 Q 58 27 56 39 L 51 57 L 22 57 L 7 34 Q 7 24 19 33 Z");a.line(29.,28.,29.,35.,mark,3.);a.line(39.,29.,39.,36.,mark,3.);},
 2=>icon(&mut a,"M 17 6 L 32 10 L 47 6 L 47 13 L 36 16 L 36 48 L 47 51 L 47 58 L 32 54 L 17 58 L 17 51 L 28 48 L 28 16 L 17 13 Z"),
 3=>{for i in 0..8{a.t=Transform::from_rotate_at(i as f32*45.,32.,32.);a.e(32.,11.,3.+i as f32*0.65,6.,if i%3==2{mark}else{fill},edge,5.);a.e(32.,11.,3.+i as f32*0.65,6.,if i%3==2{mark}else{fill},ink,2.);}},
 4..=7=>{a.t=Transform::from_rotate_at([0.,90.,45.,-45.][role-4],32.,32.);icon(&mut a,"M 4 32 L 20 17 L 20 27 L 44 27 L 44 17 L 60 32 L 44 47 L 44 37 L 20 37 L 20 47 Z");a.dot(32.,32.,3.,mark);},
 8=>icon(&mut a,"M 32 4 L 44 18 L 37 18 L 37 27 L 46 27 L 46 20 L 60 32 L 46 44 L 46 37 L 37 37 L 37 46 L 44 46 L 32 60 L 20 46 L 27 46 L 27 37 L 18 37 L 18 44 L 4 32 L 18 20 L 18 27 L 27 27 L 27 18 L 20 18 Z"),
 _=>{for (l,w) in [(edge,16.),(ink,12.),(fill,7.)]{a.e(32.,32.,22.,22.,0,l,w);a.line(17.,17.,47.,47.,l,w);}}
 }
    (a.p, hot.0, hot.1)
}
pub fn cur(p: &Pixmap, x: u16, y: u16) -> Vec<u8> {
    let mut data = vec![0, 0, 2, 0, 1, 0, 64, 64, 0, 0];
    data.extend(x.to_le_bytes());
    data.extend(y.to_le_bytes());
    for n in [
        40u32 + 64 * 64 * 4 + 8 * 64,
        22,
        40,
        64,
        128,
        0x200001,
        0,
        16384,
        0,
        0,
        0,
        0,
    ] {
        data.extend(n.to_le_bytes());
    }
    for row in p.pixels().chunks(64).rev() {
        for c in row {
            let c = c.demultiply();
            data.extend([c.blue(), c.green(), c.red(), c.alpha()]);
        }
    }
    for row in p.pixels().chunks(64).rev() {
        for g in row.chunks(8) {
            data.push(
                g.iter()
                    .fold(0, |mask, c| mask << 1 | (c.alpha() == 0) as u8),
            );
        }
    }
    data
}
