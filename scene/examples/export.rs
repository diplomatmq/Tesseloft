//! Export the native skin and pose matrices to glTF. Bake markings into vertex colors.
use glam::{Mat4, Quat};
use serde_json::{json, Value};
use std::{collections::HashMap, f32::consts::TAU, fs};
use veyra_scene::*;
#[derive(Default)]
struct Bin {
    bytes: Vec<u8>,
    access: Vec<Value>,
    views: Vec<Value>,
}
impl Bin {
    fn add(&mut self, data: Vec<u8>, ty: &str, kind: u32, n: usize) -> usize {
        let i = self.access.len();
        self.views
            .push(json!({"buffer":0,"byteOffset":self.bytes.len(),"byteLength":data.len()}));
        self.bytes.extend(data);
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
        self.access
            .push(json!({"bufferView":i,"count":n,"componentType":kind,"type":ty}));
        i
    }
    fn floats<const N: usize>(&mut self, it: impl ExactSizeIterator<Item = [f32; N]>) -> usize {
        let ty = match N {
            1 => "SCALAR",
            3 => "VEC3",
            4 => "VEC4",
            16 => "MAT4",
            _ => unreachable!(),
        };
        let count = it.len();
        self.add(
            it.flatten().flat_map(f32::to_le_bytes).collect(),
            ty,
            5126,
            count,
        )
    }
}
fn refine(model: &Model) -> (Vec<Vertex>, Vec<[usize; 3]>) {
    let mut v = model.verts.clone();
    let mut faces = model
        .faces
        .iter()
        .map(|t| t.map(usize::from))
        .collect::<Vec<_>>();
    for _ in 0..3 {
        let mut cache = HashMap::new();
        let mut out = Vec::new();
        for t in faces {
            let mid = [0, 1, 2].map(|k| {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let p = v[a];
                let q = v[b];
                let pos = (p.pos + q.pos) * 0.5;
                let u = face_local(model.pet, pos);
                if u.z < if model.sphynx { 0.197 } else { 0.30 }
                    || u.y.abs() > if model.pet == SEMYON { 0.435 } else { 0.354 }
                    || u.x.abs() > 0.49
                {
                    return None;
                }
                Some(*cache.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let mut w = [0.; BONES];
                    for z in [p, q] {
                        for (j, s) in z.joints.iter().zip(z.weights) {
                            w[*j as usize] += s * 0.5;
                        }
                    }
                    let mut idx: [usize; BONES] = std::array::from_fn(|i| i);
                    idx.sort_by(|a, b| w[*b].total_cmp(&w[*a]));
                    let joints = [idx[0] as u8, idx[1] as u8, idx[2] as u8];
                    let total = joints.iter().map(|&i| w[i as usize]).sum::<f32>();
                    v.push(Vertex {
                        pos,
                        normal: (p.normal + q.normal).normalize(),
                        coat: (p.coat + q.coat) * 0.5,
                        joints,
                        weights: joints.map(|i| w[i as usize] / total),
                    });
                    v.len() - 1
                }))
            });
            match mid.iter().flatten().count() {
                0 => out.push(t),
                1 => {
                    let i = mid.iter().position(Option::is_some).unwrap();
                    let a = t[i];
                    let b = t[(i + 1) % 3];
                    let c = t[(i + 2) % 3];
                    let d = mid[i].unwrap();
                    out.extend([[a, d, c], [d, b, c]]);
                }
                2 => {
                    let i = mid.iter().position(Option::is_none).unwrap();
                    let a = t[i];
                    let b = t[(i + 1) % 3];
                    let c = t[(i + 2) % 3];
                    let d = mid[(i + 1) % 3].unwrap();
                    let e = mid[(i + 2) % 3].unwrap();
                    out.extend([[a, b, d], [a, d, e], [e, d, c]]);
                }
                _ => {
                    let [a, b, c] = t;
                    let [ab, bc, ca] = mid.map(Option::unwrap);
                    out.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
                }
            }
        }
        faces = out;
    }
    (v, faces)
}
const NAMES: [&str; BONES] = [
    "Pelvis",
    "Chest",
    "Head",
    "Ear.L",
    "Ear.R",
    "Thigh.L",
    "Shin.L",
    "Thigh.R",
    "Shin.R",
    "Arm.L",
    "Forearm.L",
    "Arm.R",
    "Forearm.R",
    "Tail.1",
    "Tail.2",
    "Tail.3",
    "Tail.4",
    "Tail.5",
    "Tongue",
];
const PARENT: [usize; BONES] = [
    99, 0, 1, 2, 2, 0, 5, 0, 7, 1, 9, 1, 11, 0, 13, 14, 15, 16, 2,
];
fn export(pet: usize, name: &str) -> anyhow::Result<()> {
    let m = Model::load(&fs::read(format!(
        "plugins/cursortails/assets/pets/{name}/model.vym"
    ))?)?;
    let (v, f) = refine(&m);
    let mut b = Bin::default();
    let pos = b.floats(v.iter().map(|x| x.pos.to_array()));
    let mut lo = Vec3::splat(100.);
    let mut hi = -lo;
    for x in &v {
        lo = lo.min(x.pos);
        hi = hi.max(x.pos);
    }
    b.access[pos]["min"] = json!(lo.to_array());
    b.access[pos]["max"] = json!(hi.to_array());
    let normals = b.floats(v.iter().map(|x| x.normal.to_array()));
    let coat = b.floats(v.iter().map(|x| {
        (coat_color(*x, pet) / 255.)
            .clamp(Vec3::ZERO, Vec3::ONE)
            .powf(2.2)
            .to_array()
    }));
    let weights = b.floats(
        v.iter()
            .map(|x| [x.weights[0], x.weights[1], x.weights[2], 0.]),
    );
    let joints = b.add(
        v.iter()
            .flat_map(|x| {
                let mut a = [0u8; 4];
                for (i, j) in a.iter_mut().enumerate().take(3) {
                    if x.weights[i] > 0. {
                        *j = x.joints[i];
                    }
                }
                a
            })
            .collect(),
        "VEC4",
        5121,
        v.len(),
    );
    let indices = b.add(
        f.iter()
            .flatten()
            .flat_map(|&i| (i as u32).to_le_bytes())
            .collect(),
        "SCALAR",
        5125,
        f.len() * 3,
    );
    for i in [pos, normals, coat, weights, joints] {
        b.views[i]["target"] = json!(34962);
    }
    b.views[indices]["target"] = json!(34963);
    let mut pivot = [Vec3::ZERO; BONES];
    pivot[0] = vec3(0., 0.68, -0.34);
    pivot[1] = vec3(0., 0.66, -0.32);
    pivot[2] = head(pet) - vec3(0., 0.19, 0.21);
    for side in 0..2 {
        let sign = 2. * side as f32 - 1.;
        pivot[3 + side] = head(pet) + vec3(sign * 0.39, 0.29, -0.13);
        for front in 0..2 {
            let z = if front == 0 { -0.481 } else { 0.374 };
            let i = 5 + 4 * front + side * 2;
            pivot[i] = vec3(0.282 * sign, 0.57, z);
            pivot[i + 1] = vec3(
                0.282 * sign,
                0.319,
                z + if front == 0 { 0.037 } else { -0.046 },
            );
        }
    }
    if pet == KSAVI {
        pivot[0] = vec3(0., 0.82, -0.043);
        for (side, d) in [-1., 1.].into_iter().enumerate() {
            pivot[3 + side] = head(pet) + vec3(d * 0.314, 0.199, -0.091);
            for front in 0..2 {
                let base = 5 + 4 * front + side * 2;
                pivot[base] = vec3(0.207 * d, 0.831, if front == 0 { -0.604 } else { 0.495 });
                pivot[base + 1] = vec3(0.207 * d, 0.482, if front == 0 { -0.429 } else { 0.428 });
            }
        }
    }
    pivot[13..TONGUE].copy_from_slice(&tail(pet)[..5]);
    pivot[TONGUE] = tongue_root();
    let bones = if pet == SEMYON { BONES } else { TONGUE };
    let ibm = b.floats(
        pivot[..bones]
            .iter()
            .map(|&p| Mat4::from_translation(-p).to_cols_array()),
    );
    let mut nodes = vec![json!({"name":name,"mesh":0,"skin":0})];
    for i in 0..bones {
        let tr = if i == 0 {
            pivot[i]
        } else {
            pivot[i] - pivot[PARENT[i]]
        };
        let mut node = json!({"name":NAMES[i],"translation":tr.to_array()});
        let children = (0..bones)
            .filter(|&a| PARENT[a] == i)
            .map(|a| a + 1)
            .collect::<Vec<_>>();
        if !children.is_empty() {
            node["children"] = json!(children);
        }
        nodes.push(node);
    }
    let mut animations = vec![];
    let times = b.floats((0..61).map(|k| [k as f32 / 30.]));
    b.access[times]["min"] = json!([0.0]);
    b.access[times]["max"] = json!([2.0]);
    let mut clips = vec!["Walk", "Run", "Turn", "Jump", "Pet", "Sleep"];
    match pet {
        SEMYON => clips.push("TongueOut"),
        KSAVI => clips.push("KsaviNap"),
        CHIPSIK => clips.push("ChaseTail"),
        _ => (),
    }
    for (clip, action) in clips.iter().enumerate() {
        let times = if clip == 6 {
            let idx = b.floats((0..61).map(|k| [k as f32 / 60. * 3.25]));
            b.access[idx]["min"] = json!([0.]);
            b.access[idx]["max"] = json!([3.25]);
            idx
        } else {
            times
        };
        let samples = (0..61)
            .map(|k| {
                let t = k as f32 / 60.;
                let a = t * TAU;
                let mut pose = Pose {
                    time: t * TAU / (if pet == 1 { 9.8 } else { 3.7 }),
                    phase: a * (if clip == 0 { 3. } else { 6. }),
                    ..Default::default()
                };
                match clip {
                    0 => pose.walk = 1.,
                    1 => {
                        pose.walk = 1.;
                        pose.run = 1.;
                    }
                    2 => {
                        pose.yaw = a;
                        pose.turn = 0.45;
                        pose.walk = 0.65;
                    }
                    3 => pose.jump = (a * 0.5).sin().powi(4),
                    4 => pose.petting = smooth(0., 0.4, t) * smooth(1., 0.6, t),
                    6 => pose = trick(pet, t),
                    _ => {
                        pose.sit = smooth(0., 0.35, t);
                        pose.sleep = smooth(0.15, 0.91, t);
                    }
                }
                let j = skeleton(pet, pose);
                std::array::from_fn::<_, BONES, _>(|i| {
                    let r = Quat::from_mat3(&j[i].m).normalize();
                    let point = j[i].apply(pivot[i]);
                    if i == 0 {
                        (r, point)
                    } else {
                        let parent = PARENT[i];
                        let inv = Quat::from_mat3(&j[parent].m).normalize().conjugate();
                        (
                            (inv * r).normalize(),
                            inv * (point - j[parent].apply(pivot[parent])),
                        )
                    }
                })
            })
            .collect::<Vec<_>>();
        let mut samplers = vec![];
        let mut channels = vec![];
        for i in 0..bones {
            let mut previous = Quat::IDENTITY;
            let rot = b.floats(samples.iter().map(|s| {
                let mut q = s[i].0;
                if previous.dot(q) < 0. {
                    q = -q;
                }
                previous = q;
                q.to_array()
            }));
            let tr = b.floats(samples.iter().map(|s| s[i].1.to_array()));
            for (path, data) in [("rotation", rot), ("translation", tr)] {
                channels.push(json!({"sampler":samplers.len(),"target":{"node":1+i,"path":path}}));
                samplers.push(json!({"input":times,"output":data}));
            }
        }
        animations.push(json!({"name":action,"channels":channels,"samplers":samplers}));
    }
    let doc = json!({"asset":{"version":"2.0","generator":"Veyra"},"scene":0,"scenes":[{"nodes":[0,1]}],"nodes":nodes,"animations":animations,
 "materials":[{"name":"Coat","pbrMetallicRoughness":{"metallicFactor":0.0,"roughnessFactor":0.82}}],
 "meshes":[{"name":name,"primitives":[{"attributes":{"POSITION":pos,"NORMAL":normals,"COLOR_0":coat,"WEIGHTS_0":weights,"JOINTS_0":joints},"indices":indices,"material":0}]}],
 "skins":[{"name":"Veyra","joints":(1..=bones).collect::<Vec<_>>(),"skeleton":1,"inverseBindMatrices":ibm}],
 "accessors":b.access,"bufferViews":b.views,"buffers":[{"byteLength":b.bytes.len()}]});
    let mut text = serde_json::to_vec(&doc)?;
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let mut blob = b"glTF".to_vec();
    blob.extend(2u32.to_le_bytes());
    blob.extend(((text.len() + b.bytes.len() + 28) as u32).to_le_bytes());
    blob.extend((text.len() as u32).to_le_bytes());
    blob.extend(b"JSON");
    blob.extend(text);
    blob.extend((b.bytes.len() as u32).to_le_bytes());
    blob.extend(b"BIN\0");
    blob.extend(b.bytes);
    fs::write(format!("docs/models/{name}.glb"), blob)?;
    println!("{name}: {} vertices, {} triangles", v.len(), f.len());
    Ok(())
}
fn main() -> anyhow::Result<()> {
    fs::create_dir_all("docs/models")?;
    if std::env::args().nth(1).as_deref() == Some("ksavi") {
        return export(KSAVI, "ksavi");
    }
    export(KSAVI, "ksavi")?;
    export(0, "cat")?;
    export(1, "dog")?;
    export(SEMYON, "semyon")?;
    export(CHIPSIK, "chipsik")
}
