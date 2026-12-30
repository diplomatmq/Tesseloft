#[path = "../../plugins/cursortails/art/sculpt.rs"]
mod sculpt;
fn main() -> anyhow::Result<()> {
    for (pet, name) in veyra_scene::PETS.iter().enumerate() {
        let m = sculpt::build(pet);
        std::fs::create_dir_all(format!("plugins/cursortails/assets/pets/{name}"))?;
        println!(
            "{name} {} vertices, {} triangles",
            m.verts.len(),
            m.faces.len()
        );
        let bytes = m.bake()?;
        let decoded = veyra_scene::Model::load(&bytes)?;
        assert_eq!(m.faces, decoded.faces);
        std::fs::write(
            format!("plugins/cursortails/assets/pets/{name}/model.vym"),
            bytes,
        )?;
    }
    Ok(())
}
