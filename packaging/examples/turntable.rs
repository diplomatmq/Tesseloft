use tiny_skia::*;
use veyra_scene::*;
fn main() -> anyhow::Result<()> {
    let mut image = Pixmap::new(1440, 1500).unwrap();
    image.fill(Color::from_rgba8(233, 231, 220, 255));
    let mut renderer = Renderer::default();
    for (pet, name) in veyra_scene::PETS.iter().enumerate() {
        let m = Model::load(&std::fs::read(format!(
            "plugins/cursortails/assets/pets/{name}/model.vym"
        ))?)?;
        let mut pic = Pixmap::new(280, 280).unwrap();
        for (i, yaw) in [0., 0.72, 1.57, 2.26, std::f32::consts::PI]
            .iter()
            .enumerate()
        {
            let p = Pose {
                yaw: *yaw,
                time: 1.,
                ..Default::default()
            };
            renderer.render(&m, p, 280, 3, pic.data_mut());
            image.draw_pixmap(
                i as i32 * 288,
                pet as i32 * 300,
                pic.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    image.save_png("docs/angles.png")?;
    Ok(())
}
