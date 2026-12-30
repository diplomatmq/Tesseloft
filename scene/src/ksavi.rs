//! Surface details evaluated in the undeformed head frame, also used by glTF.
use crate::*;

// Ksavi's asymmetric facial markings. Coordinates are independent of pose,
// so eyelids and the nose stay aligned with the raised orbital surfaces.
pub fn detail(mut c: Vec3, u: Vec3, blink: f32, aa: f32) -> Vec3 {
    if u.z < 0.018 || u.y > 0.396 || u.x.abs() > 0.402 {
        return c;
    }
    let x = u.x.abs();
    let y = u.y;
    let soft = aa.clamp(0.0015, 0.014);
    let edge = |a: f32| smooth(soft, -soft, a);
    let rough = 0.004 * (u.x * 94. + y * 71.).sin() + 0.003 * (u.x * 181. - y * 144.).cos();
    let spot = |a: f32, b: f32, rx: f32, ry: f32| {
        edge((((u.x - a) / rx).powi(2) + ((y - b) / ry).powi(2) - 1.) * rx * 0.5 + 0.73 * rough)
    };
    let cream = vec3(253., 237., 217.);
    let clay = vec3(196., 131., 84.);

    let pepper = vec3(48., 40., 37.);
    // c contains the prelit charcoal undercoat. Preserve shadows in the blaze.
    let light = ((c.x + c.y + c.z) / 153.).clamp(0.46, 1.115);
    let bridge = (u.x + 0.008 + 0.015 * (y * 15.).sin()).abs() - 0.082 - 0.157 * y;
    let blaze = edge(bridge + rough) * edge(y - 0.203 + rough);
    let chin = edge(y + 0.179 + rough + 0.25 * (x - 0.195) + 0.024 * (u.x * 26.).sin());
    let pads = edge(((x - 0.09).powi(2) + ((y + 0.154) * 1.165).powi(2)).sqrt() - 0.131 + rough);
    let white = blaze
        .max(spot(-0.013, 0.141, 0.106, 0.096))
        .max(pads)
        .max(chin);
    let mask = smooth(0.05, 0.183, u.z);
    c = c.lerp(cream * light, white * mask);
    let gold = spot(0.115, -0.099, 0.027, 0.037)
        .max(spot(0.169, -0.128, 0.048, 0.035) * 0.46)
        .max(spot(0.088, 0.224, 0.034, 0.017))
        .max(spot(-0.213, 0.207, 0.043, 0.017))
        .max(spot(0.285, -0.047, 0.027, 0.018) * 0.7);
    c = c.lerp(clay * light, gold * mask * 0.75);
    let speck = spot(-0.112, -0.136, 0.019, 0.018)
        .max(spot(-0.096, -0.121, 0.012, 0.022))
        .max(spot(-0.164, -0.158, 0.007, 0.009))
        .max(spot(0.092, -0.169, 0.009, 0.006));
    c = c.lerp(pepper * light, speck * mask);
    // Shallow forehead ridges arc around the eyes.
    let fold = (y + 0.11 * x - 0.032 * (x * 13.).cos()) * 105.;
    let ridges = smooth(0.14, 0.225, y) * smooth(0.344, 0.31, y) * smooth(0.35, 0.14, x);
    c += Vec3::splat((fold.sin() - 0.44 * (fold * 2.).cos()) * 10. * ridges * mask);
    if u.z < 0.22 {
        return c;
    }
    // Gently swept, almond-shaped eyes, dark tear line, amber iris and
    // rounded deep green pupils. The opening narrows from both sides.
    let ex = x - 0.187;
    let ey = y - 0.041 - 0.17 * ex;
    if ex.abs() < 0.144 && ey.abs() < 0.13 {
        let px = ex / 0.112;
        let arch = (1. - px * px).max(0.).powf(0.723);
        let close = blink.clamp(0., 1.);
        let top = 0.082 * arch * (1. - close) - 0.016 * close * arch;
        let low = -0.068 * arch * (1. - close) - 0.016 * close * arch;
        let lid = (ey - top).max(low - ey).max(ex.abs() - 0.112);
        let rim = 0.009 + 0.003 * smooth(0.014, 0.064, ey);
        c = c.lerp(vec3(21., 14., 14.) * light, edge(lid - rim));
        if lid < soft && close < 0.99 {
            let dx = ex + 0.008;
            let dy = ey + 0.001;
            let r = dx.hypot(dy);
            let phase = dy.atan2(dx);
            let spokes =
                (phase * 35. + r * 70.).sin() * 0.42 + (phase * 67. - r * 97.).cos() * 0.28;
            let mut iris =
                vec3(252., 189., 55.).lerp(vec3(155., 97., 19.), smooth(-0.051, 0.074, dy));
            iris += vec3(24., 31., 16.) * spokes * smooth(0.009, 0.002, aa);
            iris = iris.lerp(vec3(71., 45., 18.), smooth(0.075, 0.092, r));
            let pupil = (dx * 1.18).hypot(dy);
            iris = iris.lerp(
                vec3(14., 31., 27.) + vec3(5., 20., 18.) * smooth(0., 0.064, dy),
                edge(pupil - 0.050),
            );
            let sheen = smooth(0.014, 0.079, dy);
            iris = iris.lerp(vec3(185., 197., 220.), 0.156 * sheen);
            let glint = edge((dx + u.x.signum() * 0.021).hypot(dy - 0.029) - 0.011)
                .max(0.84 * edge((dx - u.x.signum() * 0.026).hypot(dy + 0.032) - 0.005));
            iris = iris.lerp(Vec3::splat(255.), glint);
            c = c.lerp(iris, edge(lid));
        }
    }
    if u.z > 0.336 && y < 0.004 {
        let nx = x / 0.074;
        let y0 = -0.135 + 0.56 * x;
        let cap = -0.059 - 0.013 * nx * nx;
        let nose = edge((x - 0.072).max(y0 - y).max(y - cap));
        let mut blush = vec3(247., 149., 134.).lerp(vec3(152., 63., 60.), smooth(-0.073, -0.14, y));
        let nostril = (x - 0.043).hypot((y + 0.089 + 0.35 * (x - 0.043)) * 1.65);
        blush = blush.lerp(vec3(80., 33., 36.), edge(nostril - 0.014));
        blush = blush.lerp(
            vec3(255., 201., 186.),
            edge((x + 0.001).hypot(1.8 * (y + 0.073)) - 0.016) * 0.6,
        );
        c = c.lerp(blush, nose);
        let split = (x - 0.0047).max(y + 0.117).max(-0.198 - y);
        let lip = (y + 0.194 + 0.015 * (x * 23.).sin()).abs() - 0.0041;
        let mouth = lip.max(x - 0.123);
        let fold = (split.min(mouth)).max(-0.248 - y);
        c = c.lerp(vec3(109., 52., 53.), edge(fold) * 0.94);
        if x > 0.063 && x < 0.187 {
            let dots = ((x * 101.).sin() * (y * 149. + x * 31.).cos()).abs();
            c *= 1.
                - 0.21
                    * smooth(0.82, 1., dots)
                    * smooth(-0.132, -0.166, y)
                    * smooth(-0.205, -0.168, y);
        }
    }
    c
}
