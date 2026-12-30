//! Deterministic input through the same follower, bone hierarchy and rasterizer as the overlay.
#[path = "../../plugins/cursortails/src/motion.rs"]
mod motion;
use crate::{cursors, model_data, vector::*};
use anyhow::{ensure, Result};
use std::{
    f32::consts::TAU,
    io::Write,
    process::{Command, Stdio},
};
use tiny_skia::{Pixmap, Transform};
use veyra_scene::{smooth, vec2, Model, Renderer, Vec2};
const FPS: usize = 60;
const LENGTH: usize = 16 * FPS;
fn path(t: f32, dir: f32, stroke: Vec2) -> Vec2 {
    let from = vec2(762., 517.);
    let start = vec2(640., 201.);
    let end = vec2(677., 564.);
    if t < 0.8 {
        return from;
    }
    if t < 2. {
        return from.lerp(start, smooth(0.8, 2., t));
    }
    if t < 9.5 {
        let k = (t - 2.) / 7.5;
        let a = TAU * dir * (k - 0.42 * (TAU * k).sin() / TAU);
        return vec2(640. + 398. * a.sin(), 409. - 208. * a.cos());
    }
    if t < 10.8 {
        return start.lerp(vec2(640., 620.), smooth(9.5, 10.8, t));
    }
    if t < 11.4 {
        return vec2(640., 620.);
    }
    if t < 12.65 {
        let k = t - 11.4;
        return stroke + vec2(13. * (k * 22.).sin(), 9. * (k * 19.).cos());
    }
    if t < 13.42 {
        return stroke.lerp(vec2(878., 277.), smooth(12.65, 13.42, t));
    }
    if t < 14.35 {
        return vec2(878., 277.).lerp(end, smooth(13.42, 14.35, t));
    }
    if t < 14.75 {
        return end;
    }
    stroke + vec2(1., 9.)
}
pub fn render(ffmpeg: &str) -> Result<()> {
    let filters = r"drawtext=fontfile='C\:/Windows/Fonts/seguisb.ttf':text='Veyra':fontcolor=0x232320:fontsize=27:x=89:y=38,drawtext=fontfile='C\:/Windows/Fonts/segoeui.ttf':text='CursorTails    /    3D':fontcolor=0x686760:fontsize=20:x=198:y=42,drawtext=fontfile='C\:/Windows/Fonts/seguisb.ttf':text='Рыжик':fontcolor=0x242422:fontsize=23:x=w-tw-44:y=40:enable='lt(t,16)',drawtext=fontfile='C\:/Windows/Fonts/seguisb.ttf':text='Бисквит':fontcolor=0x242422:fontsize=23:x=w-tw-44:y=40:enable='gte(t,16)'";
    let mut proc = encoder(ffmpeg, filters, "docs/CursorTails-3D.mp4")?;
    let mut input = proc.stdin.take().unwrap();
    let mut a = Art::new(1280, 800);
    let mut renderer = Renderer::default();
    let cursor = cursors::cursor(0, 0).0;
    let mut pet_image = Pixmap::new(344, 344).unwrap();
    for pet in 0..2 {
        let model = Model::load(&model_data(pet)?)?;
        let cfg = motion::Config {
            pet,
            distance: 134.,
            frequency: 0.,
            speed: 6.,
            ..Default::default()
        };
        let mut controller = motion::Motion::default();
        let mut stroke = Vec2::ZERO;
        let mut trace = std::collections::VecDeque::<Vec2>::new();
        let mut coverage = [0usize; 8];
        let mut last = None;
        a.p.fill(color(0xf6f5f1));
        a.t = Transform::from_translate(38., 31.).pre_scale(0.625, 0.625);
        brand(&mut a);
        a.t = Transform::identity();
        a.line(175., 38., 175., 64., 0xcac9c3, 1.3);
        a.rect(
            24.,
            98.,
            1232.,
            676.,
            28.,
            if pet == 0 { 0xe9e7df } else { 0xe3eae7 },
        );
        for x in 0..24 {
            for y in 0..13 {
                a.dot(x as f32 * 50. + 65., y as f32 * 50. + 136., 1.1, 0x2474776c);
            }
        }
        let bg = a.p.clone();
        for f in 0..LENGTH {
            let t = f as f32 / FPS as f32;
            if f == 684 || f == 885 {
                stroke = vec2(controller.x, controller.y);
            }
            let m = path(t, if pet == 0 { 1. } else { -1. }, stroke);
            let pose = controller.step(1. / FPS as f32, m.x, m.y, 1., cfg);
            let angle = pose.yaw;
            if let Some(prev) = last {
                let d: f32 = angle - prev;
                ensure!(d.abs() < 0.14, "discontinuous yaw");
            }
            last = Some(angle);
            coverage[((angle.rem_euclid(TAU) * 8. / TAU + 0.5) as usize) % 8] += 1;
            a.p.data_mut().copy_from_slice(bg.data());
            if trace.back().is_none_or(|last| last.distance(m) > 5.) {
                trace.push_back(m);
            }
            if trace.len() > 17
                || trace.back().is_some_and(|last| last.distance(m) < 0.05)
                    && trace.len() > 1
                    && f % 2 == 0
            {
                trace.pop_front();
            }
            for (i, v) in trace.iter().enumerate() {
                a.dot(v.x, v.y, 1. + i as f32 * 0.109, 0x924a504a);
            }
            renderer.render(&model, pose, 344, 2, pet_image.data_mut());
            a.blit(&pet_image, controller.x - 172., controller.y - 172., 344.);
            a.blit(&cursor, m.x - 4.8, m.y - 4.1, 48.);
            // Small compass reflects the actual orientation of the pelvis.
            let o = vec2(1176., 697.);
            for i in 0..8 {
                let v = i as f32 * TAU / 8.;
                let d = vec2(v.sin(), v.cos());
                a.dot(o.x + d.x * 37., o.y + d.y * 37., 2.4, 0x8b8d86);
            }
            a.t = Transform::from_translate(o.x, o.y).pre_rotate(-angle.to_degrees());
            a.shape("M 0 27 L -10 -13 L 0 -8 L 10 -13 Z", 0x3b3d37, 0, 0.);
            a.t = Transform::identity();
            a.rect(48., 737., 150., 4., 2., 0xcccac0);
            a.rect(
                48.,
                737.,
                150. * (f + 1) as f32 / LENGTH as f32,
                4.,
                2.,
                0x51534e,
            );
            input.write_all(a.p.data())?;
        }
        ensure!(coverage.iter().all(|&v| v > 10), "missing heading");
        println!("{} heading bins: {:?}", pet, coverage);
    }
    drop(input);
    ensure!(proc.wait()?.success(), "FFmpeg error");
    Ok(())
}

fn encoder(ffmpeg: &str, filters: &str, path: &str) -> Result<std::process::Child> {
    let proc = Command::new(ffmpeg)
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            "1280x800",
            "-r",
            "60",
            "-i",
            "pipe:0",
            "-vf",
            filters,
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "16",
            "-threads",
            "4",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            path,
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    Ok(proc)
}

fn cat_path(t: f32, left: bool) -> Vec2 {
    let top = vec2(0., -169.);
    let rest = if left {
        vec2(33., 89.)
    } else {
        vec2(55., 131.)
    };
    if t < 4.86 {
        let a = TAU * smooth(0.1, 4.86, t);
        return vec2(if left { 189. } else { -189. } * a.sin(), -169. * a.cos());
    }
    if t < 5.82 {
        return top.lerp(rest, smooth(4.86, 5.82, t));
    }
    if left && (6.22..7.34).contains(&t) {
        let a = TAU * (t - 6.22) / 1.12;
        return rest + vec2(68. * a.sin(), 68. * (a.cos() - 1.));
    }
    if !left && (13.31..17.56).contains(&t) {
        let a = TAU * smooth(13.31, 17.56, t);
        return rest + vec2(147. * a.sin(), 113. * (a.cos() - 1.));
    }
    rest
}

pub fn cats(ffmpeg: &str) -> Result<()> {
    use veyra_scene::{BLEP, CHASE_TAIL, CHIPSIK, SEMYON};
    let filters = r"drawtext=fontfile='C\:/Windows/Fonts/seguisb.ttf':text='Veyra':fontcolor=0x242420:fontsize=29:x=92:y=35,drawtext=fontfile='C\:/Windows/Fonts/segoeui.ttf':text='CursorTails    /    3D':fontcolor=0x676660:fontsize=20:x=207:y=42,drawtext=fontfile='C\:/Windows/Fonts/seguisb.ttf':text='Чипсик':fontcolor=0x42291f:fontsize=32:x=60:y=146,drawtext=fontfile='C\:/Windows/Fonts/seguisb.ttf':text='Семён':fontcolor=0x202622:fontsize=32:x=688:y=146,drawtext=fontfile='C\:/Windows/Fonts/segoeui.ttf':text='Круг мышью':fontcolor=0x714e39:fontsize=21:x=594-tw:y=151:enable='between(t,6.15,7.13)',drawtext=fontfile='C\:/Windows/Fonts/segoeui.ttf':text='Погоня за хвостом':fontcolor=0x714e39:fontsize=21:x=594-tw:y=151:enable='between(t,7.13,10.38)',drawtext=fontfile='C\:/Windows/Fonts/segoeui.ttf':text='После 8 секунд покоя':fontcolor=0x714e39:fontsize=21:x=594-tw:y=151:enable='between(t,15.34,18.59)',drawtext=fontfile='C\:/Windows/Fonts/segoeui.ttf':text='После 4 секунд покоя':fontcolor=0x41574e:fontsize=21:x=1220-tw:y=151:enable='between(t,9.81,13.06)'";
    let mut proc = encoder(ffmpeg, filters, "docs/Chipsik-Semyon.mp4")?;
    let mut input = proc.stdin.take().unwrap();
    let mut a = Art::new(1280, 800);
    a.p.fill(color(0xf8f7f4));
    a.t = Transform::from_translate(38., 31.).pre_scale(0.65, 0.65);
    brand(&mut a);
    a.t = Transform::identity();
    a.line(184., 38., 184., 64., 0xcac9c3, 1.3);
    let mut pets = vec![];
    for (i, pet) in [CHIPSIK, SEMYON].into_iter().enumerate() {
        let x = 24. + 628. * i as f32;
        a.rect(
            x,
            108.,
            604.,
            666.,
            28.,
            if i == 0 { 0xf0e3d6 } else { 0xdfe9e4 },
        );
        for j in 0..12 {
            for k in 0..11 {
                a.dot(
                    x + 38. + 48. * j as f32,
                    232. + 49. * k as f32,
                    1.2,
                    0x264b493f,
                );
            }
        }
        let cfg = motion::Config {
            pet,
            distance: 112.,
            size: 314.,
            ..Default::default()
        };
        pets.push((
            Model::load(&model_data(pet)?)?,
            cfg,
            motion::Motion::default(),
            std::collections::VecDeque::<Vec2>::new(),
        ));
    }
    let bg = a.p.clone();
    let mut renderer = Renderer::default();
    let mut pix = Pixmap::new(314, 314).unwrap();
    let cursor = cursors::cursor(0, 0).0;
    let mut tricks = [0, 0];
    let mut headings = [[false; 8]; 2];
    for f in 0..19 * FPS {
        let time = f as f32 / FPS as f32;
        a.p.data_mut().copy_from_slice(bg.data());
        for (i, (model, cfg, m, path)) in pets.iter_mut().enumerate() {
            let center = vec2(326. + 628. * i as f32, 472.);
            let ptr = center + cat_path(time, i == 0);
            let prev = m.state;
            let yaw = m.animator.pose.yaw;
            let pose = m.step(1. / FPS as f32, ptr.x, ptr.y, 1., *cfg);
            if f > 0 {
                ensure!((pose.yaw - yaw).abs() < 0.14, "yaw jump");
            }
            headings[i][((pose.yaw.rem_euclid(TAU) * 8. / TAU + 0.5) as usize) % 8] = true;
            if prev != m.state && matches!(m.state, CHASE_TAIL | BLEP) {
                tricks[i] += 1;
                println!("pet {} at {time:.2} s, state {}", cfg.pet, m.state);
            }
            path.push_back(ptr);
            if path.len() > 16 {
                path.pop_front();
            }
            for (k, v) in path.iter().enumerate() {
                if ptr.distance(*v) > 4. {
                    a.dot(v.x, v.y, 1. + k as f32 * 0.12, 0x985b574f);
                }
            }
            renderer.render(model, pose, 314, 2, pix.data_mut());
            a.blit(&pix, m.x - 157., m.y - 157., 314.);
            a.blit(&cursor, ptr.x - 4.8, ptr.y - 4.1, 48.);
        }
        input.write_all(a.p.data())?;
    }
    drop(input);
    ensure!(proc.wait()?.success(), "FFmpeg error");
    ensure!(tricks == [2, 1], "missing reactions: {tricks:?}");
    ensure!(
        headings.iter().flatten().all(|&h| h),
        "missing heading: {headings:?}"
    );
    println!("All 8 headings for both cats and all 3 triggers passed.");
    Ok(())
}
