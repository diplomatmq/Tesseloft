use crate::rig::posed;
use crate::*;
#[derive(Clone, Copy, Default)]
struct Projected {
    screen: Vec3,
    rgb: Vec3,
    local: Vec3,
}
#[derive(Clone, Copy)]
struct Strand {
    root: Vec3,
    delta: Vec3,
    tint: Vec3,
    opacity: f32,
}

// Stable per-vertex variation prevents the hairs from shimmering when a cat turns.
fn noise(i: u32) -> f32 {
    let a = i.wrapping_mul(0x9E3779B9);
    let b = (a ^ (a >> 16)).wrapping_mul(0x85ebca6b);
    (b >> 8) as f32 * (1. / 16777216.)
}

#[derive(Default)]
pub struct Renderer {
    points: Vec<Projected>,
    fur: Vec<Strand>,
    depth: Vec<f32>,
    color: Vec<[u8; 4]>,
}
#[test]
fn semyon_eye_haze_follows_the_right_eyelid_only() {
    let at = |x: f32, b: f32| {
        face(
            Vec3::splat(20.),
            vec3(x, 0.057 - 0.028 * b, 0.54),
            SEMYON,
            b,
            0.005,
        )
    };
    for b in [0., 0.25, 0.5] {
        let mist = at(-0.251, b);
        let clear = at(0.251, b);
        assert!(mist.z > 100. && mist.z > mist.x && clear.z < 40.);
    }
    assert_eq!(at(-0.251, 1.), at(0.251, 1.));
}

fn circle(x: f32, y: f32, r: f32, soft: f32) -> f32 {
    smooth(r + soft, r - soft, x * x + y * y)
}
pub(crate) fn face(mut c: Vec3, u: Vec3, pet: usize, blink: f32, aa: f32) -> Vec3 {
    let x = u.x.abs();
    let y = u.y;
    let dog = pet == 1;
    let bird = pet == 2;
    let tux = matches!(pet, SEMYON | KSAVI);
    let ink = if tux {
        vec3(7., 7., 10.)
    } else {
        vec3(36., 22., 28.)
    };
    if u.z < 0.255 {
        return c;
    }
    if bird && u.z > 0.485 && y < 0.04 {
        return c.lerp(
            vec3(108., 57., 34.),
            smooth(0.013, 0.002, (y + 0.094 + 0.062 * (u.z - 0.55)).abs()),
        );
    }
    let ex = x - if tux {
        0.251
    } else if bird {
        0.264
    } else {
        0.268
    };
    let ey = y - if tux {
        0.057 + ex * 0.215
    } else if bird {
        0.062
    } else {
        0.041
    };
    if ex.abs() < 0.166 && ey.abs() < 0.204 {
        let height = 1. - blink * 0.96;
        let close = smooth(0.65, 1., blink);
        let px = ex
            / (if tux {
                0.119
            } else if dog {
                0.118
            } else {
                0.112
            });
        let lid = if tux {
            0.097 * (1. - 0.31 * px * px).max(0.5)
        } else {
            0.135
        };
        let py = (ey + blink * 0.028 + close * 0.058 * px * px) / (lid * height + 0.009);
        let d = px * px + py * py;
        let feather = (aa * 10.).clamp(0.009, 0.27);
        let mut eye = ink.lerp(vec3(14., 14., 23.), smooth(-0.55, 0.3, py));
        // Semyon's right eye is on the viewer's left in a frontal pose.
        // Use the signed local coordinate, independent of pose and viewing angle.
        let clouded = pet == SEMYON && u.x < 0.;
        let rim = match pet {
            KSAVI => vec3(254., 190., 56.),
            SEMYON if clouded => vec3(132., 140., 136.),
            SEMYON => vec3(185., 179., 105.),
            CHIPSIK => vec3(151., 125., 72.),
            2 => vec3(83., 139., 181.),
            _ => vec3(149., 76., 32.),
        };
        if pet == KSAVI {
            eye = vec3(13., 33., 34.).lerp(rim, smooth(0.14, 0.27, d) * smooth(1., 0.79, d));
        } else if tux {
            eye = eye.lerp(rim, smooth(0.22, 0.58, d) * smooth(1.01, 0.82, d));
        } else if pet == CHIPSIK {
            eye = eye.lerp(rim, smooth(0.41, 0.87, d) * 0.70);
        }
        eye = eye.lerp(rim, smooth(0.42, 1., d) * smooth(0.26, -0.73, py) * 0.95);
        if clouded {
            let haze = smooth(1.06, 0.045, (px + 0.07).powi(2) + (py + 0.08).powi(2));
            let scatter =
                vec3(132., 143., 158.).lerp(vec3(187., 196., 205.), smooth(0.68, -0.76, py));
            // Keep the pupil dimly visible and the corneal reflection clear.
            eye = eye.lerp(scatter, (0.29 + 0.51 * haze) * smooth(1.09, 0.71, d));
        }
        let glint = (circle(px + 0.27 * u.x.signum(), py - 0.37, 0.081, 0.46 * feather)
            + circle(px - 0.27 * u.x.signum(), py + 0.25, 0.012, 0.17 * feather) * 0.87)
            .min(1.);
        eye = eye.lerp(Vec3::splat(255.), glint).lerp(ink, close);
        if bird {
            c = c.lerp(vec3(237., 219., 185.), smooth(1.4, 1.12, d));
        }
        c = c.lerp(eye, smooth(1. + feather, 0.97 - feather, d));
    }
    if bird {
        return c;
    }
    if pet == SEMYON && y < -0.055 && x > 0.14 {
        for i in 0..3 {
            let f = i as f32;
            let line = (y + 0.194 + 0.029 * f - (x - 0.14) * (0.243 - 0.247 * f)
                + 0.41 * (x - 0.19).powi(2))
            .abs();
            let whisker =
                smooth(0.008 + aa, 0.001, line) * smooth(0.15, 0.225, x) * smooth(0.559, 0.377, x);
            c = c.lerp(vec3(199., 201., 196.), whisker * 0.74);
        }
    }
    if !tux && y < -0.06 && x > 0.26 {
        let blush = ((x - 0.37) / 0.104).powi(2) + ((y + 0.113) / 0.052).powi(2);
        c = c.lerp(vec3(251., 113., 94.), smooth(1.25, 0.0, blush) * 0.64);
    }
    if u.z > 0.50 && x < 0.19 {
        let (w, h) = if tux {
            (0.099, 0.061)
        } else if dog {
            (0.114, 0.078)
        } else {
            (0.076, 0.047)
        };
        let y = if tux { y + 0.073 } else { y };
        let nx = x / w;
        let ny = (y + 0.076) / h;
        let nose = (nx / (0.9 + 0.23 * ny).max(0.5)).powi(2) + ny * ny;
        let nc = if pet == KSAVI {
            vec3(233., 128., 121.)
        } else if tux {
            vec3(15., 14., 19.)
        } else if dog {
            vec3(53., 31., 30.)
        } else {
            vec3(180., 67., 63.)
        };
        let gloss = smooth(
            0.28,
            0.04,
            (nx + 0.25 * u.x.signum()).powi(2) + (ny - 0.45).powi(2),
        );
        let smile =
            (y + 0.181 + (if tux { 0.024 } else { 0.032 }) * (1. - ((x - 0.066) * 15.).powi(2)))
                .abs();
        let line = if x < 0.133 {
            smile.min(if y > -0.187 && y < -0.07 { x } else { 0.25 })
        } else {
            0.25
        };
        c = c.lerp(ink, smooth(0.015 + aa, 0.008 - aa, line));
        if !tux && x > 0.082 && y < -0.111 && y > -0.19 {
            let f = circle(x - 0.129, y + 0.145, 0.00013, 0.00012).max(circle(
                x - 0.158,
                y + 0.17,
                0.00011,
                0.00012,
            ));
            c = c.lerp(vec3(112., 52., 34.), f * 0.53);
        }
        c = c.lerp(
            nc * (1. + 0.3 * ny) + Vec3::splat(gloss * if tux { 64. } else { 93. }),
            smooth(1.05 + aa * 9., 0.95 - aa * 9., nose),
        );
    }
    c
}
impl Renderer {
    /// Orthographic triangle rasterizer. Output is premultiplied RGBA.
    pub fn render(&mut self, m: &Model, p: Pose, n: usize, ss: usize, out: &mut [u8]) {
        let dim = n * ss;
        let size = dim as f32;
        let k = size / if m.sphynx { 3.89 } else { 4.06 };
        assert_eq!(out.len(), n * n * 4);
        self.points.resize(m.verts.len(), Projected::default());
        self.depth.resize(dim * dim, 0.);
        self.depth.fill(-10.);
        self.color.resize(dim * dim, [0; 4]);
        self.color.fill([0; 4]);
        let j = posed(m.pet, p, m.sphynx);
        let (sn, cs) = if m.sphynx {
            0.531_f32.sin_cos()
        } else {
            ELEVATION.sin_cos()
        };
        let project = |q: Vec3| {
            vec3(
                size * 0.5 + q.x * k,
                size * 0.5 + (q.z * sn - (q.y - 0.82) * cs) * k,
                q.z * cs + q.y * sn,
            )
        };
        let view = vec3(0., sn, cs);
        let key = vec3(-0.49, 0.827, 0.276);
        self.fur.clear();
        for (index, (v, o)) in m.verts.iter().zip(&mut self.points).enumerate() {
            let mut q = Vec3::ZERO;
            let mut normal = Vec3::ZERO;
            for i in 0..3 {
                let w = v.weights[i];
                if w == 0. {
                    break;
                }
                let joint = j[v.joints[i] as usize];
                q += joint.apply(v.pos) * w;
                normal += joint.m * v.normal * w;
            }
            let nn = normal.normalize_or_zero();
            let d = nn.dot(key);
            let lambert = (0.39 + 0.61 * d).clamp(0., 1.);
            let rim = (1. - nn.dot(view).clamp(0., 1.)).powi(3);
            let light = 0.598 + 0.454 * lambert + 0.055 * nn.y;
            let fill = (0.5 - 0.5 * d) * vec3(11., 9., 17.);
            let contact = smooth(0.0, 0.32, q.y);
            let mut rgb = v.coat * light
                + fill
                + vec3(40., 38., 39.) * rim
                + vec3(14., 13., 11.) * lambert.powi(6);
            let local = if m.pet == KSAVI && !m.sphynx {
                face_local(KSAVI, v.pos + head(KSAVI) - vec3(0., 1.23, 0.62))
            } else {
                face_local(m.pet, v.pos)
            };
            if m.pet == SEMYON && local.z > 0.45 && local.y < -0.22 && local.x.abs() < 0.155 {
                // The lower lip folds over the tongue during retraction.
                let pink = smooth(1., 13., rgb.x - rgb.y);
                rgb = rgb.lerp(
                    vec3(29., 29., 34.) * light,
                    pink * smooth(0.71, 0.21, p.tongue),
                );
            }
            *o = Projected {
                screen: project(q),
                rgb: rgb * (0.77 + 0.23 * contact),
                local,
            };
            if m.pet == CHIPSIK && local.z < 0.365 && v.pos.y > 0.154 {
                let facing = nn.dot(view);
                if !(-0.27..1.01).contains(&facing) || (facing > 0.40 && n < 146) {
                    continue;
                }
                let edge = smooth(0.63, 0.11, facing.abs());
                let base = v.joints[0] as usize;
                let flow = match base {
                    2 => vec3(v.pos.x * 1.17, local.y * 0.5 - 0.31, -0.54),
                    3 | 4 => vec3(0., 1., -0.22),
                    5..=12 => vec3(0., -1., -0.12),
                    13..=17 => tail(CHIPSIK)[base - 12] - tail(CHIPSIK)[base - 13],
                    _ => vec3(v.pos.x * 0.56, -0.58, -1.),
                };
                let flow = j[base].m * flow;
                let tangent = (flow - nn * nn.dot(flow)).normalize_or_zero();
                let width = match base {
                    3..=12 => 0.52,
                    13..=17 => 1.13,
                    _ => 1.,
                };
                let hair = width * smooth(0.375, 0.10, local.z) * smooth(0.15, 0.28, v.pos.y);
                if hair < 0.04 {
                    continue;
                }
                let count = if edge > 0.4 && n >= 146 { 3 } else { 1 };
                for k in 0..count {
                    let id = index as u32 * 11 + k * 3;
                    let a = noise(id + 1);
                    let b = noise(id + 2) - 0.5;
                    let variation = noise(id + 3) - 0.36;
                    let dir = tangent * 0.058
                        + nn * (0.023 + 0.020 * edge)
                        + nn.cross(tangent) * (b * 0.051);
                    let tip = q + dir * (hair * (0.52 + 0.78 * a));
                    self.fur.push(Strand {
                        root: o.screen,
                        delta: project(tip) - o.screen,
                        tint: o.rgb + vec3(47., 54., 46.) * variation,
                        opacity: (0.47 + edge * 0.32) * smooth(-0.27, -0.07, facing),
                    });
                }
            }
        }
        // Feathered ground shadow and four local contact patches. No desktop texture.
        let mut shadow = |cx: f32, cy: f32, rx: f32, ry: f32, intensity: f32| {
            let (left, top) = ((cx - rx).max(0.) as usize, (cy - ry).max(0.) as usize);
            for y in top..((cy + ry).ceil() as usize).min(dim) {
                let dy = ((y as f32 - cy) / ry).powi(2);
                for x in left..((cx + rx).ceil() as usize).min(dim) {
                    let a = (1. - dy - ((x as f32 - cx) / rx).powi(2)).max(0.);
                    if a > 0. {
                        let c = &mut self.color[y * dim + x];
                        let b = a * a * intensity;
                        let alpha = (c[3] as f32 + (255. - c[3] as f32) * b) as u8;
                        *c = [alpha / 10, alpha / 14, alpha / 10, alpha];
                    }
                }
            }
        };
        let ground = project(if m.pet == KSAVI {
            vec3(0., 0.43 * p.sleep, 0.)
        } else {
            Vec3::ZERO
        });
        let fade = 1. - p.jump * 0.58 - p.flight * 0.48;
        shadow(ground.x, ground.y, k * 1.02, k * 0.815, 0.225 * fade);
        for i in 0..if m.pet == 2 { 2 } else { 4 } {
            let foot = j[6 + i * 2].apply(vec3(
                if i % 2 == 0 { -0.28 } else { 0.28 },
                0.054,
                if m.pet == 2 {
                    0.075
                } else if i < 2 {
                    -0.42
                } else {
                    0.435
                },
            ));
            let pt = project(vec3(foot.x, 0., foot.z));
            shadow(
                pt.x,
                pt.y,
                k * 0.31,
                k * 0.25,
                0.27 * smooth(0.24, 0.025, foot.y),
            );
        }
        let aa = 0.73 / k;
        for indices in &m.faces {
            let [a, b, c] = indices.map(|i| self.points[i as usize]);
            let o = a.screen;
            let ab = b.screen - o;
            let ac = c.screen - o;
            let area = ab.x * ac.y - ab.y * ac.x;
            if area >= -0.00001 {
                continue;
            }
            let inv = area.recip();
            let lo = o.min(b.screen).min(c.screen);
            let hi = o.max(b.screen).max(c.screen);
            let xmax = ((hi.x + 0.5) as usize).min(dim);
            let ymax = ((hi.y + 0.5) as usize).min(dim);
            let xmin = (lo.x + 0.5) as usize;
            let ymin = (lo.y + 0.5) as usize;
            let dv = ac.y * inv;
            let dw = -ab.y * inv;
            for y in ymin..ymax {
                let py = y as f32 + 0.5 - o.y;
                let px = xmin as f32 + 0.5 - o.x;
                let mut v = (px * ac.y - py * ac.x) * inv;
                let mut w = (ab.x * py - ab.y * px) * inv;
                for x in xmin..xmax {
                    let u = 1. - v - w;
                    if u >= -0.00002 && v >= -0.00002 && w >= -0.00002 {
                        let index = y * dim + x;
                        let z = o.z + v * ab.z + w * ac.z;
                        if z > self.depth[index] {
                            self.depth[index] = z;
                            let mut col = a.rgb * u + b.rgb * v + c.rgb * w;
                            let local = a.local * u + b.local * v + c.local * w;
                            // Fine directional fibers stay attached to the undeformed coat.
                            if n >= 140 && !m.sphynx {
                                let grain =
                                    (local.x * 347. + local.z * 104. + (local.y * 32.).sin() * 3.)
                                        .sin()
                                        * (local.y * 61. + local.z * 51.).sin();
                                col += Vec3::splat(grain * 3.35);
                            }
                            if m.sphynx {
                                col = ksavi::detail(col, local, p.blink, aa * 0.68);
                            } else if local.z > 0.252 {
                                col = face(col, local, m.pet, p.blink, aa);
                            }
                            self.color[index] = [col.x as u8, col.y as u8, col.z as u8, 255];
                        }
                    }
                    v += dv;
                    w += dw;
                }
            }
        }
        // Taper and bilinearly filter each strand against the skinned depth buffer.
        // Roots are part of the model and tips can extend just beyond its silhouette.
        for strand in &self.fur {
            let steps = strand.delta.truncate().length().ceil().clamp(1., 22.) as usize;
            for step in 0..steps {
                let t = (step as f32 + 0.5) / steps as f32;
                let pt = strand.root + strand.delta * t;
                if pt.x < 0.5 || pt.y < 0.5 || pt.x >= size - 0.5 || pt.y >= size - 0.5 {
                    continue;
                }
                let x = pt.x - 0.5;
                let y = pt.y - 0.5;
                let start = (y as usize) * dim + x as usize;
                let (u, v) = (x.fract(), y.fract());
                let alpha = strand.opacity * (1. - t * t) * (1. - 0.27 * t);
                for (index, w) in [
                    (start, (1. - u) * (1. - v)),
                    (start + 1, u * (1. - v)),
                    (start + dim, (1. - u) * v),
                    (start + dim + 1, u * v),
                ] {
                    if self.depth[index] > pt.z + 0.006 || w < 0.015 {
                        continue;
                    }
                    let f = w * alpha;
                    let pixel = &mut self.color[index];
                    let a = (pixel[3] as f32 + (255. - pixel[3] as f32) * f + 0.5) as u8;
                    for (c, rgb) in pixel[..3].iter_mut().zip(strand.tint.to_array()) {
                        *c = ((*c as f32 + (rgb - *c as f32) * f + 0.5) as u8).min(a);
                    }
                    pixel[3] = a;
                }
            }
        }
        for y in 0..n {
            for x in 0..n {
                let mut acc = [0u32; 4];
                let idx = (y * ss) * dim + x * ss;
                for sy in 0..ss {
                    for sx in 0..ss {
                        let pixel = self.color[idx + sy * dim + sx];
                        for i in 0..4 {
                            acc[i] += pixel[i] as u32;
                        }
                    }
                }
                let off = 4 * (y * n + x);
                let count = (ss * ss) as u32;
                out[off..off + 4].copy_from_slice(&acc.map(|v| ((v + count / 2) / count) as u8));
            }
        }
    }
}
