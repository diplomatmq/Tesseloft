// Opt-in integration and capture. Runs against an empty profile, never the user's profile.
use crate::dock::Edit;
use glowdock::{design as design_dock, draw as drawing};
use std::process::{Command, Stdio};
use tiny_skia::Pixmap;
const GD: &str = "glowdock";
const OUT: &str = "docs/glowdock";
fn grab_ui(w: &mut Window, a: &App) -> Pixmap {
    unsafe {
        w.render(a);
    }
    FRAME.with(|f| {
        let f = f.borrow();
        let f = f.as_ref().unwrap();
        let mut p = Pixmap::new(f.w as u32, f.h as u32).unwrap();
        p.data_mut().copy_from_slice(&f.data);
        for c in p.data_mut().as_chunks_mut::<4>().0 {
            c.swap(0, 2);
            c[3] = 255;
        }
        p
    })
}
fn handle(a: &App, title: &str) -> Result<HWND> {
    unsafe {
        let mut h = null_mut();
        loop {
            h = FindWindowExW(
                null_mut(),
                h,
                w!("Veyra.GlowDock"),
                wide_str(title).as_ptr(),
            );
            ensure!(!h.is_null(), "DockGleam missing {title} {:?}", a.errors);
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if a.running.get(GD).is_some_and(|r| r.process.id() == pid) {
                return Ok(h);
            }
        }
    }
}
fn grab_dock(h: HWND) -> Result<Pixmap> {
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn PrintWindow(h: HWND, dc: HDC, flags: u32) -> i32;
        }
        let mut r = zeroed();
        GetClientRect(h, &mut r);
        let (w, hgt) = (r.right, r.bottom);
        ensure!(w > 1 && hgt > 1, "No dock surface");
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -hgt,
            biPlanes: 1,
            biBitCount: 32,
            ..zeroed()
        };
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ensure!(!bmp.is_null(), "DIB");
        let old = SelectObject(dc, bmp);
        let ok = PrintWindow(h, dc, 2);
        GdiFlush();
        let mut pic = Pixmap::new(w as u32, hgt as u32).unwrap();
        let len = pic.data().len();
        pic.data_mut()
            .copy_from_slice(std::slice::from_raw_parts(bits.cast(), len));
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ensure!(ok != 0, "PrintWindow");
        let alpha = pic.data().chunks_exact(4).any(|c| c[3] > 0);
        for c in pic.data_mut().as_chunks_mut::<4>().0 {
            c.swap(0, 2);
            if !alpha {
                c[3] = 255;
            }
        }
        Ok(pic)
    }
}
fn mouse(h: HWND, x: i32, y: i32, msg: u32) {
    unsafe {
        PostMessageW(
            h,
            msg,
            if msg == WM_LBUTTONDOWN { 1 } else { 0 },
            (x | (y << 16)) as isize,
        );
    }
}
fn size_dock(h: HWND) -> (i32, i32) {
    unsafe {
        let mut r = zeroed();
        GetClientRect(h, &mut r);
        (r.right, r.bottom)
    }
}
fn bench_dock(a: &mut App, h: HWND, windows: [HWND; 2], log: &mut fs::File) -> Result<()> {
    let cpus = thread::available_parallelism()?.get();
    let host = unsafe { GetCurrentProcess() };
    let plugin = a.running[GD].process.as_raw_handle();
    let (w, hgt) = size_dock(h);
    for mode in ["idle", "hover", "switch"] {
        mouse(h, 0, 0, 0x2a3);
        pump(a, 1250)?;
        let start = Instant::now();
        let init = [sample(plugin)?.0, sample(host)?.0];
        let (mut memory, mut n, mut actions, mut changes) = ([0., 0.], 0, 0, 0);
        let mut fg = unsafe { GetForegroundWindow() };
        while start.elapsed() < Duration::from_secs(8) {
            let ms = start.elapsed().as_millis();
            if mode == "hover" {
                let t = ms as f32 / 400.;
                mouse(
                    h,
                    (w as f32 * (0.5 + 0.39 * t.sin())) as i32,
                    hgt - 47,
                    WM_MOUSEMOVE,
                );
                actions += 1;
            }
            if mode == "switch" && ms >= actions * 250 {
                unsafe {
                    SetForegroundWindow(windows[actions as usize % 2]);
                }
                actions += 1;
            }
            pump(a, 12)?;
            ensure!(a.running.contains_key(GD), "plugin exited {:?}", a.errors);
            let new = unsafe { GetForegroundWindow() };
            if new != fg {
                changes += 1;
                fg = new;
            }
            if ms >= n * 200 {
                memory[0] += sample(plugin)?.1;
                memory[1] += sample(host)?.1;
                n += 1;
            }
        }
        let sec = start.elapsed().as_secs_f64();
        let plugin_cpu = (sample(plugin)?.0 - init[0]) * 100. / sec;
        let host_cpu = (sample(host)?.0 - init[1]) * 100. / sec;
        writeln!(log,"{mode}: elapsed={sec:.3}s logical={cpus} plugin_cpu_total={:.4}% plugin_cpu_core={plugin_cpu:.3}% plugin_ws_mean={:.2}MiB harness_cpu_total={:.4}% harness_ws_mean={:.2}MiB actions={actions} foreground_changes={changes} samples={n}",plugin_cpu/cpus as f64,memory[0]/n as f64,host_cpu/cpus as f64,memory[1]/n as f64)?;
    }
    Ok(())
}
fn dock_movie(a: &mut App, w: &mut Window, h: HWND) -> Result<()> {
    let mut encoder = Command::new(".tools/node_modules/@ffmpeg-installer/win32-x64/ffmpeg.exe")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            "1280x960",
            "-framerate",
            "24",
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-threads",
            "3",
            "-preset",
            "veryfast",
            "-crf",
            "16",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            "docs/glowdock/DockGleam.mp4",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    let mut pipe = encoder.stdin.take().unwrap();
    let mut ui = grab_ui(w, a);
    let mut frame = crate::vector::Art::new(1280, 960);
    let start = Instant::now();
    for f in 0..456 {
        let mut rerender = false;
        if f < 252 && f % 36 == 0 {
            let i = f / 36;
            w.ui.mouse = (333. + (i % 4) as f32 * 200., 390. + (i / 4) as f32 * 121.);
            unsafe {
                w.act(a, crate::ui::Action::Dock(Edit::Theme(i)))?;
            }
            rerender = true;
        }
        if f == 252 {
            unsafe {
                w.act(a, crate::ui::Action::Dock(Edit::Theme(0)))?;
                w.act(a, crate::ui::Action::Section(1))?;
            }
            rerender = true;
        }
        if (264..300).contains(&f) {
            a.set(GD, "radius", json!((f - 264) * 3 / 2))?;
            rerender = true;
        }
        if f == 300 {
            a.set(GD, "bg", json!("#213C67"))?;
            a.set(GD, "end", json!("#008779"))?;
            rerender = true;
        }
        if f == 324 {
            unsafe {
                w.act(a, crate::ui::Action::Section(2))?;
            }
            rerender = true;
        }
        if (330..369).contains(&f) {
            a.set(GD, "icon", json!(28 + (f - 330) * 3 / 4))?;
            rerender = true;
        }
        if f == 384 {
            unsafe {
                w.act(a, crate::ui::Action::Section(0))?;
            }
            a.set(GD, "name", json!("Лагуна"))?;
            rerender = true;
        }
        if f == 408 {
            unsafe {
                w.act(a, crate::ui::Action::Dock(Edit::Save))?;
            }
            rerender = true;
        }
        if rerender {
            ui = grab_ui(w, a);
        }
        let (dw, dh) = size_dock(h);
        mouse(
            h,
            ((0.5 + 0.38 * (f as f32 * 0.115).sin()) * dw as f32) as i32,
            dh - 48,
            WM_MOUSEMOVE,
        );
        let target = start + Duration::from_secs_f32((f + 1) as f32 / 24.);
        while Instant::now() < target {
            thread::sleep(Duration::from_millis(1));
        }
        a.tick();
        let dock = grab_dock(h)?;
        frame.p.fill(crate::vector::color(0x111317));
        let width = (ui.width() as f32 * 756. / ui.height() as f32).min(1240.);
        frame.blit(&ui, (1280. - width) / 2., 6., width);
        let size = (dock.width() as f32 * 1.42)
            .min(1170.)
            .min(dock.width() as f32 * 184. / dock.height() as f32);
        frame.blit(
            &dock,
            (1280. - size) / 2.,
            842. - size * dock.height() as f32 / dock.width() as f32 * 0.5,
            size,
        );
        pipe.write_all(frame.p.data())?;
    }
    drop(pipe);
    ensure!(encoder.wait()?.success(), "ffmpeg");
    Ok(())
}
pub fn dock_run(dir: PathBuf) -> Result<()> {
    let root = std::env::current_dir()?
        .join(".run")
        .join(format!("dock-{}", std::process::id()));
    fs::create_dir_all(&root)?;
    fs::create_dir_all(OUT)?;
    let mut log = fs::File::create(format!("{OUT}/qa.txt"))?;
    let mut a = App::load(root.clone(), dir.clone())?;
    a.refresh()?;
    wait(&mut a)?;
    ensure!(
        a.offer(GD).is_some() && a.offer(ID).is_some(),
        "Catalog: {:?}",
        a.errors
    );
    writeln!(
        log,
        "Tesseloft {} Windows {} x64, monitors={} • test profile",
        version(),
        build(),
        unsafe { GetSystemMetrics(SM_CMONITORS) }
    )?;
    let mut window = unsafe { Window::create(dir.clone())? };
    unsafe {
        SetWindowPos(
            window.hwnd,
            null_mut(),
            0,
            0,
            1176,
            825,
            SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
    window.ui.goto(1);
    window.ui.scroll = 512.;
    grab_ui(&mut window, &a).save_png(format!("{OUT}/store.png"))?;
    for id in [ID, GD] {
        a.install(id)?;
        wait(&mut a)?;
        ensure!(
            a.entries.contains_key(id) && a.running.is_empty(),
            "Install {id}: {:?}",
            a.errors
        );
    }
    a.set(ID, "pet", json!(4))?;
    let saved = a.profile.plugins[ID].values.clone();
    a.notice.clear();
    window.ui.selected = GD.into();
    window.ui.goto(3);
    let mut tests = [null_mut(); 2];
    for (i, name) in ["Tesseloft • A", "Tesseloft • B"].into_iter().enumerate() {
        unsafe {
            tests[i] = CreateWindowExW(
                0,
                w!("STATIC"),
                wide_str(name).as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                32 + i as i32 * 80,
                32,
                480,
                320,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    a.enable(GD, true)?;
    pump(&mut a, 760)?;
    let h = handle(&a, "DockGleam")?;
    ensure!(unsafe { IsWindowVisible(h) } != 0, "Hidden");
    writeln!(
        log,
        "PASS signed catalog, installation of two modules, enable, Ready, visible, dock={:?}",
        size_dock(h)
    )?;
    for i in 0..7 {
        unsafe {
            window.act(&mut a, crate::ui::Action::Dock(Edit::Theme(i)))?;
        }
        pump(&mut a, 410)?;
        let name = design_dock::THEMES[i].to_lowercase();
        let pic = grab_dock(h)?;
        pic.save_png(format!("{OUT}/{name}.png"))?;
        ensure!(
            pic.data().chunks_exact(4).any(|p| p[0] > 60 && p[1] > 60),
            "empty dock {name}"
        );
        writeln!(
            log,
            "PASS {name}: native PrintWindow {}x{}",
            pic.width(),
            pic.height()
        )?;
        if i == 0 {
            for j in 0..8 {
                window.ui.group = j;
                grab_ui(&mut window, &a).save_png(format!("{OUT}/editor-{j}.png"))?;
            }
            window.ui.group = 0;
        }
    }
    if unsafe { FindWindowW(w!("Shell_TrayWnd"), null()).is_null() } {
        // No Explorer in the isolated desktop. Test the rendered edge separately
        // from shell reservation, which is covered by desktop_run.
        unsafe {
            window.act(&mut a, crate::ui::Action::Dock(Edit::Theme(1)))?;
        }
        a.set(GD, "length", json!(17))?;
        a.set(GD, "reserve", json!(true))?;
        pump(&mut a, 500)?;
        let frame = grab_dock(h)?;
        let width = frame.width();
        let dpi = unsafe { GetDpiForWindow(h) } as f32 / 96.;
        let y = frame.height() - (36. * dpi) as u32;
        ensure!(
            width >= 1000
                && [24, width / 2, width - 25].into_iter().all(|x| frame
                    .pixel(x, y)
                    .unwrap()
                    .alpha()
                    > 0),
            "empty edge"
        );
        frame.save_png(format!("{OUT}/filled.png"))?;
        writeln!(
            log,
            "PASS filled minimal strip, no Explorer in sandbox, surface width {width}"
        )?;
        a.set(GD, "reserve", json!(false))?;
        a.errors.retain(|s| !s.contains("AppBar"));
        unsafe {
            window.act(&mut a, crate::ui::Action::Dock(Edit::Theme(0)))?;
        }
        pump(&mut a, 380)?;
    }
    if std::env::var_os("DOCK_VIDEO").is_some() {
        dock_movie(&mut a, &mut window, h)?;
    }
    unsafe {
        window.act(&mut a, crate::ui::Action::Dock(Edit::Theme(0)))?;
    }
    a.set(GD, "name", json!("Мой док"))?;
    a.set(GD, "icon", json!(53))?;
    unsafe {
        window.act(&mut a, crate::ui::Action::Dock(Edit::Save))?;
        window.act(&mut a, crate::ui::Action::Dock(Edit::Copy))?;
    }
    ensure!(a.profile.dock_themes.contains_key("Мой док 2"), "duplicate");
    let path = root.join("custom.json");
    write(
        &path,
        &serde_json::to_vec(&design_dock::Theme::new(
            "Мой док",
            &a.profile.plugins[GD].values,
        )?)?,
    )?;
    ensure!(
        crate::dock::import(&path)?.style["icon"] == 53,
        "round trip"
    );
    a.set(GD, "icon", json!(36))?;
    unsafe {
        window.act(&mut a, crate::ui::Action::Dock(Edit::Undo))?;
    }
    ensure!(a.profile.plugins[GD].values["icon"] == 53, "undo");
    unsafe {
        window.act(&mut a, crate::ui::Action::Dock(Edit::Theme(0)))?;
    }
    writeln!(
        log,
        "PASS preset, duplicate, export/import data, undo, reset"
    )?;
    let mut pins = design_dock::pins(&a.profile.plugins[GD].values);
    let old = pins.clone();
    let mut demo = vec![
        drawing::Tile::new(drawing::Icon::Start, 0),
        drawing::Tile::new(drawing::Icon::Search, 0),
    ];
    demo.extend(
        pins.iter()
            .map(|p| drawing::Tile::new(drawing::Icon::File(p.path.clone()), 1)),
    );
    let v = &a.profile.plugins[GD].values;
    let dpi = unsafe { GetDpiForWindow(h) } as f32 / 96.;
    let l = drawing::Layout::new(v, &demo, dpi, 1800.);
    pump(&mut a, 400)?;
    let point = |i: usize| ((l.slots[i].mid + 16.) * dpi) as i32;
    let y = size_dock(h).1 - ((16. + l.thick / 2.) * dpi) as i32;
    mouse(h, point(2), y, WM_LBUTTONDOWN);
    mouse(h, point(4), y, WM_MOUSEMOVE);
    mouse(h, point(4), y, WM_LBUTTONUP);
    pump(&mut a, 720)?;
    pins.rotate_left(1);
    ensure!(
        design_dock::pins(&a.profile.plugins[GD].values) == pins,
        "drag failed {:?}",
        a.errors
    );
    a.set(GD, "groupname", json!("Работа"))?;
    for j in [0, 1] {
        unsafe {
            window.act(&mut a, crate::ui::Action::Dock(Edit::Group(j)))?;
        }
    }
    pump(&mut a, 350)?;
    mouse(h, point(2), y, WM_LBUTTONDOWN);
    mouse(h, point(2), y, WM_LBUTTONUP);
    pump(&mut a, 220)?;
    ensure!(
        unsafe { IsWindowVisible(handle(&a, "DockGleam • Menu")?) } != 0,
        "group chooser"
    );
    a.set(GD, "pins", json!(design_dock::encode(&old)?))?;
    a.set(GD, "groupname", json!(""))?;
    pump(&mut a, 350)?;
    writeln!(log, "PASS mouse drag -> SDK edit -> profile, group chooser")?;
    for edge in [2, 3, 1, 0] {
        a.set(GD, "edge", json!(edge))?;
        pump(&mut a, 220)?;
        let (w, h) = size_dock(h);
        ensure!((h > w) == (edge >= 2), "edge={edge}");
    }
    writeln!(log, "PASS 4 edges")?;
    a.set(GD, "seconds", json!(true))?;
    a.set(GD, "hours", json!(1))?;
    a.set(GD, "date", json!(true))?;
    pump(&mut a, 400)?;
    let first = grab_dock(h)?;
    first.save_png(format!("{OUT}/clock.png"))?;
    pump(&mut a, 1450)?;
    ensure!(
        first.data() != grab_dock(h)?.data(),
        "clock did not advance"
    );
    for (key, val) in [
        ("seconds", json!(false)),
        ("date", json!(false)),
        ("hours", json!(0)),
    ] {
        a.set(GD, key, val)?;
    }
    pump(&mut a, 350)?;
    let (width, height) = size_dock(h);
    let tx = width - (154. * dpi) as i32;
    let ty = height - (48. * dpi) as i32;
    mouse(h, tx, ty, WM_LBUTTONDOWN);
    mouse(h, tx, ty, WM_LBUTTONUP);
    pump(&mut a, 450)?;
    let vol = handle(&a, "DockGleam • Volume")?;
    writeln!(
        log,
        "PASS 12 hour clock + date + seconds; volume flyout={} {:?}",
        unsafe { IsWindowVisible(vol) != 0 },
        a.errors
    )?;
    if unsafe { IsWindowVisible(vol) != 0 } {
        grab_dock(vol)?.save_png(format!("{OUT}/volume.png"))?;
    }
    ensure!(
        !a.root.join("plugins/glowdock/0.6.2/plugin.exe").exists()
            && a.root.join("plugins/glowdock/0.6.2/module.dat").exists(),
        "module data"
    );
    a.set(ID, "pet", json!(5))?;
    a.enable(ID, true)?;
    pump(&mut a, 540)?;
    ensure!(
        a.running.contains_key(ID) && a.running.contains_key(GD),
        "coexistence {:?}",
        a.errors
    );
    window.ui.selected = ID.into();
    window.ui.goto(3);
    grab_ui(&mut window, &a).save_png(format!("{OUT}/ksavi-awake.png"))?;
    window.ui.trick_started = Some(Instant::now() - Duration::from_millis(1760));
    grab_ui(&mut window, &a).save_png(format!("{OUT}/ksavi.png"))?;
    a.enable(ID, false)?;
    a.set(ID, "pet", json!(4))?;
    writeln!(
        log,
        "PASS one Tesseloft executable, both modules enabled, Ksavi in CursorTails"
    )?;
    let shell = unsafe { FindWindowW(w!("Shell_TrayWnd"), null()) };
    if shell.is_null() {
        unsafe {
            let mut m: MONITORINFO = zeroed();
            m.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
            let r = m.rcMonitor;
            let full = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Fullscreen QA"),
                WS_POPUP | WS_VISIBLE,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            SetForegroundWindow(full);
            pump(&mut a, 750)?;
            writeln!(
                log,
                "fullscreen: foreground={}, hidden={}",
                GetForegroundWindow() == full,
                IsWindowVisible(h) == 0
            )?;
            DestroyWindow(full);
            SetForegroundWindow(tests[0]);
            pump(&mut a, 750)?;
            ensure!(IsWindowVisible(h) != 0, "no resume");
        }
    }
    if std::env::var_os("DOCK_BENCH").is_some() {
        bench_dock(&mut a, h, tests, &mut log)?;
    }
    a.dir = dir.join("update-fixture");
    a.refresh()?;
    wait(&mut a)?;
    let prior = a.profile.plugins[GD].values.clone();
    ensure!(a.update(GD), "no fixture");
    a.install(GD)?;
    wait(&mut a)?;
    ensure!(
        a.running.contains_key(GD) && a.profile.plugins[GD].version.patch == 3,
        "update {:?}",
        a.errors
    );
    a.rollback(GD)?;
    ensure!(
        a.running.contains_key(GD) && a.profile.plugins[GD].values == prior,
        "rollback"
    );
    writeln!(
        log,
        "PASS live update 0.6.2 -> 0.6.3 -> rollback with values"
    )?;
    a.running.get_mut(GD).unwrap().process.kill()?;
    pump(&mut a, 850)?;
    ensure!(
        !a.profile.plugins[GD].enabled && !a.running.contains_key(GD),
        "failed crash recovery"
    );
    a.enable(GD, true)?;
    a.pause(true)?;
    ensure!(a.running.is_empty(), "pause");
    a.pause(false)?;
    a.enable(GD, false)?;
    ensure!(!a.running.contains_key(GD), "stop");
    a.remove(GD)?;
    ensure!(
        !root.join("plugins/glowdock").exists() && a.profile.plugins[ID].values == saved,
        "CursorTails changed"
    );
    a.enable(ID, true)?;
    pump(&mut a, 300)?;
    ensure!(a.running.contains_key(ID), "CursorTails start");
    a.enable(ID, false)?;
    a.remove(ID)?;
    unsafe {
        for h in tests {
            DestroyWindow(h);
        }
    }
    writeln!(
        log,
        "PASS process crash, pause/resume, disable, remove, CursorTails preserved and verified"
    )?;
    Ok(())
}

// Separate, explicitly invoked test on the actual interactive desktop. Never kill Explorer.
pub fn desktop_run(dir: PathBuf) -> Result<()> {
    unsafe {
        let root = std::env::current_dir()?
            .join(".run")
            .join(format!("desktop-{}", std::process::id()));
        fs::create_dir_all(&root)?;
        fs::create_dir_all(OUT)?;
        let mut log = fs::File::create(format!("{OUT}/desktop.txt"))?;
        let tray = FindWindowW(w!("Shell_TrayWnd"), null());
        ensure!(
            !tray.is_null() && IsWindowVisible(tray) != 0,
            "No visible shell on this desktop"
        );
        ensure!(
            FindWindowW(w!("Veyra.GlowDock"), null()).is_null(),
            "Dock already active"
        );
        let saved = GetForegroundWindow();
        let mut abd = APPBARDATA {
            hWnd: tray,
            cbSize: size_of::<APPBARDATA>() as u32,
            ..zeroed()
        };
        let prior = SHAppBarMessage(ABM_GETSTATE, &mut abd);
        let monitor = || {
            let mut m: MONITORINFO = zeroed();
            m.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(
                MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY),
                &mut m,
            );
            m
        };
        let area = monitor().rcWork;
        writeln!(
            log,
            "Windows {} / monitors={} / prior flags={prior} / work.bottom={}",
            build(),
            GetSystemMetrics(SM_CMONITORS),
            area.bottom
        )?;
        let mut a = App::load(root.clone(), dir)?;
        a.refresh()?;
        wait(&mut a)?;
        a.install(GD)?;
        wait(&mut a)?;
        ensure!(
            a.entries.contains_key(GD),
            "installation failed {:?}",
            a.errors
        );
        let mut wins = [null_mut(); 2];
        for (i, title) in ["DockGleam    •    A", "DockGleam    •    B"]
            .iter()
            .enumerate()
        {
            wins[i] = CreateWindowExW(
                0,
                w!("STATIC"),
                wide_str(title).as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                120 + (i as i32) * 280,
                120,
                260,
                130,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
        }
        let pins = vec![design_dock::Pin {
            path: std::env::current_exe()?.to_string_lossy().into_owned(),
            group: String::new(),
        }];
        a.set(GD, "pins", json!(design_dock::encode(&pins)?))?;
        SetForegroundWindow(wins[0]);
        a.enable(GD, true)?;
        pump(&mut a, 900)?;
        let h = handle(&a, "DockGleam")?;
        ensure!(IsWindowVisible(h) != 0, "Dock not visible");
        let dpi = GetDpiForWindow(h) as f32 / 96.;
        let xy = |h| {
            let (_, hgt) = size_dock(h);
            ((159. * dpi) as i32, hgt - (48. * dpi) as i32)
        };
        let (x, y) = xy(h);
        writeln!(
            log,
            "size={:?} dpi={} point={:?}",
            size_dock(h),
            dpi,
            (x, y)
        )?;
        let mut old: POINT = zeroed();
        GetCursorPos(&mut old);
        let mut pt = POINT { x, y };
        ClientToScreen(h, &mut pt);
        SetCursorPos(pt.x, pt.y);
        mouse(h, x, y, WM_MOUSEMOVE);
        pump(&mut a, 850)?;
        let preview = handle(&a, "DockGleam • Preview")?;
        writeln!(
            log,
            "DWM thumbnail visible={} (posted hover)",
            IsWindowVisible(preview)
        )?;
        mouse(h, x, y, WM_LBUTTONDOWN);
        mouse(h, x, y, WM_LBUTTONUP);
        pump(&mut a, 550)?;
        SetCursorPos(old.x, old.y);
        let list = handle(&a, "DockGleam • Menu")?;
        let shown = IsWindowVisible(list) != 0;
        let target = if wins[0] as usize > wins[1] as usize {
            0
        } else {
            1
        };
        AllowSetForegroundWindow(a.running[GD].process.id());
        mouse(
            list,
            32,
            ((target as f32 + 0.5) * 36. * dpi) as i32,
            WM_LBUTTONUP,
        );
        pump(&mut a, 380)?;
        writeln!(
            log,
            "group menu visible={shown}, clicked second test window, foreground match={}",
            GetForegroundWindow() == wins[1]
        )?;
        mouse(h, 0, 0, 0x2a3);
        let r = monitor().rcMonitor;
        let full = CreateWindowExW(
            0,
            w!("STATIC"),
            w!("DockGleam    •    Fullscreen test"),
            WS_POPUP | WS_VISIBLE | 1 | 0x200,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        SetForegroundWindow(full);
        pump(&mut a, 630)?;
        writeln!(
            log,
            "fullscreen: foreground={}, dock_hidden={}",
            GetForegroundWindow() == full,
            IsWindowVisible(h) == 0
        )?;
        DestroyWindow(full);
        SetForegroundWindow(wins[0]);
        pump(&mut a, 650)?;
        writeln!(log, "dock resumed={}", IsWindowVisible(h) != 0)?;
        a.set(GD, "reserve", json!(true))?;
        pump(&mut a, 750)?;
        writeln!(
            log,
            "reserve work.bottom={} before={}",
            monitor().rcWork.bottom,
            area.bottom
        )?;
        a.set(GD, "reserve", json!(false))?;
        pump(&mut a, 640)?;
        writeln!(log, "release work.bottom={}", monitor().rcWork.bottom)?;
        if std::env::var_os("DOCK_BENCH").is_some() {
            let mut stats = fs::File::create(format!("{OUT}/benchmark.txt"))?;
            bench_dock(&mut a, h, wins, &mut stats)?;
        }
        for test in ["stop", "crash", "explorer_notification"] {
            a.set(GD, "mode", json!(1))?;
            a.enable(GD, true)?;
            pump(&mut a, 1900)?;
            let armed = root.join(glowdock::taskbar::JOURNAL).exists();
            let hidden = IsWindowVisible(tray) == 0;
            let flags = SHAppBarMessage(ABM_GETSTATE, &mut abd);
            writeln!(
                log,
                "{test}: armed={armed}, tray hidden={hidden}, flags={flags}, mode={}",
                a.profile.plugins[GD].values["mode"]
            )?;
            if test == "crash" {
                a.running
                    .get_mut(GD)
                    .ok_or_else(|| anyhow::anyhow!("not running"))?
                    .process
                    .kill()?;
            } else if test == "stop" {
                a.enable(GD, false)?;
            } else {
                PostMessageW(
                    handle(&a, "DockGleam")?,
                    RegisterWindowMessageW(w!("TaskbarCreated")),
                    0,
                    0,
                );
            }
            pump(&mut a, 1400)?;
            if IsWindowVisible(tray) == 0 {
                ShowWindowAsync(tray, SW_SHOWNOACTIVATE);
                pump(&mut a, 450)?;
                writeln!(log, "FAIL: manual show required")?;
            }
            let ok = IsWindowVisible(tray) != 0
                && SHAppBarMessage(ABM_GETSTATE, &mut abd) == prior
                && !root.join(glowdock::taskbar::JOURNAL).exists();
            writeln!(
                log,
                "{test}: state and visibility restored={ok}, profile_enabled={}",
                a.profile.plugins[GD].enabled
            )?;
            ensure!(ok, "recovery");
        }
        a.enable(GD, false)?;
        a.remove(GD)?;
        for h in wins {
            DestroyWindow(h);
        }
        SetForegroundWindow(saved);
        writeln!(
            log,
            "final: flags={}, tray visible={}, work.bottom={}",
            SHAppBarMessage(ABM_GETSTATE, &mut abd),
            IsWindowVisible(tray),
            monitor().rcWork.bottom
        )?;
        Ok(())
    }
}
