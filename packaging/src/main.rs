#[path = "../../plugins/cursortails/art/cursors.rs"]
mod cursors;
mod demo;
use veyra_scene::{Model, Pose, Renderer};
fn model_data(i: usize) -> Result<Vec<u8>> {
    Ok(fs::read(format!(
        "{ASSETS}/pets/{}/model.vym",
        veyra_scene::PETS[i]
    ))?)
}
#[path = "../../core/src/vector.rs"]
mod vector;
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signer, SigningKey};
use std::{fs, path::Path};
use vector::*;
use veyra_sdk::*;
const ASSETS: &str = "plugins/cursortails/assets";
fn app_icon() -> Result<()> {
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut pixels = Vec::new();
    for size in sizes {
        let mut a = Art::new(size, size);
        let scale = size as f32 / 64.;
        a.t = tiny_skia::Transform::from_scale(scale, scale);
        brand(&mut a);
        let png = a.p.encode_png()?;
        if size == 256 {
            fs::write("core/tesseloft.png", &png)?;
        }
        ico.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend(((6 + 16 * sizes.len() + pixels.len()) as u32).to_le_bytes());
        pixels.extend(png);
    }
    ico.extend(pixels);
    fs::write("core/tesseloft.ico", ico)?;
    Ok(())
}
fn art() -> Result<()> {
    app_icon()?;
    let mut contact = Art::new(1500, 1324);
    contact.p.fill(color(0xf1f0ed));
    let mut renderer = Renderer::default();
    for i in 0..veyra_scene::PETS.len() {
        let model = Model::load(&model_data(i)?)?;
        let mut pic = tiny_skia::Pixmap::new(236, 236).unwrap();
        for (k, yaw) in [0.42, 1.57, 2.60, 3.78, 5.05, 5.83].iter().enumerate() {
            let p = Pose {
                yaw: *yaw,
                time: 1.,
                phase: k as f32 * 0.94,
                walk: 0.8,
                run: 0.6,
                ..Default::default()
            };
            renderer.render(&model, p, 236, 2, pic.data_mut());
            contact.blit(&pic, 250. * k as f32 + 7., i as f32 * 238., 236.);
        }
    }
    for i in 0..5 {
        let dir = format!("{ASSETS}/cursors/{i}");
        fs::create_dir_all(&dir)?;
        for (j, name) in cursors::ROLES.iter().enumerate() {
            let (p, x, y) = cursors::cursor(i, j);
            fs::write(format!("{dir}/{name}.cur"), cursors::cur(&p, x, y))?;
            if j == 0 {
                contact.blit(&p, 250. * i as f32 + 210., 1210., 84.);
            }
        }
    }
    fs::create_dir_all("docs")?;
    contact.p.save_png("docs/art.png")?;
    Ok(())
}
fn previews() -> Result<Vec<Preview>> {
    let mut ps = vec![];
    for i in 0..veyra_scene::PETS.len() {
        ps.push(STANDARD.encode(model_data(i)?));
    }
    let mut cs = vec![];
    for i in 0..5 {
        cs.push(STANDARD.encode(cursors::cursor(i, 0).0.encode_png()?));
    }
    Ok(vec![
        Preview {
            setting: "pet".into(),
            strips: ps,
            frames: 0,
        },
        Preview {
            setting: "cursor".into(),
            strips: cs,
            frames: 1,
        },
    ])
}
fn signing_key() -> Result<SigningKey> {
    let mut secret = [0; 32];
    hex::decode_to_slice(
        std::io::read_to_string(std::io::stdin())?.trim(),
        &mut secret,
    )?;
    Ok(SigningKey::from_bytes(&secret))
}
fn modules(dir: &Path, release: Option<&SigningKey>, bundled: bool) -> Result<()> {
    use glowdock::{design, draw};
    let mut secret = [0; 32];
    getrandom::getrandom(&mut secret).map_err(|e| anyhow::anyhow!("{e}"))?;
    let key = release
        .cloned()
        .unwrap_or_else(|| SigningKey::from_bytes(&secret));
    // CI reconstructs the exact signed data without access to a private key.
    let signatures: std::collections::BTreeMap<String, String> = if bundled {
        serde_json::from_slice(&fs::read("packaging/bundle-signatures.json")?)?
    } else {
        Default::default()
    };
    let sign = |name: &str, data: &[u8]| -> Result<String> {
        if bundled {
            return signatures
                .get(name)
                .cloned()
                .context("Missing bundle signature");
        }
        Ok(hex::encode(key.sign(data).to_bytes()))
    };
    let public = if bundled {
        fs::read_to_string("packaging/updates-public.hex")?
    } else {
        hex::encode(key.verifying_key().to_bytes())
    };
    let cursor: Manifest =
        serde_json::from_str(include_str!("../../plugins/cursortails/manifest.json"))?;
    let pets = previews()?;
    let mut strips = vec![];
    for i in 0..7 {
        let mut v = design::manifest().normalize(&Values::new());
        v.extend(design::preset(i));
        strips.push(STANDARD.encode(draw::sample(&v, 1.5, Some(4)).encode_png()?));
    }
    let designs = vec![Preview {
        setting: "theme".into(),
        strips,
        frames: 1,
    }];
    for patch in 0..=u64::from(release.is_none() && !bundled) {
        let out = if patch == 0 {
            dir.to_owned()
        } else {
            dir.join("update-fixture")
        };
        fs::create_dir_all(&out)?;
        let mut plugins = vec![];
        for (mut m, preview) in [
            (cursor.clone(), pets.clone()),
            (design::manifest().clone(), designs.clone()),
        ] {
            m.version.patch += patch;
            let payload = if m.id == "glowdock" {
                serde_json::to_vec(&m)?
            } else {
                serde_json::to_vec(&preview[0].strips)?
            };
            let data = pack(&m, &payload)?;
            let url = format!("{}-{}-x64.vypkg", m.id, m.version);
            let e = Entry {
                manifest: m,
                size: data.len(),
                signature: sign(&url, &data)?,
                url,
                sha256: sha(&data),
                previews: preview,
            };
            ensure!(
                unpack(&public, &data, &e, 19045, &Version::new(0, 6, 2))? == payload,
                "Package mismatch"
            );
            fs::write(out.join(&e.url), data)?;
            plugins.push(e);
        }
        let bytes = serde_json::to_vec(&Catalog {
            protocol: API,
            plugins,
        })?;
        let sig = sign("modules.json", &bytes)?;
        catalog(&public, &bytes, &sig)?;
        fs::write(out.join("modules.json"), bytes)?;
        fs::write(out.join("modules.json.sig"), sig)?;
    }
    if release.is_some() || bundled {
        return Ok(());
    }
    let receipt = "packaging/modules-public.hex";
    let old = fs::read_to_string(receipt).unwrap_or_default();
    fs::write(receipt, format!("{public}\n{}", old.trim()))?;
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("bundle") => {
            return modules(
                Path::new(args.get(1).context("Missing bundle directory")?),
                None,
                true,
            )
        }
        Some("public") => {
            println!("{}", hex::encode(signing_key()?.verifying_key().to_bytes()));
            return Ok(());
        }
        Some("release") => {
            let key = signing_key()?;
            ensure!(
                hex::encode(key.verifying_key().to_bytes())
                    == fs::read_to_string("packaging/updates-public.hex")?.trim(),
                "Unexpected signing key"
            );
            let dir = Path::new(args.get(1).context("Missing output directory")?);
            let exe = fs::read(dir.join("Tesseloft.exe"))?;
            let version: Version = args.get(2).context("Missing version")?.parse()?;
            let sign = |data: &[u8]| hex::encode(key.sign(data).to_bytes());
            let bytes = serde_json::to_vec(&serde_json::json!({
                "target":"Tesseloft-windows-x64", "version":version,"size":exe.len(),"sha256":sha(&exe),"signature":sign(&exe)
            }))?;
            fs::write(dir.join("core.json.sig"), sign(&bytes))?;
            fs::write(dir.join("core.json"), bytes)?;
            return modules(&dir.join("catalog"), Some(&key), false);
        }
        _ => {}
    }
    if args.first().map(String::as_str) == Some("icon") {
        return app_icon();
    }
    if args.first().map(String::as_str) == Some("modules") {
        return modules(
            Path::new(args.get(1).context("modules <out>")?),
            None,
            false,
        );
    }
    if args.first().map(String::as_str) == Some("cats") {
        return demo::cats(args.get(1).context("cats <ffmpeg path>")?);
    }
    if args.first().map(String::as_str) == Some("demo") {
        return demo::render(args.get(1).context("demo <ffmpeg path>")?);
    }
    if args.first().map(String::as_str) == Some("art") {
        return art();
    }
    ensure!(
        args.len() == 5 && args[0] == "sign" && args[4].starts_with("https://github.com/"),
        "art | modules <out> | sign <payload> <out> <manifest> <release-url>"
    );
    let mut secret = [0u8; 32];
    hex::decode_to_slice(std::env::var("VEYRA_SIGNING_KEY")?.trim(), &mut secret)?;
    let key = SigningKey::from_bytes(&secret);
    let public = hex::encode(key.verifying_key().to_bytes());
    ensure!(
        public == std::env::var("VEYRA_PUBLIC_KEY")?,
        "Wrong public key"
    );
    let out = Path::new(&args[2]);
    fs::create_dir_all(out)?;
    let manifest: Manifest = serde_json::from_slice(&fs::read(&args[3])?)?;
    let payload = fs::read(&args[1]).context("Build the module first")?;
    let previews = if manifest.id == "cursortails" {
        previews()?
    } else if manifest.id == "glowdock" {
        use glowdock::{design::*, draw};
        let mut strips = vec![];
        for i in 0..7 {
            let mut v = glowdock::design::manifest().normalize(&Values::new());
            v.extend(preset(i));
            strips.push(STANDARD.encode(draw::sample(&v, 1.5, Some(4)).encode_png()?));
        }
        vec![Preview {
            setting: "theme".into(),
            strips,
            frames: 1,
        }]
    } else {
        vec![]
    };
    let data = pack(&manifest, &payload)?;
    let name = format!("{}-{}-x64.vypkg", manifest.id, manifest.version);
    let url = format!("{}/{}", args[4].trim_end_matches('/'), name);
    let e = Entry {
        manifest,
        size: data.len(),
        sha256: sha(&data),
        signature: hex::encode(key.sign(&data).to_bytes()),
        previews,
        url,
    };
    unpack(&public, &data, &e, 19045, &Version::new(0, 6, 2))?;
    fs::write(out.join(name), data)?;
    let json = serde_json::to_vec_pretty(&Catalog {
        protocol: API,
        plugins: vec![e],
    })?;
    fs::write(out.join("plugins.json"), &json)?;
    fs::write(
        out.join("plugins.json.sig"),
        hex::encode(key.sign(&json).to_bytes()),
    )?;
    Ok(())
}
