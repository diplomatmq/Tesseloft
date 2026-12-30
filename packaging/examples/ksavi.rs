#[path = "../../plugins/cursortails/art/sculpt.rs"]
mod sculpt;
use tiny_skia::*;
use veyra_scene::*;
fn main() -> anyhow::Result<()> {
    let dir = "plugins/cursortails/assets/pets/ksavi";
    std::fs::create_dir_all(dir)?;
    let path = format!("{dir}/model.vym");
    if !std::env::args().any(|s| s == "--preview") {
        let m = sculpt::build(KSAVI);
        std::fs::write(&path, m.bake()?)?;
    }
    let m = Model::load(&std::fs::read(&path)?)?;
    println!("{} vertices, {} triangles", m.verts.len(), m.faces.len());
    let mut render = Renderer::default();
    if let Some(encoder) = std::env::args().skip_while(|s| s != "--video").nth(1) {
        return film(&m, &mut render, &encoder);
    }
    let mut p = Pixmap::new(1440, 840).unwrap();
    p.fill(Color::from_rgba8(244, 237, 228, 255));
    for (i, yaw) in [0.06, 1.34, 3.92, 0.].iter().enumerate() {
        let n = if i == 3 { 478 } else { 430 };
        let mut frame = Pixmap::new(n, n).unwrap();
        let pose = if i == 3 {
            trick(KSAVI, 0.57)
        } else {
            Pose {
                yaw: *yaw,
                sit: if i == 2 { 0.78 } else { 0. },
                ..Default::default()
            }
        };
        render.render(&m, pose, n as usize, 2, frame.data_mut());
        let (x, y) = if i == 3 {
            (482, 350)
        } else {
            (i as i32 * 480 + 25, 0)
        };
        p.draw_pixmap(
            x,
            y,
            frame.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    p.save_png("docs/ksavi.png")?;
    let mut tile = Pixmap::new(1060, 1060).unwrap();
    render.render(&m, Pose::default(), 1060, 2, tile.data_mut());
    tile.save_png("docs/ksavi-front.png")?;
    let mut actual = Pixmap::new(720, 180).unwrap();
    actual.fill(Color::from_rgba8(41, 43, 48, 255));
    for (i, yaw) in [0., 0.62, 1.43, 3.48, 0.].into_iter().enumerate() {
        let pose = if i == 4 {
            trick(KSAVI, 0.56)
        } else {
            Pose {
                yaw,
                ..Pose::default()
            }
        };
        let mut pet = Pixmap::new(125, 125).unwrap();
        render.render(&m, pose, 125, 2, pet.data_mut());
        actual.draw_pixmap(
            9 + i as i32 * 144,
            27,
            pet.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    actual.save_png("docs/ksavi-cursor.png")?;
    Ok(())
}

// Render an isolated view of the real rig and material, including closed lids.
fn film(m: &Model, renderer: &mut Renderer, ffmpeg: &str) -> anyhow::Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut encoder = Command::new(ffmpeg)
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            "800x720",
            "-r",
            "30",
            "-i",
            "-",
            "-an",
            "-c:v",
            "libx264",
            "-threads",
            "2",
            "-preset",
            "fast",
            "-crf",
            "16",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            "docs/Ksavi.mp4",
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    let mut output = encoder.stdin.take().unwrap();
    let mut frame = Pixmap::new(800, 800).unwrap();
    let mut screen = Pixmap::new(800, 720).unwrap();
    for n in 0..210 {
        let t = n as f32 / 30.;
        let mut pose = trick(KSAVI, (t - 1.6) / 5.);
        let look = (1. - t / 1.6).clamp(0., 1.);
        pose.yaw = 1.42 * look * look * (3. - 2. * look);
        pose.time = t;
        renderer.render(m, pose, 800, 2, frame.data_mut());
        screen.fill(Color::from_rgba8(244, 237, 228, 255));
        screen.draw_pixmap(
            0,
            -38,
            frame.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        output.write_all(screen.data())?;
    }
    drop(output);
    anyhow::ensure!(encoder.wait()?.success(), "video encoder");
    Ok(())
}
