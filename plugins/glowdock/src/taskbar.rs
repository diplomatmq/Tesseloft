//! Journal before changing Explorer. Both processes can independently replay it.
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    mem::{size_of, zeroed},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::HWND,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
pub const JOURNAL: &str = "glowdock.taskbar";
#[derive(Serialize, Deserialize)]
struct Snapshot {
    state: u32,
    primary: usize,
    visible: Vec<usize>,
}
fn bars() -> Vec<HWND> {
    unsafe {
        let h = FindWindowW(w!("Shell_TrayWnd"), null());
        if h.is_null() {
            return vec![];
        }
        let mut v = vec![h];
        let mut last = null_mut();
        loop {
            last = FindWindowExW(null_mut(), last, w!("Shell_SecondaryTrayWnd"), null());
            if last.is_null() {
                break;
            }
            v.push(last);
        }
        v
    }
}
fn state(h: HWND, next: Option<u32>) -> u32 {
    unsafe {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: h,
            ..zeroed()
        };
        if let Some(v) = next {
            data.lParam = v as isize;
            SHAppBarMessage(ABM_SETSTATE, &mut data);
        }
        SHAppBarMessage(ABM_GETSTATE, &mut data) as u32 & 3
    }
}
pub fn restore(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let snap: Snapshot = serde_json::from_slice(&fs::read(path)?)?;
    let handles = bars();
    ensure!(
        !handles.is_empty(),
        "Ожидание Explorer для восстановления панели"
    );
    // A hide request may still be in Explorer’s queue. Always queue the matching show
    // after it, including when the visible bit has not changed yet.
    if state(handles[0], None) != snap.state {
        state(handles[0], Some(snap.state & 3));
    }
    let mut stable = 0;
    for attempt in 0..36 {
        if attempt == 0 || attempt == 6 || attempt == 18 {
            for &h in &handles {
                if snap.visible.contains(&(h as usize)) {
                    unsafe {
                        ShowWindowAsync(h, SW_SHOWNOACTIVATE);
                    }
                }
            }
        }
        let visible = handles
            .iter()
            .all(|&h| !snap.visible.contains(&(h as usize)) || unsafe { IsWindowVisible(h) } != 0);
        stable = if visible && state(handles[0], None) == snap.state {
            stable + 1
        } else {
            0
        };
        if stable >= 13 {
            if path.exists() {
                fs::remove_file(path)?;
            }
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    anyhow::bail!("Проверьте автоскрытие в параметрах Windows. Повторите восстановление.")
}
pub struct Guard {
    path: PathBuf,
    snap: Snapshot,
}
impl Guard {
    pub fn arm() -> Result<Self> {
        let path = PathBuf::from(
            std::env::var_os("VEYRA_TASKBAR")
                .ok_or_else(|| anyhow::anyhow!("Tesseloft required"))?,
        );
        let bars = bars();
        ensure!(
            !bars.is_empty(),
            "Explorer недоступен. Включён совместный режим."
        );
        let h = bars[0];
        let state0 = state(h, None);
        let snap = Snapshot {
            state: state0,
            primary: h as usize,
            visible: bars
                .iter()
                .filter(|h| unsafe { IsWindowVisible(**h) } != 0)
                .map(|h| *h as usize)
                .collect(),
        };
        let bytes = serde_json::to_vec(&snap)?;
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        let guard = Self { path, snap };
        if state0 & ABS_AUTOHIDE == 0 {
            state(h, Some(state0 | ABS_AUTOHIDE));
        }
        // Track only the tray windows we saw before requesting auto-hide.
        for b in bars {
            if guard.snap.visible.contains(&(b as usize)) {
                unsafe {
                    ShowWindowAsync(b, SW_HIDE);
                }
            }
        }
        Ok(guard)
    }
    pub fn hide_again(&self) {
        // A rebuilt Explorer or a removed journal always disarms this path.
        self.rehide(bars());
    }
    fn rehide(&self, handles: Vec<HWND>) {
        if handles.first().map(|h| *h as usize) != Some(self.snap.primary) {
            return;
        }
        for h in handles {
            if self.snap.visible.contains(&(h as usize))
                && unsafe { IsWindowVisible(h) } != 0
                && self.path.exists()
            {
                unsafe {
                    ShowWindowAsync(h, SW_HIDE);
                }
            }
        }
    }
    pub fn check(&self) -> Result<bool> {
        let b = bars();
        ensure!(
            self.path.exists() && b.first().map(|h| *h as usize) == Some(self.snap.primary),
            "Explorer перезапущен. Восстановление панели Windows."
        );
        let full = b.iter().all(|&h| unsafe { IsWindowVisible(h) } == 0);
        ensure!(
            full || state(b[0], None) & ABS_AUTOHIDE != 0,
            "Windows отклонила скрытие. Включён совместный режим."
        );
        Ok(full)
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = restore(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Use only private dummy windows, never the system tray.
    #[test]
    fn repeat_show_and_release() {
        unsafe {
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("Edge test"),
                WS_POPUP,
                -200,
                -200,
                3,
                3,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!h.is_null());
            let path =
                std::env::temp_dir().join(format!("veyra-edge-check-{}", std::process::id()));
            let file = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)
                .unwrap();
            drop(file);
            let guard = std::mem::ManuallyDrop::new(Guard {
                path: path.clone(),
                snap: Snapshot {
                    state: 0,
                    primary: h as usize,
                    visible: vec![h as usize],
                },
            });
            let pump = || {
                let mut msg = zeroed();
                while PeekMessageW(&mut msg, h, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            };
            for _ in 0..20 {
                ShowWindow(h, SW_SHOWNOACTIVATE);
                assert_ne!(IsWindowVisible(h), 0);
                guard.rehide(vec![h]);
                pump();
                assert_eq!(IsWindowVisible(h), 0);
            }
            ShowWindow(h, SW_SHOWNOACTIVATE);
            guard.rehide(vec![null_mut(), h]);
            pump();
            assert_ne!(IsWindowVisible(h), 0);
            fs::remove_file(path).unwrap();
            guard.rehide(vec![h]);
            pump();
            assert_ne!(IsWindowVisible(h), 0);
            DestroyWindow(h);
            drop(std::mem::ManuallyDrop::into_inner(guard));
        }
    }
}
