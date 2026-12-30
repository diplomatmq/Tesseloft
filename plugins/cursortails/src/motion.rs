use veyra_scene::{smooth, vec2, Vec2, BLEP, CHASE_TAIL, CHIPSIK, SEMYON};

// Integrate the signed curvature of the mouse path. This also works for
// loops wider than the following distance, when the pet moves with the mouse.
#[derive(Default)]
struct Circles {
    direction: Option<Vec2>,
    pending: Vec2,
    turn: f32,
    length: f32,
    age: f32,
    pause: f32,
}
impl Circles {
    fn push(&mut self, d: Vec2, dt: f32) -> f32 {
        self.age += dt;
        self.pause += dt;
        if self.pause > 0.21 || self.age > 2.8 {
            *self = Self::default();
        }
        self.pending += d;
        let length = self.pending.length();
        if length < 3. {
            return 0.;
        }
        let dir = self.pending / length;
        self.pending = Vec2::ZERO;
        self.pause = 0.;
        if let Some(prev) = self.direction {
            let angle = prev.perp_dot(dir).atan2(prev.dot(dir));
            if angle.abs() > 1.52 || length > 180. {
                self.turn = 0.;
                self.length = 0.;
                self.age = 0.;
            } else {
                self.turn += angle;
                self.length += length;
            }
        }
        self.direction = Some(dir);
        if self.turn.abs() >= 4.66 && self.length > 67. {
            let sign = -self.turn.signum();
            *self = Self::default();
            return sign;
        }
        0.
    }
}
#[derive(Clone, Copy)]
pub struct Config {
    pub pet: usize,
    pub speed: f32,
    pub distance: f32,
    pub size: f32,
    pub frequency: f32,
    pub sensitivity: f32,
    pub sleep: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            pet: 0,
            speed: 6.,
            distance: 48.,
            size: 100.,
            frequency: 5.,
            sensitivity: 5.,
            sleep: true,
        }
    }
}
#[derive(Default)]
pub struct Motion {
    pub x: f32,
    pub y: f32,
    pub animator: veyra_scene::Animator,
    pub state: usize,
    pub idle: f32,
    vx: f32,
    vy: f32,
    last: Option<(f32, f32)>,
    angle: f32,
    turn: f32,
    near: f32,
    stroke: f32,
    next: f32,
    age: f32,
    play: f32,
    reaction: usize,
    flight: bool,
    seed: u32,
    pet: usize,
    circle: Circles,
    special: f32,
    direction: f32,
    cooldown: f32,
    idle_played: bool,
    from_gesture: bool,
}
impl Motion {
    pub fn step(&mut self, dt: f32, mx: f32, my: f32, dpi: f32, c: Config) -> veyra_scene::Pose {
        let dt = dt.clamp(0.001, 0.12);
        if self.pet != c.pet {
            *self = Self {
                pet: c.pet,
                ..Default::default()
            };
        }
        let dist = c.distance * dpi;
        let (lx, ly) = self.last.unwrap_or_else(|| {
            self.x = mx - dist;
            self.y = my + dist * 0.6;
            (mx, my)
        });
        self.last = Some((mx, my));
        let delta = (mx - lx).hypot(my - ly) / dpi;
        self.idle = if delta > 0.9 { 0. } else { self.idle + dt };
        let (dx, dy) = (mx - self.x, my - self.y);
        let r = dx.hypot(dy);
        let close = r / dpi < 15. + c.sensitivity * 3.;
        self.cooldown -= dt;
        if delta > 0.9 {
            self.idle_played = false;
        }
        let gesture = if c.pet == CHIPSIK && self.cooldown <= 0. {
            self.circle.push(vec2(mx - lx, my - ly) / dpi, dt)
        } else {
            0.
        };
        let at_rest = !self.idle_played
            && c.frequency > 0.
            && self.idle >= (if c.pet == SEMYON { 4. } else { 8. })
            && (self.idle < 22. || !c.sleep);
        if matches!(c.pet, CHIPSIK | SEMYON)
            && self.cooldown <= 0.
            && self.special <= 0.
            && (gesture != 0. || at_rest)
        {
            self.from_gesture = gesture != 0.;
            self.direction = if self.from_gesture { gesture } else { 1. };
            self.special = 3.25;
            self.cooldown = if self.from_gesture { 4.75 } else { 5.5 };
            self.idle_played = true;
            self.turn = 0.;
            self.stroke = 0.;
            self.play = 0.;
            self.near = 0.;
            self.next = 6.;
            self.vx = 0.;
            self.vy = 0.;
        }
        if self.special > 0. {
            // Finish a mouse loop without interrupting the chase. A deliberate
            // move away or waking the idle cat always restores normal tracking.
            if (self.from_gesture && r > (c.distance + c.size + 182.) * dpi && delta > 1.)
                || (!self.from_gesture && delta > 1.)
            {
                self.special = 0.;
                self.cooldown = 0.35;
            } else {
                let before = self.animator.pose.yaw;
                let remaining = self.special;
                self.special -= dt;
                self.angle = dy.atan2(dx);
                if c.pet == SEMYON {
                    self.state = BLEP;
                    return self.animator.step(dt, 0., 0., BLEP);
                }
                self.state = CHASE_TAIL;
                let ramp = smooth(3.25, 2.82, remaining) * smooth(0., 0.55, remaining);
                let speed = 4.56 * ramp;
                let lead = speed * dt / (1. - (-10.5 * dt).exp());
                let pose = self.animator.step(
                    dt,
                    before + self.direction * lead,
                    68. + 245. * ramp,
                    CHASE_TAIL,
                );
                let radius = self.direction * c.size * 0.235 * dpi;
                self.x += radius * (before.cos() - pose.yaw.cos());
                self.y += radius * (pose.yaw.sin() - before.sin()) * veyra_scene::ELEVATION.sin();
                return pose;
            }
        }
        let angle = dy.atan2(dx);
        let diff = (angle - self.angle).sin().atan2((angle - self.angle).cos());
        self.angle = angle;
        self.turn = if r < dist * 1.8 && delta > 0.4 {
            self.turn * 0.99 + diff
        } else {
            self.turn * 0.88
        };
        self.near = if close { self.near + dt } else { 0. };
        self.stroke = if close {
            self.stroke + delta.min(8.)
        } else {
            self.stroke * 0.8
        };
        self.play -= dt;
        if self.play <= 0.
            && self.idle < 2.5
            && (self.near > 1.3 - c.sensitivity * 0.06
                || self.stroke > 42. - c.sensitivity * 2.
                || self.turn.abs() > 4.8)
        {
            self.reaction = if self.turn.abs() > 4.8 || self.stroke < 8. {
                6
            } else {
                7
            };
            self.play = 1.15;
            self.turn = 0.;
            self.near = 0.;
            self.stroke = 0.;
        }
        let gap = (r - dist).max(0.);
        let accel = 4. + c.speed * 0.95;
        let v = (gap * accel).min((310. + c.speed * 155.) * dpi);
        let k = 1. - (-dt * accel * 1.9).exp();
        self.vx += (v * dx / r.max(1.) - self.vx) * k;
        self.vy += (v * dy / r.max(1.) - self.vy) * k;
        let speed = self.vx.hypot(self.vy) / dpi;
        self.x += self.vx * dt;
        self.y += self.vy * dt;
        // Undo foreshortening so the projected spine follows the pointer at every azimuth.
        let (hx, hy) = if speed > 44. {
            (self.vx, self.vy)
        } else {
            (dx, dy)
        };
        let heading = if hx.hypot(hy) < 1.0 {
            self.animator.pose.yaw
        } else {
            hx.atan2(hy / veyra_scene::ELEVATION.sin())
        };
        self.age += dt;
        self.next -= dt;
        let mut state = if speed > 265. || gap / dpi > 110. {
            2
        } else if speed > 9. {
            1
        } else if self.play > 0. {
            self.reaction
        } else if self.idle > (if c.pet == veyra_scene::KSAVI { 9. } else { 24. }) && c.sleep {
            4
        } else if self.idle > 2.5 {
            3
        } else {
            0
        };
        if c.pet == 2 {
            if state == 2 && !self.flight {
                self.flight = true;
                state = 8;
            } else if self.flight {
                if self.state == 8 && self.age < 0.31 {
                    state = 8;
                } else if speed > 60. {
                    state = 9;
                } else {
                    state = 10;
                    self.flight = false;
                }
            } else if self.state == 10 && self.age < 0.31 {
                state = 10;
            }
            if state == 1 && speed > 120. {
                state = 2;
            }
        }
        let waiting_for_special = matches!(c.pet, CHIPSIK | SEMYON) && !self.idle_played;
        if state == 3 && !waiting_for_special && c.frequency > 0. && self.next <= 0. {
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            self.next = 3. + (10. - c.frequency) * 1.6 + ((self.seed >> 12) % 5) as f32;
            self.reaction = match (self.seed >> 16) % 3 {
                0 => 5,
                1 if c.pet == 0 => 11,
                _ => 6,
            };
            self.play = 1.55;
            state = self.reaction;
        }
        if state != self.state {
            self.age = 0.;
            self.state = state;
        }
        self.animator.step(dt, heading, speed, state)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chase_and_rest() {
        for pet in 0..veyra_scene::PETS.len() {
            let mut m = Motion::default();
            let c = Config {
                pet,
                ..Default::default()
            };
            m.step(0.016, -1000., 0., 1.5, c);
            m.step(0.016, 200., 100., 1.5, c);
            assert_eq!(m.state, if pet == 2 { 8 } else { 2 });
            assert!(m.x < 0.);
            for _ in 0..1800 {
                assert!(m.step(0.017, 200., 100., 1.5, c).yaw.is_finite());
            }
            assert_eq!(m.state, 4);
            assert!(m.animator.frozen());
            assert!(m.animator.pose.sleep > 0.98);
            assert!(m.x > 100. && m.x < 200.);
        }
    }
    #[test]
    fn touch_and_circle() {
        let mut m = Motion::default();
        let c = Config::default();
        m.step(0.02, 0., 0., 1., c);
        for i in 0..25 {
            let a = i as f32 * 0.3;
            m.step(0.02, m.x + 40. * a.cos(), m.y + 40. * a.sin(), 1., c);
        }
        assert_eq!(m.state, 6);
        for i in 0..70 {
            m.step(0.02, m.x + if i % 2 == 0 { 6. } else { -6. }, m.y, 1., c);
        }
        assert_eq!(m.state, 7);
    }

    #[test]
    fn idle_tricks_resume_and_sleep() {
        for pet in [CHIPSIK, SEMYON] {
            let c = Config {
                pet,
                ..Default::default()
            };
            for fps in [30, 60] {
                let mut m = Motion::default();
                let dt = 1. / fps as f32;
                let mut saw = false;
                let mut peak = 0f32;
                let mut yaw = 0.;
                let mut delta = 0.;
                for f in 0..fps * 30 {
                    let p = m.step(dt, 600., 400., 1., c);
                    if f > 0 {
                        assert!((p.yaw - yaw).abs() < 8. * dt);
                    }
                    if m.state == CHASE_TAIL {
                        assert_eq!(pet, CHIPSIK);
                        delta += p.yaw - yaw;
                        assert!(m.idle >= 8.);
                        assert!(!m.animator.frozen());
                        saw |= p.chase > 0.98 && p.run > 0.75;
                    }
                    if m.state == BLEP {
                        assert_eq!(pet, SEMYON);
                        assert!(m.idle >= 4.);
                        saw |= p.tongue > 0.98 && p.sit > 0.98;
                    }
                    yaw = p.yaw;
                    peak = peak.max(p.tongue);
                }
                assert!(saw);
                if pet == CHIPSIK {
                    assert!((delta - std::f32::consts::TAU * 2.).abs() < 0.21);
                    assert_eq!(peak, 0.);
                }
                assert!(m.animator.frozen() && m.state == 4);
                assert!(m.animator.pose.tongue < 0.01 && m.animator.pose.chase < 0.01);
                m.step(dt, 1200., 400., 1., c);
                assert_eq!(m.state, 2);
            }
        }
    }
    #[test]
    fn loops_both_ways_and_no_false_swipes() {
        let c = Config {
            pet: CHIPSIK,
            frequency: 0.,
            ..Default::default()
        };
        for side in [-1., 1.] {
            for radius in [22., 118.] {
                let mut m = Motion::default();
                for i in 0..66 {
                    let angle = (i as f32 * 0.112 * side)
                        .clamp(-std::f32::consts::TAU, std::f32::consts::TAU);
                    m.step(
                        1. / 60.,
                        500. + radius * angle.cos(),
                        300. + radius * angle.sin(),
                        1.25,
                        c,
                    );
                }
                assert_eq!(m.state, CHASE_TAIL);
                assert!(m.direction * side < 0.);
                m.step(0.016, 1800., 500., 1.25, c);
                assert_eq!(m.state, 2);
            }
        }
        let mut m = Motion::default();
        for i in 0..900 {
            m.step(0.02, 500. + 90. * (i as f32 * 0.11).sin(), 300., 1., c);
            assert_ne!(m.state, CHASE_TAIL);
        }
        for _ in 0..500 {
            m.step(0.02, 500., 300., 1., c);
            assert_ne!(m.state, CHASE_TAIL);
        }
    }
    #[test]
    fn changing_pet_clears_trick() {
        for pet in [CHIPSIK, SEMYON] {
            let mut m = Motion::default();
            let c = Config {
                pet,
                ..Default::default()
            };
            for _ in 0..300 {
                m.step(0.03, 10., 40., 1., c);
            }
            let p = m.step(0.03, 120., 60., 1., Config::default());
            assert_eq!((p.tongue, p.chase), (0., 0.));
        }
    }
    #[test]
    fn full_circle() {
        let mut m = Motion::default();
        let mut prev = None;
        let mut seen = [false; 8];
        for i in 0..780 {
            let angle = i as f32 * 0.016;
            let pose = m.step(
                1. / 60.,
                300. * angle.sin(),
                300. * angle.cos(),
                1.,
                Config::default(),
            );
            if let Some(last) = prev {
                let delta: f32 = pose.yaw - last;
                assert!(delta.abs() < 0.14, "yaw discontinuity");
            }
            prev = Some(pose.yaw);
            seen[((pose.yaw.rem_euclid(std::f32::consts::TAU) * 8. / std::f32::consts::TAU)
                as usize)
                % 8] = true;
        }
        assert!(seen.iter().all(|v| *v));
    }
}
