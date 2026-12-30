//! Ksavi. The long forelimbs, narrow waist and cheek planes belong to the
//! actual continuous skin and remain visible as the camera moves around it.
use super::*;

pub(super) fn shape(p: Vec3) -> Field {
    let side = usize::from(p.x > 0.);
    let q = vec3(p.x.abs(), p.y, p.z);
    let ell = |c, r, j| Field::new(oval(q - c, r), j);
    let bone = |a, b, r, t, j| Field::new(sweep(q, a, b, r, t).0, j);
    let mut f = ell(vec3(0., 0.827, -0.593), vec3(0.312, 0.337, 0.469), 0)
        .join(
            ell(vec3(0., 0.854, -0.070), vec3(0.248, 0.269, 0.572), 0),
            0.119,
        )
        .join(
            ell(vec3(0., 0.872, 0.410), vec3(0.285, 0.367, 0.462), 1),
            0.102,
        );
    let t = (p.y - 1.13) * 0.75 + (p.z - 0.67) * 0.66;
    let wr = smooth(-0.32, -0.04, t) * smooth(0.33, 0.12, t);
    let fold = 0.0095 * wr * (73. * t + 2.3 * (q.x * 14. + t * 6.).sin() + 6. * p.x).sin();
    let neck = bone(
        vec3(0., 0.968, 0.518),
        vec3(0., 1.445, 0.90),
        0.244 + fold,
        0.173 + fold,
        1,
    );
    f = f.join(neck, 0.105);
    if p.y < 1.21 && q.x < 0.54 {
        for front in 0..2 {
            let j = 5 + front * 4 + side * 2;
            let leg = if front == 1 {
                // Scapula, elbow, wrist, knuckles.
                bone(
                    vec3(0.195, 0.927, 0.495),
                    vec3(0.214, 0.475, 0.428),
                    0.136,
                    0.086,
                    j,
                )
                .join(
                    bone(
                        vec3(0.214, 0.475, 0.428),
                        vec3(0.201, 0.139, 0.573),
                        0.084,
                        0.058,
                        j + 1,
                    ),
                    0.038,
                )
            } else {
                // A broad thigh tapers to the backward-facing hock.
                bone(
                    vec3(0.194, 0.829, -0.604),
                    vec3(0.214, 0.487, -0.429),
                    0.169,
                    0.115,
                    j,
                )
                .join(
                    bone(
                        vec3(0.214, 0.487, -0.429),
                        vec3(0.217, 0.276, -0.741),
                        0.103,
                        0.063,
                        j + 1,
                    ),
                    0.035,
                )
                .join(
                    bone(
                        vec3(0.217, 0.276, -0.741),
                        vec3(0.207, 0.122, -0.683),
                        0.062,
                        0.052,
                        j + 1,
                    ),
                    0.022,
                )
            };
            let z = if front == 1 { 0.589 } else { -0.673 };
            let mut paw = ell(
                vec3(0.204, 0.083, z + 0.028),
                vec3(0.088, 0.082, 0.127),
                j + 1,
            );
            for k in [-1., 0., 1.] {
                paw = paw.join(
                    ell(
                        vec3(0.204 + k * 0.053, 0.055, z + 0.119 - 0.016 * k * k),
                        vec3(0.037, 0.05, 0.066),
                        j + 1,
                    ),
                    0.012,
                );
            }
            f = f.join(leg.join(paw, 0.036), 0.087);
        }
    }
    if p.z < -0.66 && q.x < 0.245 {
        let pts = tail(KSAVI);
        let mut rope = Field::new(10., 13);
        for i in 0usize..5 {
            let r = 0.053 - i as f32 * 0.0047;
            // Sample a cubic spline so the silhouette remains round at each joint.
            let (a, b, c, d) = (
                pts[i.saturating_sub(1)],
                pts[i],
                pts[i + 1],
                pts[(i + 2).min(5)],
            );
            let mut prev = b;
            let (mut dist, mut s) = (10., 0.);
            for k in 1..=5 {
                let t = k as f32 * 0.2;
                let next = b + 0.5
                    * t
                    * ((c - a) + t * ((2. * a - 5. * b + 4. * c - d) + t * (3. * (b - c) + d - a)));
                let (v, u) = sweep(p, prev, next, r - 0.0047 * (t - 0.2), r - 0.0047 * t);
                if v < dist {
                    dist = v;
                    s = t - 0.2 + 0.2 * u;
                }
                prev = next;
            }
            let mut part = Field::new(dist, 13 + i);
            if i < 4 {
                let w = smooth(0.43, 1.15, s) * 0.53;
                part.skin[13 + i] = 1. - w;
                part.skin[14 + i] = w;
            }
            rope = rope.join(part, 0.006);
        }
        f = f.join(rope, 0.061);
    }
    if p.z < 0.285 || p.y < 0.825 {
        return f;
    }
    let u = face_local(KSAVI, q);
    let head = |c, r| Field::new(oval(u - c, r), 2);
    let delta = 0.006
        * (u.y * 109. + 3. * (u.x * 17.).cos()).cos()
        * smooth(0.134, 0.26, u.y)
        * smooth(0.401, 0.33, u.y)
        * smooth(0.05, 0.24, u.z);
    let mut skull = head(vec3(0., 0.023, -0.006), vec3(0.385, 0.372, 0.369 + delta));
    // Flat cheek planes ending in a narrow jaw. A second pair of small pads
    // forms the short whisker break beside the bridge.
    let w = u - vec3(0.175, -0.085, 0.176);
    skull = skull
        .join(
            Field::new(
                oval(vec3(w.x - 0.48 * w.y, w.y, w.z), vec3(0.203, 0.201, 0.202)),
                2,
            ),
            0.058,
        )
        .join(
            head(vec3(0., -0.25, 0.275), vec3(0.179, 0.115, 0.165)),
            0.068,
        );
    let nose = u - vec3(0., -0.023, 0.363);
    skull = skull
        .join(
            Field::new(
                oval(
                    vec3(nose.x, nose.y, nose.z + 0.72 * nose.y),
                    vec3(0.091, 0.175, 0.073),
                ),
                2,
            ),
            0.044,
        )
        .join(
            head(vec3(0.087, -0.153, 0.395), vec3(0.128, 0.114, 0.127)),
            0.035,
        )
        .join(
            head(vec3(0., -0.097, 0.513), vec3(0.073, 0.046, 0.035)),
            0.012,
        );
    let socket = u - vec3(0.188, 0.041, 0.315);
    skull = skull.join(
        Field::new(
            oval(
                vec3(
                    socket.x,
                    socket.y - 0.23 * socket.x,
                    socket.z + 0.423 * socket.x,
                ),
                vec3(0.13, 0.100, 0.066),
            ),
            2,
        ),
        0.021,
    );
    let brow = u - vec3(0.193, 0.149, 0.256);
    skull = skull.join(
        Field::new(
            oval(
                vec3(brow.x, brow.y - 0.08 * brow.x, brow.z + 0.46 * brow.x),
                vec3(0.16, 0.058, 0.074),
            ),
            2,
        ),
        0.039,
    );
    // Thin-walled, flared pinna with a rim, a scooped bowl and inner cartilage.
    let h = (u.y - 0.125).clamp(0., 0.648);
    let dx = u.x - 0.323 - 0.469 * h;
    let radius = 0.235 - 0.316 * h + 0.038 * (h * 4.85).sin() - 0.039 * smooth(0.104, 0., h);
    let z = u.z + 0.032 + 0.104 * h + dx * 0.42;
    let depth = 0.124 - 0.139 * h;
    let inside = smooth(0.94, 0.54, dx.abs() / radius) * smooth(0.196, 0.352, u.y);
    let cup = (depth - 0.019) * inside;
    let wall = depth - 0.46 * cup;
    let r = ((dx / radius).powi(2)
        + ((z + 0.44 * cup) / wall).powi(2)
        + ((u.y - 0.125 - h) / if h == 0. { 0.11 } else { 0.042 }).powi(2))
    .sqrt();
    let ear = (r - 1.) * wall;
    let helix = oval(
        vec3(dx + 0.069 + 0.22 * (h - 0.25), h - 0.221, z - 0.036),
        vec3(0.036, 0.144, 0.041),
    );
    let ear = Field::new(ear, 3 + side).join(Field::new(helix, 3 + side), 0.027);
    f.join(skull.join(ear, 0.038), 0.069)
}

// Pigmentation in bind space, including the unequal forelegs in the front photo.
pub(super) fn skin(p: Vec3, s: Field) -> Vec3 {
    let u = face_local(KSAVI, p);
    let blue = vec3(72., 71., 78.);
    let shell = vec3(227., 178., 160.);
    let ivory = vec3(254., 234., 212.);
    let apricot = vec3(191., 143., 114.);
    let wave = 0.067 * (p.z * 25. + p.y * 8.).sin()
        + 0.041 * (p.x * 35. + p.z * 17.).cos()
        + 0.035 * (p.z * 74. - p.y * 58. + p.x * 37.).sin()
        + 0.021 * (p.x * 129. + p.y * 114.).cos();
    let spot = |center: Vec3, r: Vec3| smooth(1.043, 0.96, ((p - center) / r).length() + wave);
    let saddle = spot(vec3(-0.159, 0.874, -0.33), vec3(0.563, 0.403, 0.699))
        .max(spot(vec3(0.315, 0.771, 0.309), vec3(0.364, 0.284, 0.531)))
        .max(spot(vec3(-0.216, 0.824, 0.491), vec3(0.228, 0.506, 0.336)))
        .max(spot(vec3(-0.196, 0.457, 0.46), vec3(0.144, 0.271, 0.247)))
        .max(spot(vec3(0.191, 0.383, -0.62), vec3(0.138, 0.165, 0.238)));
    let mut skin = shell.lerp(
        blue,
        saddle
            * smooth(0.481, 0.633, p.y + 0.032 * p.z + wave * 0.39).max(smooth(
                0.112,
                0.21,
                p.x.abs(),
            )),
    );
    let ginger = spot(vec3(0.13, 1.082, -0.672), vec3(0.295, 0.326, 0.498))
        .max(spot(vec3(-0.255, 0.909, -0.751), vec3(0.126, 0.142, 0.232)))
        .max(spot(vec3(-0.08, 1.107, -0.42), vec3(0.141, 0.156, 0.269)))
        .max(spot(vec3(0.158, 1.128, -0.040), vec3(0.172, 0.158, 0.204)))
        .max(spot(vec3(0.219, 0.436, 0.502), vec3(0.101, 0.198, 0.141)))
        .max(spot(vec3(-0.116, 1.09, -0.169), vec3(0.101, 0.186, 0.27)) * 0.87);
    skin = skin.lerp(apricot, ginger * 0.92);
    let slate = spot(vec3(0.19, 1.109, -0.489), vec3(0.174, 0.17, 0.203))
        .max(spot(vec3(0.273, 0.92, -0.725), vec3(0.095, 0.21, 0.105)));
    skin = skin.lerp(blue, slate * 0.91);
    let bib = smooth(0.751, 0.897, p.z + wave * 0.31) * smooth(0.26, 0.05, p.x.abs());
    skin = skin.lerp(ivory, bib.max(smooth(0.18, 0.08, p.y + wave * 0.21)) * 0.89);
    let neck = smooth(0.91, 1.14, p.y) * smooth(0.334, 0.57, p.z);
    let throat = smooth(0.806, 0.923, p.z - 0.54 * (p.y - 1.204) + wave * 0.31);
    skin = skin.lerp(blue.lerp(ivory, throat), neck * 0.79);
    skin = skin.lerp(
        vec3(70., 59., 57.).lerp(vec3(39., 36., 41.), smooth(1.35, 1.71, p.y)),
        s.skin[13..18].iter().sum(),
    );
    let x = u.x.abs();
    let y = u.y;
    let h = (y - 0.125).clamp(0., 0.648);
    let dx = x - 0.323 - 0.469 * h;
    let r = 0.235 - 0.316 * h + 0.038 * (h * 4.85).sin();
    let z = u.z + 0.032 + 0.104 * h + dx * 0.42;
    let bowl =
        smooth(0.95, 0.786, dx.abs() / r) * smooth(-0.044, 0.001, z) * smooth(0.138, 0.26, y);
    let tip = if p.x < 0. { ivory } else { vec3(37., 35., 40.) };
    let rim = vec3(51., 45., 46.).lerp(tip, smooth(0.231, 0.42, y + wave * 0.53));
    let flesh = vec3(209., 117., 109.).lerp(vec3(255., 232., 219.), smooth(0.193, 0.475, y));
    let ear = rim.lerp(flesh, bowl);
    let cap = vec3(52., 48., 50.).lerp(
        apricot,
        spot(
            head(KSAVI) + vec3(-0.117, 0.33, -0.14),
            vec3(0.114, 0.087, 0.134),
        ),
    );
    skin = skin.lerp(cap, s.skin[2]);
    skin = skin.lerp(ear, s.skin[3] + s.skin[4]);
    let texture = (p.y * 107. + p.x * 13. + p.z * 41.).sin() * (p.z * 67. + p.x * 104.).sin();
    skin + Vec3::splat(16. * wave + 6. * texture)
}
