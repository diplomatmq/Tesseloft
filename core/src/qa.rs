//! Opt-in, local-only Windows end-to-end harness, never compiled into distributed builds.
use super::*;
use std::{fs, io::Write, os::windows::io::AsRawHandle, thread, time::Duration};
use veyra_sdk::*;
use windows_sys::Win32::System::ProcessStatus::*;
include!("dock_qa.rs");
const ID: &str = "cursortails";
fn pump(a: &mut App, ms: u64) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        unsafe {
            let mut msg = zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        a.tick();
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}
fn wait(a: &mut App) -> Result<()> {
    let start = Instant::now();
    while a.progress.is_some() {
        ensure!(start.elapsed().as_secs() < 15, "Timed out");
        pump(a, 25)?;
    }
    Ok(())
}
fn snap(window: &mut Window, a: &App, page: usize, name: &str) -> Result<()> {
    fs::write(".tools/qa-step", name)?;
    window.ui.goto(page);
    window.ui.frame = 3;
    if name == "semyon" {
        window.ui.trick_started = Some(Instant::now() - Duration::from_millis(1320));
    }
    if name == "cursors" {
        window.ui.group = 1;
    }
    if name == "behavior" {
        window.ui.group = 2;
    }
    unsafe {
        window.render(a);
    }
    FRAME.with(|f| -> Result<()> {
        let f = f.borrow();
        let f = f.as_ref().unwrap();
        let mut pix = tiny_skia::Pixmap::new(f.w as u32, f.h as u32).unwrap();
        pix.data_mut().copy_from_slice(&f.data);
        for c in pix.data_mut().as_chunks_mut::<4>().0 {
            c.swap(0, 2);
            c[3] = 255;
        }
        pix.save_png(format!("docs/{name}.png"))?;
        Ok(())
    })
}
fn sample(h: HANDLE) -> Result<(f64, f64, f64)> {
    unsafe {
        let mut t: [FILETIME; 4] = zeroed();
        ensure!(
            GetProcessTimes(h, &mut t[0], &mut t[1], &mut t[2], &mut t[3]) != 0,
            "GetProcessTimes"
        );
        let sec =
            |f: FILETIME| (((f.dwHighDateTime as u64) << 32) + f.dwLowDateTime as u64) as f64 / 1e7;
        let mut m: PROCESS_MEMORY_COUNTERS_EX = zeroed();
        m.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        ensure!(
            K32GetProcessMemoryInfo(h, (&mut m as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), m.cb)
                != 0,
            "GetProcessMemoryInfo"
        );
        Ok((
            sec(t[2]) + sec(t[3]),
            m.WorkingSetSize as f64 / 1048576.,
            m.PrivateUsage as f64 / 1048576.,
        ))
    }
}
fn measure(a: &mut App, active: bool, log: &mut fs::File) -> Result<()> {
    a.bench = active;
    a.enable(ID, true)?;
    for _ in 0..10 {
        a.tick();
        thread::sleep(Duration::from_millis(500));
    }
    let cpus = std::thread::available_parallelism()?.get();
    let host = unsafe { GetCurrentProcess() };
    let child = a
        .running
        .get(ID)
        .ok_or_else(|| anyhow::anyhow!("plugin missing {:?}", a.errors))?
        .process
        .as_raw_handle();
    let t = Instant::now();
    let t0 = sample(host)?.0;
    let t1 = sample(child)?.0;
    let mut ws = [0., 0.];
    let mut private = 0.;
    let mut peak = 0f64;
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(500));
        a.tick();
        ensure!(a.running.contains_key(ID), "plugin failed");
        let x = sample(host)?;
        let y = sample(child)?;
        ws[0] += x.1 / 40.;
        ws[1] += y.1 / 40.;
        private += (x.2 + y.2) / 40.;
        peak = peak.max(x.1 + y.1);
    }
    let cpu0 = sample(host)?.0 - t0;
    let cpu1 = sample(child)?.0 - t1;
    let elapsed = t.elapsed().as_secs_f64();
    writeln!(log,"{} | elapsed={elapsed:.3}s cpus={cpus} cpu_seconds={cpu0:.5}+{cpu1:.5} cpu_total={:.4}% cpu_one_core={:.4}% ws_mean={:.2}+{:.2}={:.2} MiB ws_peak={peak:.2} MiB private_commit={private:.2} MiB",if active{"motion"}else{"idle"},(cpu0+cpu1)/elapsed*100./cpus as f64,(cpu0+cpu1)/elapsed*100.,ws[0],ws[1],ws[0]+ws[1])?;
    a.enable(ID, false)?;
    Ok(())
}
pub fn run(dir: PathBuf) -> Result<()> {
    let root = std::env::current_dir()?
        .join(".run")
        .join(format!("qa-{}", std::process::id()));
    fs::create_dir_all(&root)?;
    fs::create_dir_all("docs")?;
    let mut log = fs::File::create("docs/qa.txt")?;
    writeln!(
        log,
        "Tesseloft {} / Windows {} x64 / development key / test-store",
        version(),
        build()
    )?;
    let mut a = App::load(root.clone(), dir.clone())?;
    ensure!(
        a.running.is_empty() && a.entries.is_empty(),
        "clean profile"
    );
    let mut window = unsafe { Window::create(dir.clone())? };
    unsafe {
        SetWindowPos(
            window.hwnd,
            null_mut(),
            0,
            0,
            1096,
            739,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    a.refresh()?;
    wait(&mut a)?;
    ensure!(a.offer(ID).is_some(), "Catalog: {:?}", a.errors);
    snap(&mut window, &a, 0, "welcome")?;
    snap(&mut window, &a, 1, "store")?;
    writeln!(
        log,
        "PASS clean profile / signed local catalog / native window"
    )?;
    a.install(ID)?;
    wait(&mut a)?;
    ensure!(
        a.entries.contains_key(ID) && a.running.is_empty(),
        "installation {:?}",
        a.errors
    );
    a.notice.clear();
    a.set(ID, "fullscreen", json!(false))?;
    a.enable(ID, true)?;
    pump(&mut a, 270)?;
    ensure!(a.running.contains_key(ID), "start {:?}", a.errors);
    snap(&mut window, &a, 0, "home")?;
    snap(&mut window, &a, 3, "settings")?;
    snap(&mut window, &a, 3, "cursors")?;
    snap(&mut window, &a, 3, "behavior")?;
    snap(&mut window, &a, 4, "preferences")?;
    snap(&mut window, &a, 5, "diagnostics")?;
    a.profile.light = true;
    a.profile.en = true;
    snap(&mut window, &a, 1, "store-en")?;
    a.profile.light = false;
    a.profile.en = false;
    for n in 0..5 {
        a.set(ID, "pet", json!(n))?;
        if n == 3 {
            snap(&mut window, &a, 3, "semyon")?;
        }
        if n == 4 {
            snap(&mut window, &a, 3, "chipsik")?;
        }
        pump(&mut a, 460)?;
        ensure!(a.running.contains_key(ID), "overlay");
    }
    ensure!(a.errors.is_empty(), "plugin: {:?}", a.errors);
    let h = unsafe { FindWindowW(null(), w!("Tesseloft • CursorTails")) };
    ensure!(!h.is_null(), "overlay HWND missing");
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let flags = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        ensure!(ex & flags == flags, "overlay style");
        let mut r = zeroed();
        GetWindowRect(h, &mut r);
        ensure!(
            WindowFromPoint(POINT {
                x: (r.left + r.right) / 2,
                y: (r.top + r.bottom) / 2
            }) != h,
            "hit test"
        );
        writeln!(
            log,
            "PASS 5 pets / switch / click-through HWND / overlay {}x{} / window dpi={} / displays={}",
            r.right - r.left,
            r.bottom - r.top,
            GetDpiForWindow(h),
            GetSystemMetrics(SM_CMONITORS)
        )?;
    }
    a.pause(true)?;
    ensure!(a.running.is_empty(), "pause");
    a.pause(false)?;
    drop(a);
    let mut a = App::load(root.clone(), dir.clone())?;
    ensure!(
        a.running.contains_key(ID) && a.profile.plugins[ID].values["pet"] == 4,
        "restart"
    );
    writeln!(
        log,
        "PASS pause / resume / persisted settings / offline restart"
    )?;
    if std::env::var_os("VEYRA_QA_CURSORS").is_some() {
        a.set(ID, "pet_on", json!(false))?;
        a.set(ID, "cursor_on", json!(true))?;
        for n in 0..5 {
            a.set(ID, "cursor", json!(n))?;
            pump(&mut a, 210)?;
            ensure!(
                a.errors.is_empty() && root.join("cursor.dirty").exists(),
                "SetSystemCursor: {:?}",
                a.errors
            );
        }
        a.set(ID, "cursor_on", json!(false))?;
        pump(&mut a, 300)?;
        ensure!(!root.join("cursor.dirty").exists(), "restore");
        let path = std::env::current_dir()?.join("plugins/cursortails/assets/cursors/2/arrow.cur");
        a.set(ID, "custom", json!(path))?;
        a.set(ID, "cursor", json!(5))?;
        a.set(ID, "cursor_on", json!(true))?;
        pump(&mut a, 300)?;
        ensure!(
            a.errors.is_empty() && root.join("cursor.dirty").exists(),
            "custom: {:?}",
            a.errors
        );
        writeln!(
            log,
            "PASS live cursor sets 0..4 / SPI_SETCURSORS / custom .cur"
        )?;
    }
    if std::env::var_os("VEYRA_QA_CURSORS").is_some() {
        let ani = root.join("demo.ani");
        let mut header = Vec::new();
        for n in [36u32, 2, 2, 0, 0, 0, 0, 10, 1] {
            header.extend(n.to_le_bytes());
        }
        let mut list = b"fram".to_vec();
        for n in 0..2 {
            let data = fs::read(format!("plugins/cursortails/assets/cursors/{n}/arrow.cur"))?;
            list.extend(b"icon");
            list.extend((data.len() as u32).to_le_bytes());
            list.extend(data);
        }
        let mut data = b"RIFF".to_vec();
        data.extend((4 + 8 + 36 + 8 + list.len() as u32).to_le_bytes());
        data.extend(b"ACONanih");
        data.extend(36u32.to_le_bytes());
        data.extend(header);
        data.extend(b"LIST");
        data.extend((list.len() as u32).to_le_bytes());
        data.extend(list);
        fs::write(&ani, data)?;
        a.set(ID, "custom", json!(ani))?;
        pump(&mut a, 360)?;
        ensure!(
            a.errors.is_empty() && root.join("cursor.dirty").exists(),
            "ani: {:?}",
            a.errors
        );
        writeln!(log, "PASS animated .ani import (two original frames)")?;
    }
    a.running.get_mut(ID).unwrap().process.kill()?;
    pump(&mut a, 400)?;
    ensure!(
        a.running.is_empty()
            && !a.profile.plugins[ID].enabled
            && !root.join("cursor.dirty").exists(),
        "crash handling"
    );
    writeln!(
        log,
        "PASS forced child termination / disable / recovery marker cleared"
    )?;
    a.errors.clear();
    a.notice.clear();
    a.set(ID, "cursor_on", json!(false))?;
    a.set(ID, "pet_on", json!(true))?;
    a.set(ID, "pet", json!(0))?;
    a.enable(ID, true)?;
    a.dir = dir.join("update-fixture");
    a.refresh()?;
    wait(&mut a)?;
    ensure!(a.update(ID), "test update");
    let mut bad = a.catalog.clone().unwrap();
    bad.entries[0].signature = "00".repeat(64);
    ensure!(
        bad.stage(&a.dir, &root, ID, |_| {}).is_err(),
        "invalid signature"
    );
    bad.entries[0].manifest.api = 99;
    ensure!(bad.stage(&a.dir, &root, ID, |_| {}).is_err(), "API");
    let mut bytes = bad.bytes.clone();
    bytes[3] ^= 1;
    ensure!(
        catalog(KEY, &bytes, &bad.signature).is_err(),
        "tampered catalog"
    );
    let corrupt = root.join("bad");
    fs::create_dir_all(&corrupt)?;
    fs::write(corrupt.join(&bad.entries[0].url), [0u8; 128])?;
    let good = a.dir.clone();
    a.dir = corrupt;
    a.install(ID)?;
    wait(&mut a)?;
    ensure!(
        a.profile.plugins[ID].version.patch == 2
            && a.running.contains_key(ID)
            && !a.errors.is_empty(),
        "retain previous"
    );
    a.dir = good;
    a.errors.clear();
    a.install(ID)?;
    wait(&mut a)?;
    ensure!(
        a.profile.plugins[ID].version.patch == 3 && a.running.contains_key(ID),
        "update: {:?}",
        a.errors
    );
    a.rollback(ID)?;
    ensure!(
        a.profile.plugins[ID].version.patch == 2 && a.running.contains_key(ID),
        "rollback"
    );
    a.rollback(ID)?;
    a.enable(ID, false)?;
    a.notice.clear();
    snap(&mut window, &a, 2, "installed")?;
    writeln!(log,"PASS corrupt update retained old version / invalid package signature / invalid catalog signature / API mismatch / 0.6.2 -> fixture 0.6.3 -> rollback -> fixture")?;
    window.ui.release();
    FRAME.with(|f| *f.borrow_mut() = None);
    if std::env::var_os("VEYRA_QA_BENCH").is_some() {
        a.rollback(ID)?;
        a.set(ID, "pet", json!(4))?;
        writeln!(log, "Bench: Chipsik, size 100, automatic idle play on")?;
        measure(&mut a, false, &mut log)?;
        a.rollback(ID)?;
        measure(&mut a, true, &mut log)?;
    }
    a.remove(ID)?;
    ensure!(
        a.profile.plugins.is_empty() && !root.join("plugins").join(ID).exists(),
        "remove"
    );
    writeln!(log, "PASS disable / uninstall")?;
    Ok(())
}
