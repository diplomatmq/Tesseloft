use anyhow::{bail, ensure, Result};
use std::{
    io::BufReader,
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant},
};
use veyra_sdk::*;
pub struct Running {
    pub process: Child,
    tx: SyncSender<Request>,
    rx: Receiver<Event>,
    last: Instant,
    pub cursors: bool,
    pub edits: Vec<(String, serde_json::Value)>,
}
impl Running {
    pub fn start(dir: &Path, m: &Manifest, values: Values, bench: bool) -> Result<Self> {
        let mut c = if builtin(m) {
            let mut c = Command::new(std::env::current_exe()?);
            c.arg("--veyra-module")
                .arg(&m.id)
                .arg(m.version.to_string());
            c
        } else {
            Command::new(dir.join("plugin.exe"))
        };
        c.current_dir(dir)
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        c.env_remove("VEYRA_SIGNING_KEY")
            .env_remove("VEYRA_MOTION_BENCH");
        if let Some(root) = dir.ancestors().nth(3) {
            if m.id == "glowdock" {
                c.env("VEYRA_TASKBAR", root.join(glowdock::taskbar::JOURNAL));
            }
            c.env("VEYRA_DIRTY", root.join("cursor.dirty"));
        }
        if bench {
            c.env("VEYRA_MOTION_BENCH", "1");
        }
        let mut process = c.spawn()?;
        let mut input = process.stdin.take().unwrap();
        let mut reader = BufReader::new(process.stdout.take().unwrap());
        let (tx, requests) = mpsc::sync_channel::<Request>(32);
        let (events, rx) = mpsc::sync_channel::<Event>(64);
        std::thread::spawn(move || {
            let mut ping = Instant::now();
            loop {
                let msg = if ping.elapsed() >= Duration::from_secs(2) {
                    ping = Instant::now();
                    Request::Ping
                } else {
                    match requests
                        .recv_timeout(Duration::from_secs(2).saturating_sub(ping.elapsed()))
                    {
                        Ok(m) => m,
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(_) => break,
                    }
                };
                if send(&mut input, &msg).is_err() || matches!(msg, Request::Stop) {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            while let Ok(msg) = receive(&mut reader) {
                if events.send(msg).is_err() {
                    break;
                }
            }
        });
        let s = Self {
            process,
            tx,
            rx,
            last: Instant::now(),
            cursors: m.changes_cursors,
            edits: vec![],
        };
        s.send(Request::Init { api: API, values })?;
        match s.rx.recv_timeout(Duration::from_secs(5))? {
            Event::Ready { api, id, version } => ensure!(
                api == API && id == m.id && version == m.version,
                "IPC mismatch"
            ),
            Event::Error { message } => bail!("{message}"),
            _ => bail!("No ready message"),
        }
        Ok(s)
    }
    pub fn send(&self, msg: Request) -> Result<()> {
        self.tx.try_send(msg)?;
        Ok(())
    }
    pub fn tick(&mut self) -> Result<Option<String>> {
        if let Some(code) = self.process.try_wait()? {
            bail!("Plugin exited: {code}");
        }
        let mut warning = None;
        for _ in 0..64 {
            let Ok(e) = self.rx.try_recv() else { break };
            match e {
                Event::Edit { key, value } => self.edits.push((key, value)),
                Event::Pong => self.last = Instant::now(),
                Event::Error { message } => warning = Some(message),
                _ => (),
            }
        }
        ensure!(
            self.last.elapsed() < Duration::from_secs(8),
            "Plugin timed out"
        );

        Ok(warning)
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.send(Request::Stop);
        for _ in 0..50 {
            if let Ok(Some(_)) = self.process.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
