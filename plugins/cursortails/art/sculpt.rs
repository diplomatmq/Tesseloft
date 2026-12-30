//! Offline sculpt and retopology. Only the welded surface, bind weights and paint ship.
use std::collections::HashMap;
use veyra_scene::*;

#[derive(Clone, Copy)]
struct Field {
    d: f32,
    skin: [f32; BONES],
}
impl Field {
    fn new(d: f32, j: usize) -> Self {
        let mut skin = [0.; BONES];
        skin[j] = 1.;
        Self { d, skin }
    }
    fn join(self, b: Self, r: f32) -> Self {
        let h = (0.5 + 0.5 * (b.d - self.d) / r).clamp(0., 1.);
        if h == 0. {
            return b;
        }
        if h == 1. {
            return self;
        }
        let mut skin = b.skin;
        for (v, a) in skin.iter_mut().zip(self.skin) {
            *v += (a - *v) * h;
        }
        Self {
            d: b.d + (self.d - b.d) * h - r * h * (1. - h),
            skin,
        }
    }
}
fn oval(q: Vec3, s: Vec3) -> f32 {
    let t = q / s;
    let l = t.length();
    l * (l - 1.) / (t / s).length().max(0.0001)
}
fn sweep(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> (f32, f32) {
    let v = b - a;
    let t = ((p - a).dot(v) / v.length_squared()).clamp(0., 1.);
    ((p - a - t * v).length() - ra - (rb - ra) * t, t)
}
#[path = "ksavi.rs"]
mod sphynx;
fn sculpt(p: Vec3, pet: usize) -> Field {
    if pet == KSAVI {
        return sphynx::shape(p);
    }
    let cat = matches!(pet, 0 | CHIPSIK | SEMYON);
    let bird = pet == 2;
    let side = (p.x > 0.) as usize;
    let q = vec3(p.x.abs(), p.y, p.z);
    let u = face_local(pet, q);
    // Rounded pelvis and chest joined along the spine.
    let mut body = if bird {
        Field::new(oval(p - vec3(0., 0.708, -0.08), vec3(0.48, 0.48, 0.75)), 0)
    } else {
        let rear = Field::new(
            oval(p - vec3(0., 0.652, -0.406), vec3(0.455, 0.40, 0.568)),
            0,
        );
        let chest = Field::new(
            oval(p - vec3(0., 0.708, 0.275), vec3(0.455, 0.47, 0.545)),
            1,
        );
        rear.join(chest, 0.24)
    };
    let mut skull = Field::new(
        oval(
            u,
            if bird {
                vec3(0.524, 0.498, 0.517)
            } else if pet == SEMYON {
                vec3(0.582, 0.601, 0.558)
            } else if pet == CHIPSIK {
                vec3(0.683, 0.618, 0.563)
            } else if cat {
                vec3(0.665, 0.588, 0.553)
            } else {
                vec3(0.645, 0.605, 0.554)
            },
        ),
        2,
    );
    if bird {
        let v = u - vec3(0., -0.068, 0.587);
        skull = skull.join(
            Field::new(
                oval(v, vec3((0.165 - v.z * 0.31).max(0.04), 0.124, 0.32)),
                2,
            ),
            0.045,
        );
        let w = q - vec3(0.4, 0.72, -0.173);
        body = body.join(
            Field::new(
                oval(vec3(w.x, w.y - 0.21 * w.z, w.z), vec3(0.204, 0.278, 0.628)),
                3 + side,
            ),
            0.06,
        );
    } else {
        let tux = pet == SEMYON;
        let cheek = if tux {
            // Taper the jaw underneath the zygomatic arch.
            let w = u - vec3(0.231, -0.123, 0.22);
            oval(vec3(w.x - 0.18 * w.y, w.y, w.z), vec3(0.346, 0.343, 0.327))
        } else {
            oval(u - vec3(0.275, -0.143, 0.181), vec3(0.371, 0.298, 0.308))
        };
        let muzzle = if tux {
            let bridge = u - vec3(0., -0.054, 0.574);
            let bridge = oval(
                vec3(bridge.x, bridge.y, bridge.z + 0.60 * bridge.y),
                vec3(0.123, 0.196, 0.077),
            );
            let chin = oval(u - vec3(0., -0.337, 0.443), vec3(0.229, 0.164, 0.189));
            skull = skull
                .join(Field::new(bridge, 2), 0.071)
                .join(Field::new(chin, 2), 0.108);
            oval(u - vec3(0.104, -0.216, 0.568), vec3(0.184, 0.152, 0.169))
        } else {
            oval(
                u - vec3(if cat { 0.094 } else { 0.105 }, -0.141, 0.487),
                if cat {
                    vec3(0.159, 0.133, 0.139)
                } else {
                    vec3(0.195, 0.16, 0.188)
                },
            )
        };
        skull = skull
            .join(Field::new(cheek, 2), 0.115)
            .join(Field::new(muzzle, 2), 0.077);
        let eye = if tux {
            oval(u - vec3(0.25, 0.053, 0.503), vec3(0.142, 0.116, 0.053))
        } else {
            oval(u - vec3(0.263, 0.035, 0.49), vec3(0.131, 0.151, 0.066))
        };
        skull = skull.join(Field::new(eye, 2), 0.035);
        let nose = if tux {
            oval(u - vec3(0., -0.145, 0.714), vec3(0.099, 0.063, 0.052))
        } else {
            oval(
                u - vec3(0., -0.075, if cat { 0.605 } else { 0.649 }),
                if cat {
                    vec3(0.081, 0.049, 0.042)
                } else {
                    vec3(0.118, 0.078, 0.073)
                },
            )
        };
        skull = skull.join(Field::new(nose, 2), 0.024);
        let ear = if cat {
            // broad, cupped triangular ears with softly rounded tips
            let h = (u.y - 0.29).clamp(0., 0.503);
            let slope = match pet {
                SEMYON => 0.425,
                CHIPSIK => 0.365,
                _ => 0.31,
            };
            let dx = u.x - 0.399 - slope * h;
            let z = u.z + 0.094 + 0.04 * h;
            let rx = 0.244 - 0.389 * h;
            let rz = 0.151 - 0.188 * h;
            let end = (u.y - 0.29 - h) / 0.067;
            ((dx / rx).powi(2) + (z / rz).powi(2) + end * end)
                .sqrt()
                .mul_add(rz, -rz)
                + 0.038
                    * smooth(0.115, 0.02, dx.abs())
                    * smooth(0.345, 0.6, u.y)
                    * smooth(-0.075, 0.04, z)
        } else {
            let e = u - vec3(0.606, 0.039, -0.06);
            oval(
                vec3(e.x + e.y * 0.205, e.y, e.z - e.y * 0.215),
                vec3(0.156 - 0.045 * e.y, 0.431, 0.236),
            )
        };
        skull = skull.join(Field::new(ear, 3 + side), if cat { 0.067 } else { 0.045 });
        if pet == SEMYON {
            // Weld the tongue into the lower lip. Fade its joint toward the root.
            let v = u - vec3(0., -0.378, 0.671);
            let mut tongue = Field::new(
                oval(vec3(v.x, v.y, v.z - v.y * 0.09), vec3(0.099, 0.113, 0.065)),
                TONGUE,
            );
            tongue.skin[TONGUE] = smooth(-0.26, -0.378, u.y);
            tongue.skin[2] = 1. - tongue.skin[TONGUE];
            skull = skull.join(tongue, 0.023);
        } else if !cat {
            skull = skull.join(
                Field::new(
                    oval(u - vec3(0., -0.287, 0.56), vec3(0.111, 0.129, 0.066)),
                    2,
                ),
                0.018,
            );
        }
    }
    body = body.join(skull, 0.147);
    for front in 0..if bird { 1 } else { 2 } {
        let x = if bird { 0.189 } else { 0.282 };
        let z = if bird {
            0.02
        } else if front == 0 {
            -0.481
        } else {
            0.374
        };
        let k = 5 + front * 4 + side * 2;
        let hip = vec3(x, 0.62, z);
        let elbow = vec3(x, 0.328, z + if front == 0 { 0.037 } else { -0.046 });
        let ankle = vec3(x, 0.124, z);
        let r = if bird {
            0.055
        } else if cat {
            0.14
        } else {
            0.157
        };
        let mut leg = Field::new(sweep(q, hip, elbow, r * 1.34, r).0, k).join(
            Field::new(sweep(q, elbow, ankle, r, r * 0.85).0, k + 1),
            0.068,
        );
        let foot = oval(
            q - vec3(x, 0.112, z + 0.062),
            if bird {
                vec3(0.091, 0.069, 0.18)
            } else {
                vec3(r * 1.15, 0.114, r * 1.4)
            },
        );
        leg = leg.join(Field::new(foot, k + 1), 0.051);
        body = body.join(leg, if bird { 0.04 } else { 0.14 });
    }
    if q.z < -0.36 {
        let t = tail(pet);
        let mut chain = Field::new(10., 13);
        for j in 0..5 {
            let scale = if bird {
                vec3(0.49, 1.92, 1.)
            } else {
                Vec3::ONE
            };
            let r = if bird {
                0.117
            } else if cat {
                if pet == CHIPSIK {
                    0.134 + j as f32 * 0.003
                } else {
                    0.108 + j as f32 * 0.004
                }
            } else {
                0.115
            };
            let (d, f) = sweep(scale * p, scale * t[j], scale * t[j + 1], r, r * 0.99);
            let mut part = Field::new(d, j + 13);
            if j < 4 && f > 0.4 {
                let w = (f - 0.4) * 0.86;
                part.skin[j + 13] = 1. - w;
                part.skin[j + 14] = w;
            }
            chain = chain.join(part, 0.021);
        }
        body = body.join(chain, 0.088);
    }
    body
}
#[allow(clippy::approx_constant)] // Measured lip boundary in model space
fn pigment(p: Vec3, s: Field, pet: usize) -> Vec3 {
    if pet == KSAVI {
        return sphynx::skin(p, s);
    }
    let u = face_local(pet, p);
    let x = u.x.abs();
    let y = u.y;
    let white = vec3(255., 243., 213.);
    let head = s.skin[2];
    let ear = s.skin[3] + s.skin[4];
    let tail = s.skin[13..TONGUE].iter().sum::<f32>();
    let cream = smooth(0.25, 0.177, p.y);
    if pet == 2 {
        let ink = vec3(39., 47., 78.);
        let mut col = ink.lerp(vec3(65., 86., 139.), smooth(0.21, 0.99, ear));
        if u.z > 0.48 && head > 0.65 {
            col = vec3(244., 162., 70.);
        }
        if p.y < 0.35 {
            col = vec3(37., 30., 56.);
        }
        return col;
    }
    if pet == 1 {
        let patch = smooth(0.35, 0.29, (p - vec3(-0.14, 1.025, -0.412)).length());
        let mut col = vec3(226., 146., 74.).lerp(vec3(151., 73., 44.), patch);
        let blaze = smooth(0.13, 0.044, x - 0.17 * (-y).max(0.)) * smooth(0.06, 0.28, u.z);
        let bib = smooth(0.35, 0.23, p.x.abs()) * smooth(0.68, 0.48, p.y) * smooth(0.32, 0.59, p.z);
        col = col.lerp(
            white,
            cream
                .max(bib)
                .max(blaze * head)
                .max(head * smooth(0.41, 0.55, u.z) * smooth(0.048, -0.12, y)),
        );
        col = col.lerp(vec3(118., 58., 39.), smooth(0.06, 0.55, ear));
        col = col.lerp(white, smooth(1.09, 1.19, p.y) * tail);
        if u.z > 0.49 && y < -0.232 {
            col = col.lerp(vec3(239., 103., 115.), smooth(-0.23, -0.318, y));
        }
        return col;
    }
    if pet == SEMYON {
        let charcoal = vec3(17., 18., 23.);
        let mut col = charcoal.lerp(
            vec3(41., 40., 45.),
            head * smooth(0.34, 0.64, u.z) * smooth(0.02, -0.15, y),
        );
        let ear_cup = smooth(
            0.148,
            0.045,
            (x - 0.399 - 0.425 * (y - 0.29)).abs() + 0.29 * (y - 0.43).max(0.),
        ) * smooth(0.41, 0.63, y)
            * smooth(-0.118, -0.04, u.z);
        col = col.lerp(vec3(91., 59., 64.), ear * ear_cup);
        // Narrow triangle of white fur on the breast, never on the chin.
        let chest = smooth(0.34, 0.54, p.z)
            * smooth(0.30, 0.429, p.y)
            * smooth(1.03, 0.88, p.y)
            * smooth(0.11, 0.035, x - 0.66 * (p.y - 0.32))
            * smooth(0.97, 0.53, head);
        let toes = smooth(0.212, 0.17, p.y);
        col = col.lerp(vec3(249., 245., 234.), chest.max(toes));
        let pink = vec3(238., 104., 127.).lerp(
            vec3(184., 49., 76.),
            smooth(0.012, 0.003, x) * smooth(-0.477, -0.385, y) * 0.72,
        );
        return col.lerp(pink, smooth(0.41, 0.86, s.skin[TONGUE]));
    }
    let base = vec3(250., 141., 50.);
    let copper = vec3(185., 73., 26.);
    let mut cat = base;
    let brow = smooth(0.14, 0.51, y)
        * smooth(
            0.112,
            0.045,
            ((x - 0.022 * y + 0.127).rem_euclid(0.258) - 0.129).abs() + 0.132 * (0.42 - y).max(0.),
        )
        * smooth(0.2, 0.32, u.z)
        * head;
    let back = smooth(
        0.101,
        0.039,
        ((p.z + 0.29 + p.x * p.x * 0.55).rem_euclid(0.31) - 0.155).abs() + 0.139 * x,
    ) * smooth(0.56, 0.964, p.y)
        * (1. - head - ear - tail).max(0.);
    let side = smooth(
        0.066,
        0.016,
        ((y + x * 0.11).rem_euclid(0.164) - 0.08).abs(),
    ) * smooth(0.454, 0.56, x)
        * smooth(0.17, 0.03, y)
        * smooth(-0.23, -0.13, y)
        * head;
    cat = cat.lerp(copper, brow.max(back).max(side));
    cat = cat.lerp(copper, tail * smooth(0.0, 0.39, (p.y * 19. + 0.6).sin()));
    cat = cat.lerp(
        white,
        cream
            .max(head * smooth(0.37, 0.53, u.z) * smooth(-0.022, -0.101, y))
            .max(smooth(1.48, 1.57, p.y) * tail),
    );
    let inside = smooth(
        0.032,
        -0.014,
        (x - 0.402 - (y - 0.29) * 0.31).abs() - (0.158 - 0.31 * (y - 0.33)),
    ) * smooth(0.402, 0.51, y)
        * smooth(0.795, 0.716, y)
        * smooth(-0.11, -0.015, u.z);
    if pet == CHIPSIK {
        let marmalade = vec3(226., 128., 51.);
        let rust = vec3(148., 63., 21.);
        let ginger = vec3(253., 193., 121.);
        let amber = vec3(245., 156., 64.);
        let cinnamon = vec3(189., 85., 28.);
        let legs = s.skin[5..13].iter().sum::<f32>();
        // Paint in bind space, so all rings follow the bent legs from every side.
        let h = p.y + 0.013 * (p.z * 14. + p.x * 7.).sin();
        let bands = [0.182, 0.308, 0.442]
            .into_iter()
            .map(|center| smooth(0.038, 0.014, (h - center).abs()))
            .fold(0f32, f32::max)
            * smooth(0.18, 0.62, legs);
        // Work in arc length around the spine: three uninterrupted dorsal
        // lines, with two staggered rows of small markings below each shoulder.
        let trunk = (1. - head - ear - tail - legs).clamp(0., 1.);
        let flank = x.atan2(p.y - 0.675) * 0.436;
        let rump = smooth(-0.94, -0.47, p.z);
        let stripe_center = 0.144 + 0.038 * rump + 0.008 * (10. * p.z).sin();
        let taper = smooth(-0.93, -0.66, p.z) * smooth(0.26, 0.025, p.z);
        let lines = (flank * 0.78).min((flank - stripe_center).abs());
        let stripes = smooth(0.046 + 0.018 * taper, 0.012 + 0.014 * taper, lines)
            * smooth(-0.949, -0.80, p.z)
            * smooth(0.28, 0.102, p.z)
            * trunk;
        let spots = [
            (0.391, -0.661, 0.077),
            (0.434, -0.423, 0.078),
            (0.386, -0.183, 0.081),
            (0.417, 0.050, 0.070),
            (0.612, -0.537, 0.063),
            (0.601, -0.279, 0.067),
            (0.636, -0.027, 0.067),
            (0.619, 0.198, 0.061),
        ]
        .into_iter()
        .map(|(d, z, r)| {
            let whorl = 0.012 * (p.x * 12. + p.z * 21.).sin();
            smooth(r + 0.019, r - 0.019, (flank - d).hypot(p.z - z + whorl))
        })
        .fold(0f32, f32::max)
            * trunk;
        let forehead = smooth(0.09, 0.3, y)
            * smooth(0.24, 0.39, u.z)
            * head
            * smooth(0.065, 0.023, (x - (0.018 + 0.41 * (y - 0.127))).abs());
        let sun = 0.46 + 0.24 * (p.z * 6.7 + p.x * 2.1).cos() + 0.14 * (p.y * 13. - p.z * 4.).sin();
        let mut coat = marmalade.lerp(amber, sun);
        let belly = smooth(0.9, 0.27, p.y) * (1. - tail) * (1. - legs * 0.45);
        let muzzle = head * smooth(0.17, 0.53, u.z) * smooth(0.043, -0.121, y);
        let cheeks = head * smooth(0.37, 0.6, x) * smooth(0.12, -0.25, y);
        let gold = 0.72 * trunk * smooth(0.015, 0.095, lines) * smooth(0.42, 0.21, flank);
        coat = coat.lerp(ginger, belly.max(muzzle).max(cheeks).max(gold));
        coat = coat.lerp(cinnamon, 0.5 * ear + 0.24 * tail);
        let markings = (brow * smooth(0.114, 0.199, x))
            .max(side)
            .max(forehead)
            .max(bands)
            .max(spots)
            .max(stripes)
            .max(tail * smooth(0.06, 0.52, (p.y * 21. + p.z * 4.8).sin()));
        coat = coat.lerp(rust.lerp(cinnamon, sun * 0.49), markings);
        let nap = ((p.z * 32. + p.x * 19. + (p.y * 27. - p.z * 5.).sin() * 2.3).sin()
            + (p.x * 52. + p.z * 17. + p.y * 26.).cos())
            * 0.5;
        coat += vec3(5., 6., 4.) * nap;
        return coat.lerp(vec3(231., 133., 103.), ear * inside);
    }
    cat.lerp(vec3(254., 143., 132.), ear * inside)
}
fn vertex(p: Vec3, pet: usize) -> Vertex {
    let s = sculpt(p, pet);
    let g = |v| sculpt(p + v, pet).d - sculpt(p - v, pet).d;
    let n = vec3(g(Vec3::X * 0.003), g(Vec3::Y * 0.003), g(Vec3::Z * 0.003)).normalize_or_zero();
    let mut ao = 0.;
    for (h, amount) in [(0.068, 0.155), (0.21, 0.175), (0.43, 0.10)] {
        ao += amount * (1. - sculpt(p + n * h, pet).d / h).clamp(0., 1.);
    }
    let coat = pigment(p, s, pet) * (1. - ao);
    let mut a = s.skin;
    let mut joints = [0u8; 3];
    let mut weights = [0.; 3];
    for k in 0..3 {
        let mut top = 0;
        for j in 1..BONES {
            if a[j] > a[top] {
                top = j;
            }
        }
        joints[k] = top as u8;
        weights[k] = a[top];
        a[top] = 0.;
    }
    // Low, overlapping tufts are part of the same welded mesh, including
    // the exported skin. Avoid the eyelids, paws and the inside of the ears.
    let pos = if pet == CHIPSIK {
        let u = face_local(pet, p);
        let cheek = smooth(0.39, 0.60, u.x.abs()) * smooth(0.15, -0.07, u.y) * s.skin[2];
        let length = smooth(0.17, 0.59, p.y)
            * smooth(0.43, 0.18, u.z)
            * (1. - 0.82 * (s.skin[3] + s.skin[4]));
        let clumps = ((p.y * 21. + p.x * 13.).sin() * (p.z * 28. - p.x * 12.).cos()
            + 0.58 * (p.y * 13. - p.z * 42. + p.x * 31.).sin())
            * 0.008;
        let tuft = (0.5 + 0.5 * (p.y * 39. + u.z * 8.).cos()).powi(2);
        p + n * (length * (0.024 + clumps) + cheek * (0.021 + 0.035 * tuft))
    } else {
        p
    };
    Vertex {
        pos,
        normal: n,
        coat,
        joints,
        weights,
    }
}
// Surface nets: every intersected cell contributes one shared vertex, then
// quads are stitched around sign-changing grid edges and triangulated.
pub fn build(pet: usize) -> Model {
    // Ambiguous checkerboard cells can yield a nonmanifold edge. Retry a subcell offset.
    let start = match pet {
        KSAVI => 5,
        SEMYON => 12,
        CHIPSIK => 5,
        _ => 0,
    };
    for i in (start..20).chain(0..start) {
        if let Some(m) = sample(pet, i) {
            println!("grid {i}");
            return m;
        }
    }
    panic!("no closed surface")
}
fn sample(pet: usize, i: usize) -> Option<Model> {
    let detailed = matches!(pet, SEMYON | CHIPSIK | KSAVI);
    let step = if pet == KSAVI {
        0.021
    } else if detailed {
        0.036
    } else {
        0.046
    };
    let origin = if pet == KSAVI {
        vec3(-0.939, -0.107, -1.936) + vec3(0.00231, 0.00371, 0.00162) * i as f32
    } else if detailed {
        vec3(-1.133, -0.187, -1.687) + vec3(0.0031, 0.0021, 0.0055) * i as f32
    } else if pet == 0 {
        vec3(-1.127, -0.184, -1.679)
    } else {
        vec3(-1.139, -0.193, -1.683)
    };
    let (nx, ny, nz) = if pet == KSAVI {
        (92, 131, 177)
    } else if detailed {
        (65, 72, 98)
    } else {
        (51usize, 57usize, 78usize)
    };
    let plane = nx * ny;
    let total = plane * nz;
    let pos = |i: usize| {
        origin + vec3((i % nx) as f32, ((i / nx) % ny) as f32, (i / plane) as f32) * step
    };
    let mut grid = (0..total)
        .map(|i| sculpt(pos(i), pet).d)
        .collect::<Vec<_>>();
    let axes = [1, nx, plane];
    let corners = [
        0,
        1,
        nx,
        nx + 1,
        plane,
        plane + 1,
        plane + nx,
        plane + nx + 1,
    ];
    if pet == KSAVI {
        // Ambiguous signs on a voxel face would make four polygons share a
        // single edge. Snap the least certain sample across the zero set.
        for _ in 0..5 {
            let mut n = 0;
            for i in 0..total - plane - nx - 1 {
                if grid[i].abs() > step * 2. || i % nx == nx - 1 || (i / nx) % ny == ny - 1 {
                    continue;
                }
                for (a, b) in [(1, nx), (1, plane), (nx, plane)] {
                    let inside = grid[i] < 0.;
                    if (grid[i + a] < 0.) == inside
                        || (grid[i + b] < 0.) == inside
                        || (grid[i + a + b] < 0.) != inside
                    {
                        continue;
                    }
                    let k = [i, i + a, i + b, i + a + b]
                        .into_iter()
                        .min_by(|&x, &y| grid[x].abs().total_cmp(&grid[y].abs()))
                        .unwrap();
                    grid[k] = if grid[k] < 0. {
                        step * 0.34
                    } else {
                        -step * 0.34
                    };
                    n += 1;
                }
            }
            if n == 0 {
                break;
            }
        }
    }
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    let mut ids = vec![u16::MAX; total];
    for i in 0..total - plane - nx - 1 {
        if i % nx == nx - 1 || (i / nx) % ny == ny - 1 {
            continue;
        }
        let minus = grid[i] < 0.;
        if corners.iter().all(|j| (grid[i + j] < 0.) == minus) {
            continue;
        }
        let mut p = Vec3::ZERO;
        let mut n = 0.;
        for (k, o) in corners.iter().enumerate() {
            for (b, ax) in axes.iter().enumerate() {
                if k & (1 << b) != 0 {
                    continue;
                }
                let j = i + o;
                let (a, c) = (grid[j], grid[j + ax]);
                if (a < 0.) != (c < 0.) {
                    p += pos(j).lerp(pos(j + ax), a / (a - c));
                    n += 1.;
                }
            }
        }
        ids[i] = verts.len() as u16;
        verts.push(vertex(p / n, pet));
        for a in 0..3 {
            if (grid[i + axes[a]] < 0.) == minus {
                continue;
            }
            let u = axes[(a + 1) % 3];
            let v = axes[(a + 2) % 3];
            let quad = [ids[i], ids[i - u], ids[i - u - v], ids[i - v]];
            assert!(!quad.contains(&u16::MAX), "shape outside grid");
            let [a, b, c, d] = quad;
            if minus {
                faces.extend([[a, b, c], [a, c, d]])
            } else {
                faces.extend([[a, c, b], [a, d, c]])
            }
        }
    }
    let mut edges = HashMap::new();
    for t in &faces {
        for j in 0..3 {
            let (a, b) = (t[j], t[(j + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    println!(
        "pet {pet}: {} vertices, {} triangles, {} open edges",
        verts.len(),
        faces.len(),
        edges.values().filter(|&&v| v != 2).count()
    );
    if edges.values().any(|&v| v != 2) || verts.len() + faces.len() != edges.len() + 2 {
        return None;
    }
    Some(Model {
        pet,
        verts,
        faces,
        sphynx: pet == KSAVI,
    })
}
