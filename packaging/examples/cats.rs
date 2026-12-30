use tiny_skia::*;
use veyra_scene::*;
fn main() -> anyhow::Result<()> {
    let mut sheet = Pixmap::new(1440, 1080).unwrap();
    sheet.fill(Color::from_rgba8(241, 239, 232, 255));
    let mut r = Renderer::default();
    for (row, pet) in [CHIPSIK, SEMYON, CHIPSIK].into_iter().enumerate() {
        let m = Model::load(&std::fs::read(format!(
            "plugins/cursortails/assets/pets/{}/model.vym",
            PETS[pet]
        ))?)?;
        let mut pic = Pixmap::new(360, 360).unwrap();
        for (i, yaw) in [0.27, 0.89, 1.57, 3.36].into_iter().enumerate() {
            let mut p = Pose {
                yaw,
                time: 1.3,
                phase: i as f32 * 1.1,
                ..Default::default()
            };
            if row == 1 {
                p.yaw = [0.0, 0.92, 1.56, 0.19][i];
                if i == 0 || i == 3 {
                    p.sit = 1.;
                }
                if i == 3 {
                    p.tongue = 1.;
                    p.blink = 0.39;
                }
            }
            if row == 2 {
                p.chase = 1.;
                p.turn = 0.8;
                p.walk = 1.;
                p.run = 0.74;
            }
            r.render(&m, p, 360, 2, pic.data_mut());
            sheet.draw_pixmap(
                i as i32 * 360,
                row as i32 * 360,
                pic.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    sheet.save_png("docs/cats.png")?;
    Ok(())
}
