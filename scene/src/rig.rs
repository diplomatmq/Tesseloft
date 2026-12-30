use crate::*;
use std::f32::consts::{PI, TAU};
#[derive(Clone, Copy, Debug, Default)]
pub struct Pose {
    pub yaw: f32,
    pub turn: f32,
    pub phase: f32,
    pub time: f32,
    pub walk: f32,
    pub run: f32,
    pub sit: f32,
    pub sleep: f32,
    pub jump: f32,
    pub flight: f32,
    pub petting: f32,
    pub groom: f32,
    pub stretch: f32,
    pub blink: f32,
    pub chase: f32,
    pub tongue: f32,
}
/// Bounded preview of each new cat's signature move, also sampled by the GLB exporter.
pub fn trick(pet: usize, t: f32) -> Pose {
    let t = t.clamp(0., 1.);
    let mut p = Pose {
        time: t * 3.25,
        ..Default::default()
    };
    if pet == KSAVI {
        p.sleep = smooth(0.02, 0.31, t) * smooth(0.98, 0.81, t);
        p.blink = smooth(0.12, 0.32, t) * smooth(0.94, 0.77, t);
    } else if pet == CHIPSIK {
        let e = 0.15;
        let ramp = smooth(0., e, t) * smooth(1., 1. - e, t);
        let intro = |x: f32| x.powi(3) / (e * e) * (1. - x * 0.5 / e);
        let integral = if t < e {
            intro(t)
        } else if t > 1. - e {
            1. - e - intro(1. - t)
        } else {
            t - e * 0.5
        };
        p.yaw = 2. * TAU * integral / (1. - e);
        p.turn = 0.67 * ramp;
        p.chase = ramp;
        p.phase = 9. * TAU * integral / (1. - e);
        p.walk = ramp;
        p.run = 0.84 * ramp;
    } else if pet == SEMYON {
        p.sit = smooth(0., 0.16, t) * smooth(1., 0.82, t);
        p.tongue = smooth(0.13, 0.24, t) * smooth(0.89, 0.78, t);
        p.blink = p.tongue * (0.47 + 0.12 * (p.time * 4.).sin());
    }
    p
}
#[derive(Default)]
pub struct Animator {
    pub pose: Pose,
    ready: bool,
    prev: usize,
    age: f32,
    rest: f32,
}
fn blend(x: &mut f32, target: f32, rate: f32, dt: f32) {
    *x += (target - *x) * (1. - (-dt * rate).exp());
    if (*x - target).abs() < 0.0005 {
        *x = target;
    }
}
impl Animator {
    pub fn frozen(&self) -> bool {
        self.rest > 1.25
    }
    pub fn step(&mut self, dt: f32, heading: f32, speed: f32, state: usize) -> Pose {
        let dt = dt.min(0.105);
        let p = &mut self.pose;
        if !self.ready {
            p.yaw = heading;
            self.ready = true;
        }
        if self.prev != state {
            self.age = 0.;
            self.prev = state;
            self.rest = 0.;
        }
        self.age += dt;
        let diff = heading - p.yaw;
        let diff = diff.sin().atan2(diff.cos());
        if matches!(state, 0 | 3 | 4) && speed < 1. && diff.abs() < 0.003 {
            self.rest += dt;
        } else {
            self.rest = 0.;
        }
        if self.rest > 1.25 {
            return *p;
        }
        let v = (diff * 10.5).clamp(-7.8, 7.8);
        p.yaw += (diff * (1. - (-dt * 10.5).exp())).clamp(-7.8 * dt, 7.8 * dt);
        blend(&mut p.turn, v / 7.8, 9., dt);
        let active: f32 = if matches!(state, 1 | 2 | 8..=10 | CHASE_TAIL) {
            1.
        } else {
            0.
        };
        blend(
            &mut p.walk,
            active.max(smooth(0.45, 3.9, v.abs()) * 0.66),
            13.,
            dt,
        );
        blend(&mut p.run, smooth(105., 340., speed) * active, 10., dt);
        let lifting = matches!(state, 8 | 9);
        let animation = |i| (state == i) as i32 as f32;
        blend(
            &mut p.sit,
            animation(3) + animation(5) + animation(4) + animation(BLEP),
            6.,
            dt,
        );
        blend(&mut p.sleep, animation(4), 5., dt);
        blend(&mut p.chase, animation(CHASE_TAIL), 9., dt);
        let peek = smooth(0.28, 0.62, self.age) * smooth(3.1, 2.77, self.age);
        blend(&mut p.tongue, animation(BLEP) * peek, 17., dt);
        blend(&mut p.groom, animation(5), 8., dt);
        blend(&mut p.petting, animation(7), 9., dt);
        blend(&mut p.stretch, animation(11), 7., dt);
        blend(&mut p.flight, lifting as i32 as f32, 7., dt);
        let hop = (PI * ((self.age - 0.12) / 0.64).clamp(0., 1.))
            .sin()
            .max(0.);
        blend(&mut p.jump, animation(6) * hop, 22., dt);
        p.time += dt;
        p.phase = (p.phase + dt * TAU * (1.45 + 1.92 * p.run) * p.walk) % TAU;
        let closed = if self.rest < 0.45 {
            (1. - ((p.time % 3.84 - 3.65) * 11.).abs()).max(0.)
        } else {
            0.
        };
        p.blink = p
            .sleep
            .max(p.petting * 0.99)
            .max(closed)
            .max(p.tongue * (0.43 + 0.09 * (p.time * 4.).sin()));
        *p
    }
}
#[derive(Clone, Copy)]
pub struct Joint {
    pub m: Mat3,
    pub t: Vec3,
}
impl Joint {
    pub fn at(m: Mat3, center: Vec3, move_by: Vec3) -> Self {
        Self {
            m,
            t: center + move_by - m * center,
        }
    }
    fn child(self, m: Mat3, center: Vec3, offset: Vec3) -> Self {
        let sub = Self::at(m, center, offset);
        Self {
            m: self.m * sub.m,
            t: self.m * sub.t + self.t,
        }
    }
    pub fn apply(self, p: Vec3) -> Vec3 {
        self.m * p + self.t
    }
}
fn rx(a: f32) -> Mat3 {
    Mat3::from_rotation_x(a)
}
fn ry(a: f32) -> Mat3 {
    Mat3::from_rotation_y(a)
}
fn rz(a: f32) -> Mat3 {
    Mat3::from_rotation_z(a)
}
pub fn skeleton(pet: usize, p: Pose) -> [Joint; BONES] {
    posed(pet, p, pet == KSAVI)
}
pub(crate) fn posed(pet: usize, p: Pose, sphynx: bool) -> [Joint; BONES] {
    let legacy = pet == KSAVI && !sphynx;
    let skull = if legacy {
        vec3(0., 1.23, 0.62)
    } else {
        head(pet)
    };
    let bird = pet == 2;
    let dog = pet == 1;
    let t = p.time;
    let a = p.phase;
    let s = a.sin();
    let step = p.walk;
    let fast = p.run;
    let leap = p.jump;
    let curl = p.chase * (p.turn * 1.62).clamp(-1., 1.);
    let tilt = p.tongue * (0.18 + 0.058 * (3.3 * t).sin());
    let sway = 0.029 * s * step;
    let up = (0.04 + 0.058 * fast) * step * (s * s - 0.24)
        + leap * 0.40
        + p.flight * (0.23 + 0.035 * a.sin());
    let pelvis = if sphynx {
        vec3(0., 0.82, -0.043)
    } else {
        vec3(0., 0.68, -0.34)
    };
    let crouch = p.sit * 0.236 + p.sleep * 0.058;
    let spine = Joint::at(
        ry(p.yaw) * rz(-p.turn * 0.11 + sway) * rx(-leap * 0.13 + fast * a.cos() * 0.089),
        pelvis,
        vec3(sway, up - crouch + p.stretch * 0.1, 0.),
    );
    let mut j = [spine; BONES];
    j[1] = spine.child(
        rx(-p.sit * 0.285 + p.sleep * 0.32 + p.stretch * 0.36)
            * ry(p.turn * 0.185 - 0.042 * s * step + curl * 0.44),
        vec3(0., 0.66, -0.32),
        Vec3::ZERO,
    );
    let wash = p.groom * (0.75 + 0.25 * (t * 9.).sin());
    let nod = 0.035 * (a * 2.).sin() * step + 0.07 * fast - 0.22 * p.petting
        + 0.24 * wash
        + 0.095 * p.stretch
        - 0.10 * p.sit
        + 0.3 * p.sleep
        - tilt * 0.44;
    j[2] = j[1].child(
        ry(p.turn * 0.27 - 0.3 * wash + 0.46 * p.sleep + curl * 1.05)
            * rx(nod)
            * rz(p.petting * (t * 5.).sin() * 0.17 - 0.18 * p.sleep + tilt - curl * 0.11),
        skull - vec3(0., 0.19, 0.21),
        vec3(0., -0.22 * p.sleep + 0.022 * s * step - 0.108 * wash, 0.),
    );
    if pet == SEMYON {
        let lift = 1. - p.tongue;
        let flutter = 0.011 * p.tongue * (6.3 * t).sin();
        // Retract the tip toward the palate, in local head space.
        j[TONGUE] = j[2].child(
            rx(0.086 * p.tongue * (5. * t).sin()),
            tongue_root(),
            vec3(0., 0.101 * lift + flutter, -0.169 * lift),
        );
    }
    for side in 0..2 {
        let sign = side as f32 * 2. - 1.;
        let flick = 0.064 * (t * 5. + sign).sin()
            + 0.087 * step * (a * 2. + sign * 0.2).cos()
            + 0.14 * leap;
        j[3 + side] = if bird {
            spine.child(
                rz(sign * p.flight * (0.48 + 1.03 * (a * 1.64).sin())),
                vec3(0.34 * sign, 0.91, 0.12),
                vec3(0.196 * sign * p.flight, 0., 0.),
            )
        } else {
            j[2].child(
                rz(sign
                    * (flick
                        + if dog {
                            step * (0.17 + 0.21 * (a * 2.).cos())
                        } else {
                            -0.085 * step - 0.16 * p.sleep - 0.24 * p.tongue
                        }))
                    * rx(flick),
                skull
                    + if sphynx {
                        vec3(0.314 * sign, 0.199, -0.091)
                    } else {
                        vec3(0.39 * sign, 0.29, -0.13)
                    },
                Vec3::ZERO,
            )
        };
        for front in 0..2 {
            let base = 5 + front * 4 + side * 2;
            let parent = if front == 0 { spine } else { j[1] };
            let fore = front == 1;
            let x = if bird {
                0.189
            } else if sphynx {
                0.207
            } else {
                0.282
            } * sign;
            let z = if bird {
                0.02
            } else if fore {
                0.374
            } else {
                -0.481
            };
            // Diagonal pairs at a trot; gather the forelegs and hind legs into a gallop.
            let cycle =
                a + PI * (side + front) as f32 - fast * (side as f32 * 2.45 + 0.48 * front as f32);
            let reach = cycle.sin() * (0.34 + 0.32 * fast) * step;
            let lift = cycle.cos().max(0.) * step;
            let folded = if fore {
                p.sleep * 0.82 + p.stretch * 0.84
            } else {
                -p.sit * 0.89
            };
            let wave = if fore && side == 0 {
                wash + p.petting * 0.27
            } else {
                0.
            };
            let shoulder = if sphynx {
                vec3(x, 0.831, if fore { 0.495 } else { -0.604 })
            } else {
                vec3(x, 0.57, z)
            };
            let elbow = if sphynx {
                vec3(x, 0.482, if fore { 0.428 } else { -0.429 })
            } else {
                vec3(x, 0.319, z + if fore { -0.046 } else { 0.037 })
            };
            let arc = reach
                + folded
                + wave * 1.19
                + leap * if fore { 0.68 } else { -0.55 }
                + lift * if fore { 0.26 } else { -0.27 };
            let shift = vec3(
                -0.038 * sign * wave,
                lift * (0.093 + 0.07 * fast) + wave * 0.27 - up.min(0.06) * 0.74
                    + p.sleep * 0.1
                    + if fore {
                        p.stretch * 0.10
                    } else {
                        p.sit * 0.128
                    },
                (if fore { 0.08 } else { 0.145 }) * p.sleep,
            );
            j[base] = parent.child(rx(-arc), shoulder, shift);
            j[base + 1] = j[base].child(
                rx(lift * if fore { 0.57 } else { -0.52 } - wave * 0.99 + folded * 0.58),
                elbow,
                Vec3::ZERO,
            );
        }
    }
    let chain = tail(if legacy { 0 } else { pet });
    let mut parent = spine;
    for i in 0..5 {
        let wag = (t * if dog { 9.8 } else { 3.7 } - i as f32 * 0.39).sin();
        let pitch = if bird {
            0.10 * p.flight
        } else {
            0.044 * (t * 4. - i as f32 * 0.5).cos() + 0.091 * fast + 0.095 * p.sit
        };
        let roll = if bird {
            0.
        } else {
            wag * ((if dog { 0.196 } else { 0.074 }) + 0.04 * step + 0.11 * p.petting)
                - 0.124 * p.turn
                + 0.197 * p.sleep
        };
        let free = rz(roll) * rx(pitch) * ry(roll * 0.37);
        if p.chase > 0.001 && pet == CHIPSIK {
            // Curl the five segments around the inside of the turn. Each segment
            // starts at the previous tip and keeps its bind length.
            use glam::Quat;
            let side = if p.turn < 0. { -1. } else { 1. };
            let a = [1.10, 1.62, 2.20, 2.63, 2.96][i] + 0.12 * wag;
            let dir = vec3(a.sin() * side, 0.18 + 0.14 * wag, -a.cos()).normalize();
            let bind = (chain[i + 1] - chain[i]).normalize();
            let target = Quat::from_rotation_arc(bind, dir);
            let moving = Quat::from_mat3(&(spine.m.transpose() * parent.m * free)).normalize();
            let offset = parent.apply(chain[i]);
            parent = Joint::at(
                spine.m * Mat3::from_quat(moving.slerp(target, curl.abs())),
                chain[i],
                offset - chain[i],
            );
        } else {
            parent = parent.child(free, chain[i], Vec3::ZERO);
        }
        j[13 + i] = parent;
    }
    if pet == KSAVI {
        // Settle on one side, hips rolled back. The head turns independently
        // towards the viewer, one forepaw folds back over the pink belly.
        let f = smooth(0., 1., p.sleep);
        let lean = f * 1.32;
        let turn = ry(lean) * rz(-2.81 * f);
        let hip = if sphynx {
            vec3(0., 0.82, -0.45)
        } else {
            vec3(0., 0.68, -0.32)
        };
        let bed = Joint::at(
            turn,
            hip,
            if sphynx {
                vec3(-0.488, -0.34, 0.37) * f
            } else {
                vec3(-0.37, -0.14, 0.02) * f
            },
        );
        let chest = bed.child(
            ry(-0.43 * f) * rx(-0.24 * f),
            vec3(0., 0.69, -0.14),
            Vec3::ZERO,
        );
        let at = skull;
        let target = if sphynx {
            vec3(0.89, 0.622, 0.112)
        } else {
            vec3(0.66, 0.75, 0.05)
        };
        let face = Joint::at(
            ry(-0.33 * f) * rx(if sphynx { -0.254 * f } else { -0.61 * f }) * rz(-0.36 * f),
            at,
            (target - at) * f,
        );
        let mut rest = [bed; BONES];
        rest[1] = chest;
        rest[2] = face;
        for side in 0..2 {
            let d = side as f32 * 2. - 1.;
            rest[3 + side] = face.child(rz(-d * 0.28), at + vec3(d * 0.38, 0.24, -0.1), Vec3::ZERO);
            for front in 0..2 {
                let base = 5 + front * 4 + side * 2;
                let z = if sphynx {
                    if front == 0 {
                        -0.604
                    } else {
                        0.495
                    }
                } else if front == 0 {
                    -0.481
                } else {
                    0.374
                };
                let parent = if front == 0 { bed } else { chest };
                let swing = [1.07, 0.38, 0.86, 0.28][front * 2 + side];
                rest[base] = parent.child(
                    rx(swing) * rz(0.41 * d),
                    if sphynx {
                        vec3(d * 0.207, 0.831, z)
                    } else {
                        vec3(d * 0.282, 0.57, z)
                    },
                    Vec3::ZERO,
                );
                rest[base + 1] = rest[base].child(
                    rx(if front == 1 { 0.59 } else { -0.53 }),
                    if sphynx {
                        vec3(d * 0.207, 0.482, if front == 0 { -0.429 } else { 0.428 })
                    } else {
                        vec3(d * 0.282, 0.319, z)
                    },
                    Vec3::ZERO,
                );
            }
        }
        let mut joint = bed;
        for i in 0..5 {
            joint = joint.child(rx(-0.26) * ry(0.46), chain[i], Vec3::ZERO);
            rest[i + 13] = joint;
        }

        // Blend the roots in world space and their children around local pivots.
        // Independent world-space rotations can separate adjacent tail segments.
        use glam::Quat;
        let rotate = |a: Mat3, b: Mat3| {
            let a = Quat::from_mat3(&a).normalize();
            let b = Quat::from_mat3(&b).normalize();
            Mat3::from_quat(a.slerp(b, f))
        };
        let awake = j;
        for (i, center) in [(0, hip), (2, at)] {
            let pos = awake[i].apply(center).lerp(rest[i].apply(center), f);
            j[i] = Joint::at(rotate(awake[i].m, rest[i].m), center, pos - center);
        }
        let mut child = |i: usize, parent: usize, pivot: Vec3| {
            let local = |pose: &[Joint; BONES]| {
                let inv = pose[parent].m.transpose();
                (
                    inv * pose[i].m,
                    inv * (pose[i].apply(pivot) - pose[parent].apply(pivot)),
                )
            };
            let (a, da) = local(&awake);
            let (b, db) = local(&rest);
            j[i] = j[parent].child(rotate(a, b), pivot, da.lerp(db, f));
        };
        child(1, 0, vec3(0., 0.69, -0.14));
        for side in 0..2 {
            let d = side as f32 * 2. - 1.;
            child(3 + side, 2, at + vec3(d * 0.38, 0.24, -0.1));
            for front in 0..2 {
                let base = 5 + front * 4 + side * 2;
                let z = if sphynx {
                    if front == 0 {
                        -0.604
                    } else {
                        0.495
                    }
                } else if front == 0 {
                    -0.481
                } else {
                    0.374
                };
                child(
                    base,
                    front,
                    if sphynx {
                        vec3(d * 0.207, 0.831, z)
                    } else {
                        vec3(d * 0.282, 0.57, z)
                    },
                );
                child(
                    base + 1,
                    base,
                    if sphynx {
                        vec3(d * 0.207, 0.482, if front == 0 { -0.429 } else { 0.428 })
                    } else {
                        vec3(d * 0.282, 0.319, z)
                    },
                );
            }
        }
        for (i, &pivot) in chain.iter().take(5).enumerate() {
            child(13 + i, if i == 0 { 0 } else { 12 + i }, pivot);
        }
    }
    j
}

#[test]
fn ksavi_tail_stays_connected_during_roll() {
    for frame in 0..=100 {
        let pose = trick(KSAVI, frame as f32 / 100.);
        let joints = skeleton(KSAVI, pose);
        let mut parent = joints[0];
        for (i, &pivot) in tail(KSAVI).iter().take(5).enumerate() {
            let child = joints[13 + i];
            assert!(child.apply(pivot).distance(parent.apply(pivot)) < 0.00001);
            parent = child;
        }
    }
}
