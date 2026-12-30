//! Close-up views for art review. Use the actual overlay renderer and bind-space coats.
use tiny_skia::*;
use veyra_scene::*;
fn main() -> anyhow::Result<()> {
    let mut out = Pixmap::new(1440, 912).unwrap();
    out.fill(Color::from_rgba8(242, 239, 232, 255));
    let mut r = Renderer::default();
    let mut pic = Pixmap::new(568, 568).unwrap();
    for (row, pet) in [CHIPSIK, SEMYON].into_iter().enumerate() {
        let m = Model::load(&std::fs::read(format!(
            "plugins/cursortails/assets/pets/{}/model.vym",
            PETS[pet]
        ))?)?;
        let views = if pet == CHIPSIK {
            [0.47, 1.64, 3.45]
        } else {
            [-0.09, 1.27, 0.17]
        };
        for (col, yaw) in views.into_iter().enumerate() {
            let mut p = Pose {
                yaw,
                time: 1.21,
                ..Default::default()
            };
            if pet == SEMYON && col != 1 {
                p.sit = 1.;
                p.blink = 0.20;
            }
            if pet == SEMYON && col == 2 {
                p.tongue = 1.;
                p.blink = 0.46;
            }
            r.render(&m, p, 568, 2, pic.data_mut());
            let dy = if pet == CHIPSIK && col == 2 {
                45
            } else if col == 1 {
                0
            } else {
                34
            };
            out.draw_pixmap(
                480 * col as i32 - 44,
                456 * row as i32 - 56 + dy,
                pic.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    out.save_png("docs/portraits.png")?;
    Ok(())
}
