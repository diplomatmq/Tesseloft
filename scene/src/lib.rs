//! Small, transparent, skinned 3D scenes for Veyra. Coordinates: Y up, +Z toward viewer.
use anyhow::{ensure, Result};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
pub use glam::{vec2, vec3, Mat3, Vec2, Vec3};
use std::io::{Read, Write};
pub const PETS: [&str; 6] = ["cat", "dog", "crow", "semyon", "chipsik", "ksavi"];
pub const KSAVI: usize = 5;
pub const SEMYON: usize = 3;
pub const CHIPSIK: usize = 4;
pub const TONGUE: usize = 18;
// Base of the tongue, aligned with the extended muzzle in head space.
pub fn tongue_root() -> Vec3 {
    head(SEMYON) + vec3(0., -0.006, 0.737)
}
pub const BONES: usize = TONGUE + 1;
pub const CHASE_TAIL: usize = 12;
pub const BLEP: usize = 13;
pub const ELEVATION: f32 = 48. * std::f32::consts::PI / 180.;
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub fn head(pet: usize) -> Vec3 {
    [
        vec3(0., 1.075, 0.67),
        vec3(0., 1.065, 0.664),
        vec3(0., 1.15, 0.36),
        vec3(0., 1.172, 0.595),
        vec3(0., 1.075, 0.643),
        vec3(0., 1.465, 0.925),
    ][pet]
}
pub fn face_local(pet: usize, p: Vec3) -> Vec3 {
    let a = p - head(pet);
    // muzzle tipped up to meet the camera
    vec3(
        a.x,
        a.y * 0.92718 - a.z * 0.37461,
        a.z * 0.92718 + a.y * 0.37461,
    )
}
pub fn tail(pet: usize) -> [Vec3; 6] {
    let pts = match pet {
        KSAVI => [
            (-0.94, 0.884),
            (-1.285, 0.933),
            (-1.579, 1.097),
            (-1.704, 1.394),
            (-1.64, 1.64),
            (-1.437, 1.729),
        ],
        0 | SEMYON | CHIPSIK => [
            (-0.75, 0.68),
            (-1.08, 0.79),
            (-1.26, 1.03),
            (-1.28, 1.31),
            (-1.19, 1.56),
            (-0.97, 1.61),
        ],
        1 => [
            (-0.77, 0.74),
            (-1., 0.84),
            (-1.12, 0.98),
            (-1.12, 1.15),
            (-1., 1.24),
            (-0.89, 1.21),
        ],
        _ => [
            (-0.54, 0.7),
            (-0.72, 0.76),
            (-0.9, 0.81),
            (-1.04, 0.85),
            (-1.17, 0.88),
            (-1.3, 0.9),
        ],
    };
    pts.map(|(z, y)| vec3(0., y, z))
}
#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub coat: Vec3,
    pub joints: [u8; 3],
    pub weights: [f32; 3],
}
pub struct Model {
    /// Versioned bind pose. VYM1 receipts keep their original joint coordinates.
    pub sphynx: bool,
    pub pet: usize,
    pub verts: Vec<Vertex>,
    pub faces: Vec<[u16; 3]>,
}
impl Model {
    pub fn bake(&self) -> Result<Vec<u8>> {
        let mut out = ZlibEncoder::new(Vec::new(), Compression::best());
        out.write_all(if self.sphynx { b"VYM2" } else { b"VYM1" })?;
        out.write_all(&[self.pet as u8])?;
        for n in [self.verts.len(), self.faces.len()] {
            out.write_all(&(n as u32).to_le_bytes())?;
        }
        for v in &self.verts {
            for x in v.pos.to_array() {
                out.write_all(&((x * 10000.).round() as i16).to_le_bytes())?;
            }
            for x in v.normal.to_array() {
                out.write_all(&[(x * 127.).round() as i8 as u8])?;
            }
            out.write_all(&v.coat.to_array().map(|v| v.round() as u8))?;
            out.write_all(&v.joints)?;
            out.write_all(&v.weights.map(|w| (w * 255.).round() as u8))?;
        }
        for tri in &self.faces {
            for i in tri {
                out.write_all(&i.to_le_bytes())?;
            }
        }
        Ok(out.finish()?)
    }
    pub fn load(data: &[u8]) -> Result<Self> {
        let mut bytes = Vec::new();
        ZlibDecoder::new(data)
            .take(2_000_000)
            .read_to_end(&mut bytes)?;
        let sphynx = bytes.starts_with(b"VYM2");
        ensure!(
            bytes.len() >= 13
                && (bytes.starts_with(b"VYM1") || (sphynx && bytes[4] as usize == KSAVI))
                && (bytes[4] as usize) < PETS.len(),
            "Invalid Veyra model"
        );
        let pet = bytes[4] as usize;
        let nv = u32::from_le_bytes(bytes[5..9].try_into()?) as usize;
        let nt = u32::from_le_bytes(bytes[9..13].try_into()?) as usize;
        ensure!(
            (4..65536).contains(&nv) && nt <= 131072 && 13 + nv * 18 + nt * 6 == bytes.len(),
            "Bad topology"
        );
        let mut verts = Vec::with_capacity(nv);
        let mut faces = Vec::with_capacity(nt);
        for b in bytes[13..13 + nv * 18].as_chunks::<18>().0 {
            let val = |j: usize| i16::from_le_bytes([b[j], b[j + 1]]) as f32 * 0.0001;
            let pos = vec3(val(0), val(2), val(4));
            let normal =
                vec3(b[6] as i8 as f32, b[7] as i8 as f32, b[8] as i8 as f32).normalize_or_zero();
            let coat = vec3(b[9] as f32, b[10] as f32, b[11] as f32);
            let joints = [b[12], b[13], b[14]];
            let total = b[15] as f32 + b[16] as f32 + b[17] as f32;
            ensure!(
                joints.iter().all(|&j| (j as usize) < BONES) && total > 0.,
                "Bad skin"
            );
            verts.push(Vertex {
                pos,
                normal,
                coat,
                joints,
                weights: [
                    b[15] as f32 / total,
                    b[16] as f32 / total,
                    b[17] as f32 / total,
                ],
            });
        }
        for b in bytes[13 + nv * 18..].as_chunks::<6>().0 {
            let t = [0, 2, 4].map(|j| u16::from_le_bytes([b[j], b[j + 1]]));
            ensure!(t.iter().all(|&i| (i as usize) < nv), "Bad triangle");
            faces.push(t);
        }
        Ok(Self {
            pet,
            verts,
            faces,
            sphynx,
        })
    }
}
mod ksavi;
mod render;
mod rig;
pub use render::Renderer;
pub use rig::{skeleton, trick, Animator, Joint, Pose};
pub fn coat_color(v: Vertex, pet: usize) -> Vec3 {
    let local = face_local(pet, v.pos);
    if pet == KSAVI {
        ksavi::detail(v.coat, local, 0., 0.002)
    } else {
        render::face(v.coat, local, pet, 0., 0.006)
    }
}
