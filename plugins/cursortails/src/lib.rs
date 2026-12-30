pub mod motion;
mod windows;
use anyhow::{ensure, Result};
use std::{
    io,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use veyra_sdk::*;
use windows::*;
use windows_sys::Win32::{
    Foundation::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

fn event(e: Event) -> Result<()> {
    send(io::stdout().lock(), &e)
}
pub fn run(version: Version, data: &[u8]) -> Result<()> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let encoded: Vec<String> = serde_json::from_slice(data)?;
    ensure!(encoded.len() == veyra_scene::PETS.len(), "Invalid mesh set");
    let mut models = Vec::new();
    for (index, text) in encoded.iter().enumerate() {
        let bytes = STANDARD.decode(text)?;
        ensure!(
            veyra_scene::Model::load(&bytes)?.pet == index,
            "Invalid pet"
        );
        models.push(bytes);
    }
    windows::MODELS
        .set(models)
        .map_err(|_| anyhow::anyhow!("Already initialized"))?;

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let m: Manifest = serde_json::from_str(include_str!("../manifest.json"))?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(msg) = receive::<_, Request>(&mut input) {
            if tx.send(msg).is_err() {
                break;
            }
        }
    });
    let Request::Init { api, values } = rx.recv_timeout(Duration::from_secs(6))? else {
        anyhow::bail!("Tesseloft host required")
    };
    ensure!(api == API, "IPC version");
    let mut values = m.normalize(&values);
    let mut cursors = Cursors::default();
    let mut layer: Option<Overlay> = None;
    let mut motion = motion::Motion::default();
    let mut old = Instant::now();
    let mut next = old;
    let mut hide = false;
    let mut last_ping = old;
    let mut applied = None;
    let mut initial = true;
    let mut dirty = true;
    let bench = cfg!(feature = "fixture") && std::env::var_os("VEYRA_MOTION_BENCH").is_some();
    let started = Instant::now();
    let mut last_monitor = std::ptr::null_mut();
    let mut mon = (unsafe { std::mem::zeroed::<RECT>() }, 1.);
    loop {
        let now = Instant::now();
        if now.duration_since(last_ping) > Duration::from_secs(12) {
            break;
        }
        unsafe {
            let mut msg = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let refresh = now >= next || dirty;
        if refresh {
            hide = !bench
                && hidden(
                    values["fullscreen"] == true,
                    values["exclude"].as_str().unwrap(),
                );
            next = now + Duration::from_millis(450);
        }
        let num = |k: &str| values[k].as_i64().unwrap() as usize;
        let cursor = if !hide && values["cursor_on"] == true {
            Some((
                num("cursor"),
                num("cursor_size"),
                values["custom"].as_str().unwrap().to_owned(),
            ))
        } else {
            None
        };
        if cursor != applied {
            let result = if let Some((set, size, file)) = &cursor {
                cursors.apply(*set, *size as i32, file)
            } else {
                cursors.reset()
            };
            if let Err(e) = result {
                event(Event::Error {
                    message: e.to_string(),
                })?;
            }
            applied = cursor;
        }
        let mut delay = Duration::from_millis(250);
        if !hide && values["pet_on"] == true {
            let mut point = POINT { x: 0, y: 0 };
            unsafe {
                GetCursorPos(&mut point);
            }
            if bench {
                let t = started.elapsed().as_secs_f32();
                point.x = 550 + (410. * (t * 2.5).cos()) as i32;
                point.y = 360 + (240. * (t * 3.).sin()) as i32;
            }
            let current = unsafe {
                use windows_sys::Win32::Graphics::Gdi::*;
                MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST)
            };
            if current != last_monitor || refresh {
                mon = monitor(point);
                last_monitor = current;
            }
            let (bounds, dpi) = mon;
            let n = (num("pet_size") as f32 * dpi).round() as i32;
            let pet = num("pet");
            if !layer.as_ref().is_some_and(|l| l.same(n, pet)) {
                layer = Some(Overlay::new(n, pet)?);
            }
            let dt = now.duration_since(old).as_secs_f32();
            let pose = motion.step(
                dt,
                point.x as f32,
                point.y as f32,
                dpi,
                motion::Config {
                    pet,
                    speed: num("speed") as f32,
                    distance: num("distance") as f32,
                    size: num("pet_size") as f32,
                    frequency: num("frequency") as f32,
                    sensitivity: num("sensitivity") as f32,
                    sleep: values["sleep"] == true,
                },
            );
            let (mut x, mut y) = (motion.x as i32, motion.y as i32);
            if motion.idle > 0.45
                || ((motion.x - point.x as f32).abs() < n as f32
                    && (motion.y - point.y as f32).abs() < n as f32)
            {
                x = x.max(bounds.left + n / 2).min(bounds.right - n / 2);
                y = y.max(bounds.top + n / 2).min(bounds.bottom - n / 2);
            }
            layer
                .as_mut()
                .unwrap()
                .present(x, y, pose, motion.animator.frozen())?;
            delay = if motion.animator.frozen() {
                Duration::from_millis(75)
            } else if motion.idle > 1. && matches!(motion.state, 0 | 3 | 4) {
                Duration::from_millis(50)
            } else if num("fps") == 0 {
                Duration::from_micros(33333)
            } else {
                Duration::from_micros(16667)
            };
        } else if values["pet_on"] == false {
            layer = None;
        } else if let Some(l) = &mut layer {
            l.hide();
        }
        if initial {
            event(Event::Ready {
                api: API,
                id: m.id.clone(),
                version: version.clone(),
            })?;
            initial = false;
        } else if dirty {
            event(Event::Applied)?;
        }
        dirty = false;
        old = now;
        match rx.recv_timeout(delay.saturating_sub(now.elapsed())) {
            Ok(Request::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Request::Ping) => {
                last_ping = Instant::now();
                event(Event::Pong)?;
            }
            Ok(Request::Configure { values: v }) => {
                values = m.normalize(&v);
                dirty = true;
            }
            Ok(_) => event(Event::Error {
                message: "Unknown request".into(),
            })?,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    drop(layer);
    cursors.reset()?;
    event(Event::Stopped)
}
