use tiny_skia::*;
use veyra_scene::*;
fn main() -> anyhow::Result<()> {
    let mut image = Pixmap::new(1600, 1240).unwrap();
    image.fill(Color::from_rgba8(233, 231, 220, 255));
    let mut renderer = Renderer::default();
    for (pet, name) in veyra_scene::PETS.iter().enumerate() {
        let m = Model::load(&std::fs::read(format!(
            "plugins/cursortails/assets/pets/{name}/model.vym"
        ))?)?;
        let mut pic = Pixmap::new(224, 224).unwrap();
        for (i, state) in [1, 2, 3, 4, 5, 6, 7].into_iter().enumerate() {
            let mut a = Animator::default();
            let mut p = Pose::default();
            for _ in 0..if state == 6 { 29 } else { 77 } {
                p = a.step(
                    1. / 60.,
                    if i < 2 { 1.36 } else { 0.93 },
                    if state == 2 {
                        385.
                    } else if state == 1 {
                        100.
                    } else {
                        0.
                    },
                    if state == 2 && pet == 2 { 9 } else { state },
                );
            }
            renderer.render(&m, p, 224, 2, pic.data_mut());
            image.draw_pixmap(
                i as i32 * 228,
                pet as i32 * 248,
                pic.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    image.save_png("docs/poses.png")?;
    Ok(())
}
