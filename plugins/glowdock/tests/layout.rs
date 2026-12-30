use glowdock::{design::*, draw::*};
use veyra_sdk::Values;

#[test]
fn negative_origin_mixed_dpi_and_edges() {
    let tiles = (0..13)
        .map(|i| Tile::new(Icon::Art(i), i / 4))
        .collect::<Vec<_>>();
    for area in [
        [-2560, -360, 0, 1080],
        [0, 0, 1920, 1080],
        [1920, 250, 2944, 1018],
    ] {
        for dpi in [1., 1.25, 1.5, 2.] {
            for style in 0..7 {
                let mut v = manifest().normalize(&Values::new());
                v.extend(preset(style));
                for edge in 0..4 {
                    v.insert("edge".into(), edge.into());
                    let space = if edge > 1 {
                        area[3] - area[1]
                    } else {
                        area[2] - area[0]
                    };
                    let l = Layout::new(&v, &tiles, dpi, space as f32);
                    for align in 0..3 {
                        v.insert("align".into(), align.into());
                        let (x, y) = l.position(area, &v, dpi);
                        for (i, s) in l.slots.iter().enumerate() {
                            let (u, b) = l.xy(s.mid, 0.);
                            let (a, c) = (u * l.scale, b * l.scale);
                            assert_eq!(l.hit(a, c), Some(i));
                            assert!((area[0]..area[2]).contains(&(x + a as i32)));
                            assert!((area[1]..area[3]).contains(&(y + c as i32)));
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn filled_edge_covers_reserved_strip() {
    let tiles = [
        Tile::new(Icon::Start, 0),
        Tile::new(Icon::Art(1), 1),
        Tile::new(Icon::Volume, 3),
    ];
    for style in 0..7 {
        let mut v = manifest().normalize(&Values::new());
        v.extend(preset(style));
        v.insert("reserve".into(), true.into());
        v.insert("length".into(), 17.into());
        for dpi in [1., 1.25, 1.5, 2.] {
            for edge in 0..4 {
                v.insert("edge".into(), edge.into());
                let len = if edge < 2 { 1920 } else { 1080 };
                let layout = Layout::new(&v, &tiles, dpi, len as f32);
                let d = (layout.thick * layout.scale).ceil() as i32;
                let area = if edge < 2 {
                    [0, 0, len, d]
                } else {
                    [0, 0, d, len]
                };
                let (x, y) = layout.position(area, &v, dpi);
                let bg = background(&v, &layout);
                for u in [0, 1, len / 2, len - 2, len - 1] {
                    for cross in [0, d / 2, d - 1] {
                        let (a, b) = if edge < 2 { (u, cross) } else { (cross, u) };
                        let alpha = bg.pixel((a - x) as u32, (b - y) as u32).unwrap().alpha();
                        assert!(
                            alpha > 0,
                            "style={style}, dpi={dpi}, edge={edge}, x={a}, y={b}"
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn presets_draw_different_surfaces() {
    let mut seen = std::collections::HashSet::new();
    for i in 0..8 {
        let mut v = manifest().normalize(&Values::new());
        v.extend(preset(i));
        let pic = sample(&v, 1., Some(2));
        assert!(pic.data().chunks_exact(4).any(|p| p[3] > 200));
        assert!(seen.insert(veyra_sdk::sha(pic.data())));
    }
}
