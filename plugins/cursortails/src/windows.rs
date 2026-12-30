use anyhow::{ensure, Result};
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use veyra_scene::{Model, Pose, Renderer};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Threading::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};
include!(concat!(env!("OUT_DIR"), "/assets.rs"));
pub static MODELS: std::sync::OnceLock<Vec<Vec<u8>>> = std::sync::OnceLock::new();
#[cfg(test)]
pub const MESHES: [&[u8]; veyra_scene::PETS.len()] = [
    include_bytes!("../assets/pets/cat/model.vym"),
    include_bytes!("../assets/pets/dog/model.vym"),
    include_bytes!("../assets/pets/crow/model.vym"),
    include_bytes!("../assets/pets/semyon/model.vym"),
    include_bytes!("../assets/pets/chipsik/model.vym"),
    include_bytes!("../assets/pets/ksavi/model.vym"),
];
pub const ROLES: [u32; 11] = [
    OCR_NORMAL,
    OCR_HAND,
    OCR_IBEAM,
    OCR_WAIT,
    OCR_SIZEWE,
    OCR_SIZENS,
    OCR_SIZENWSE,
    OCR_SIZENESW,
    OCR_SIZEALL,
    OCR_NO,
    OCR_APPSTARTING,
];
pub const STYLE: u32 =
    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
#[derive(Default)]
pub struct Cursors {
    active: bool,
}
impl Cursors {
    pub fn reset(&mut self) -> Result<()> {
        if self.active {
            ensure!(
                unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0) } != 0,
                "SPI_SETCURSORS: {}",
                std::io::Error::last_os_error()
            );
            self.active = false;
            if let Some(p) = std::env::var_os("VEYRA_DIRTY") {
                let _ = std::fs::remove_file(p);
            }
        }
        Ok(())
    }
    pub fn apply(&mut self, style: usize, size: i32, file: &str) -> Result<()> {
        self.reset()?;
        for (i, role) in ROLES.iter().enumerate() {
            let cursor = if style == 5 {
                if i > 0 {
                    break;
                }
                let path = std::path::Path::new(file);
                ensure!(
                    path.is_absolute()
                        && !file.starts_with("\\\\")
                        && matches!(
                            path.extension()
                                .and_then(|x| x.to_str())
                                .unwrap_or_default()
                                .to_ascii_lowercase()
                                .as_str(),
                            "cur" | "ani"
                        )
                        && path.is_file()
                        && path.metadata()?.len() <= 8 * 1024 * 1024,
                    "Choose a local .cur or .ani file (max 8 MiB)"
                );
                let w: Vec<_> = file.encode_utf16().chain([0]).collect();
                unsafe {
                    LoadImageW(
                        null_mut(),
                        w.as_ptr(),
                        IMAGE_CURSOR,
                        size,
                        size,
                        LR_LOADFROMFILE,
                    )
                }
            } else {
                load(CURSORS[style][i], size)
            };
            if cursor.is_null() {
                self.reset()?;
                anyhow::bail!("Cannot load cursor {i}");
            }
            if !self.active {
                if let Some(p) = std::env::var_os("VEYRA_DIRTY") {
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(p)?;
                }
            }
            self.active = true;
            if unsafe { SetSystemCursor(cursor, *role) } == 0 {
                let err = std::io::Error::last_os_error();
                self.reset()?;
                anyhow::bail!("SetSystemCursor: {err}");
            }
        }
        Ok(())
    }
}
pub fn load(cur: &[u8], size: i32) -> HCURSOR {
    let mut data = cur[10..14].to_vec();
    data.extend_from_slice(&cur[22..]);
    unsafe { CreateIconFromResourceEx(data.as_ptr(), data.len() as u32, 0, 0x30000, size, size, 0) }
}
impl Drop for Cursors {
    fn drop(&mut self) {
        let _ = self.reset();
    }
}
pub fn hidden(full: bool, list: &str) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() {
            return false;
        }
        if full {
            let mut r = zeroed();
            let mut m: MONITORINFO = zeroed();
            m.cbSize = size_of::<MONITORINFO>() as u32;
            let mut class = [0u16; 64];
            let n = GetClassNameW(h, class.as_mut_ptr(), 64);
            if !matches!(
                String::from_utf16_lossy(&class[..n as usize]).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd"
            ) && GetWindowRect(h, &mut r) != 0
                && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m) != 0
            {
                let b = m.rcMonitor;
                if r.left <= b.left && r.right >= b.right && r.top <= b.top && r.bottom >= b.bottom
                {
                    return true;
                }
            }
        }
        if !list.trim().is_empty() {
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !p.is_null() {
                let mut path = [0u16; 1024];
                let mut n = 1024;
                let ok = QueryFullProcessImageNameW(p, 0, path.as_mut_ptr(), &mut n);
                CloseHandle(p);
                if ok != 0 {
                    let path = String::from_utf16_lossy(&path[..n as usize]).to_lowercase();
                    let exe = path.rsplit('\\').next().unwrap();
                    return list
                        .split([',', ';'])
                        .any(|s| s.trim().to_lowercase() == exe);
                }
            }
        }
        false
    }
}
pub fn monitor(p: POINT) -> (RECT, f32) {
    unsafe {
        let h = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut m: MONITORINFO = zeroed();
        m.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(h, &mut m);
        let (mut x, mut y) = (96, 96);
        GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (m.rcMonitor, (x as f32 / 96.).clamp(0.75, 4.))
    }
}
pub struct Overlay {
    hwnd: HWND,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    n: i32,
    model: Model,
    renderer: Renderer,
    pet: usize,

    pos: Option<(i32, i32)>,
    pub visible: bool,
}
impl Overlay {
    pub fn new(n: i32, pet: usize) -> Result<Self> {
        unsafe {
            let bytes = MODELS.get().and_then(|v| v.get(pet)).map(Vec::as_slice);
            #[cfg(test)]
            let bytes = bytes.or(Some(MESHES[pet]));
            let model = Model::load(bytes.ok_or_else(|| anyhow::anyhow!("Missing model"))?)?;
            let hwnd = CreateWindowExW(
                STYLE,
                w!("STATIC"),
                w!("Tesseloft • CursorTails"),
                WS_POPUP,
                0,
                0,
                n,
                n,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            ensure!(
                !hwnd.is_null(),
                "Overlay: {}",
                std::io::Error::last_os_error()
            );
            let dc = CreateCompatibleDC(null_mut());
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: n,
                biHeight: -n,
                biPlanes: 1,
                biBitCount: 32,
                ..zeroed()
            };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                DestroyWindow(hwnd);
                anyhow::bail!("No overlay bitmap");
            }
            let old = SelectObject(dc, bmp);
            Ok(Self {
                hwnd,
                dc,
                bmp,
                old,
                bits: bits.cast(),
                n,
                model,
                renderer: Renderer::default(),
                pet,

                pos: None,
                visible: false,
            })
        }
    }
    pub fn hide(&mut self) {
        if self.visible {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }
    pub fn same(&self, n: i32, p: usize) -> bool {
        self.n == n && self.pet == p
    }
    pub fn present(&mut self, x: i32, y: i32, pose: Pose, frozen: bool) -> Result<()> {
        unsafe {
            let n = self.n;
            if self.visible && frozen {
                if self.pos != Some((x, y)) {
                    ensure!(
                        SetWindowPos(
                            self.hwnd,
                            null_mut(),
                            x - n / 2,
                            y - n / 2,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE
                        ) != 0,
                        "Move overlay"
                    );
                    self.pos = Some((x, y));
                }
                return Ok(());
            }
            self.pos = Some((x, y));
            let buf = std::slice::from_raw_parts_mut(self.bits, (n * n * 4) as usize);
            self.renderer.render(
                &self.model,
                pose,
                n as usize,
                if n <= 176 || self.model.sphynx { 2 } else { 1 },
                buf,
            );
            for pixel in buf.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let dest = POINT {
                x: x - n / 2,
                y: y - n / 2,
            };
            let src = POINT { x: 0, y: 0 };
            let size = SIZE { cx: n, cy: n };
            let blend = BLENDFUNCTION {
                BlendOp: 0,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: 1,
            };
            ensure!(
                UpdateLayeredWindow(
                    self.hwnd,
                    null_mut(),
                    &dest,
                    &size,
                    self.dc,
                    &src,
                    0,
                    &blend,
                    ULW_ALPHA
                ) != 0,
                "UpdateLayeredWindow: {}",
                std::io::Error::last_os_error()
            );
            if !self.visible {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                self.visible = true;
            }
            Ok(())
        }
    }
}
impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_resources() {
        for set in CURSORS {
            for file in set {
                for n in [24, 36, 80] {
                    unsafe {
                        let h = load(file, n);
                        assert!(!h.is_null());
                        let mut info = zeroed();
                        assert_ne!(GetIconInfo(h, &mut info), 0);
                        assert!(info.xHotspot < (n as u32) && info.yHotspot < (n as u32));
                        DeleteObject(info.hbmColor);
                        DeleteObject(info.hbmMask);
                        DestroyCursor(h);
                    }
                }
            }
        }
    }
    #[test]
    fn click_through() {
        assert_eq!(
            STYLE & (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED),
            WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED
        );
    }
    #[test]
    fn connected_skin() {
        for data in MESHES {
            let m = Model::load(data).unwrap();
            let mut adj = vec![vec![]; m.verts.len()];
            let mut edges = std::collections::HashMap::new();
            for f in &m.faces {
                for i in 0..3 {
                    let (a, b) = (f[i] as usize, f[(i + 1) % 3] as usize);
                    adj[a].push(b);
                    *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                }
            }
            assert!(edges.values().all(|&c| c == 2));
            let mut stack = vec![0];
            let mut seen = vec![false; m.verts.len()];
            while let Some(j) = stack.pop() {
                if !seen[j] {
                    seen[j] = true;
                    stack.extend(&adj[j]);
                }
            }
            assert!(seen.iter().all(|v| *v));
            for vertex in &m.verts {
                assert!((vertex.weights.iter().sum::<f32>() - 1.).abs() < 0.0001);
            }
        }
    }
    #[test]
    fn distinct_cats() {
        use veyra_scene::{face_local, CHIPSIK, SEMYON};
        let ginger = Model::load(MESHES[CHIPSIK]).unwrap();
        for z in [-0.55, -0.34, -0.13] {
            // Interpolate the painted mesh at a single cross-section. Sorting
            // a strip of vertices would mix the two sides of a curved border.
            let mut row = Vec::new();
            for triangle in &ginger.faces {
                for k in 0..3 {
                    let a = ginger.verts[triangle[k] as usize];
                    let b = ginger.verts[triangle[(k + 1) % 3] as usize];
                    if a.pos.z <= z && b.pos.z > z {
                        let t = (z - a.pos.z) / (b.pos.z - a.pos.z);
                        let point = a.pos.lerp(b.pos, t);
                        if point.x.abs() < 0.252 && point.y > 0.91 {
                            row.push((point.x, a.coat.lerp(b.coat, t).y));
                        }
                    }
                }
            }
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            let dark = row.iter().map(|v| v.1 < 116.).collect::<Vec<_>>();
            let mut strokes = 0;
            for (i, &d) in dark.iter().enumerate() {
                if d && (i == 0 || !dark[i - 1]) {
                    strokes += 1;
                }
            }
            assert_eq!(strokes, 3, "back at z={z}");
        }
        let tux = Model::load(MESHES[SEMYON]).unwrap();
        let nose = tux
            .verts
            .iter()
            .map(|v| face_local(SEMYON, v.pos).z)
            .fold(0f32, f32::max);
        assert!(nose > 0.75);
    }
    #[test]
    fn ksavi_geometry_and_sleep() {
        use veyra_scene::{skeleton, trick, KSAVI};
        let m = Model::load(MESHES[KSAVI]).unwrap();
        assert!(m.sphynx && m.verts.len() > 25000);
        let mut waist = 0.0_f32;
        for v in &m.verts {
            if v.pos.z.abs() < 0.02 {
                waist = waist.max(v.pos.x.abs());
            }
        }
        assert!((0.21..0.29).contains(&waist));
        let mut renderer = Renderer::default();
        let mut rgba = vec![0; 125 * 125 * 4];
        for i in 0..=32 {
            let pose = trick(KSAVI, i as f32 / 32.);
            let bones = skeleton(KSAVI, pose);
            assert!(bones.iter().all(|b| b.m.is_finite() && b.t.is_finite()));
            renderer.render(&m, pose, 125, 2, &mut rgba);
            for (index, pixel) in rgba.chunks_exact(4).enumerate() {
                if index % 125 == 0 || index % 125 == 124 || index / 125 == 0 || index / 125 == 124
                {
                    assert_ne!(pixel[3], 255, "clipped pose at frame {i}");
                }
            }
        }
    }
    #[test]
    fn raster_turns() {
        let mut r = Renderer::default();
        let mut data = vec![0; 128 * 128 * 4];
        for bytes in MESHES {
            let m = Model::load(bytes).unwrap();
            let mut seen = std::collections::HashSet::new();
            for i in 0..32 {
                let p = Pose {
                    yaw: i as f32 * std::f32::consts::TAU / 32.,
                    ..Default::default()
                };
                r.render(&m, p, 128, 2, &mut data);
                let colored = data
                    .as_chunks_mut::<4>()
                    .0
                    .iter()
                    .filter(|p| p[3] == 255)
                    .count();
                assert!(colored > 1000);
                assert!(data
                    .as_chunks_mut::<4>()
                    .0
                    .iter()
                    .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
                seen.insert(veyra_sdk::sha(&data));
            }
            assert_eq!(seen.len(), 32);
        }
    }
}
