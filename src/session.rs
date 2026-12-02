use crate::harness::ResolvedCommand;
use anyhow::{Context, Result};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionStatus {
    Running,
    Waiting,
    Idle,
    Exited(Option<u32>),
}

impl SessionStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Running => "RUN",
            Self::Waiting => "WAIT",
            Self::Idle => "IDLE",
            Self::Exited(_) => "EXIT",
        }
    }
}

#[derive(Debug, Clone)]
pub enum PtyEvent {
    Output(String),
    Exited(String, Option<u32>),
}

pub struct PtySession {
    pub id: String,
    pub title: String,
    pub project_dir: PathBuf,
    pub dir_missing: bool,
    pub harness_id: String,
    pub preset_name: String,
    pub extra_args: Vec<String>,
    pub status: SessionStatus,
    pub parser: Arc<Mutex<vt100::Parser>>,
    master: Option<Box<dyn MasterPty + Send>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    last_output_at: Arc<Mutex<Instant>>,
    saw_bell: Arc<Mutex<bool>>,
    last_size: (u16, u16),
}

impl PtySession {
    pub fn write_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        if let Ok(mut w) = self.writer.lock() {
            w.write_all(bytes)?;
            w.flush()?;
        }
        if let Ok(mut bell) = self.saw_bell.lock() {
            *bell = false;
        }
        Ok(())
    }

    pub fn write_paste(&mut self, text: &str, bracketed: bool) -> Result<()> {
        if bracketed {
            self.write_bytes(b"\x1b[200~")?;
            self.write_bytes(text.as_bytes())?;
            self.write_bytes(b"\x1b[201~")
        } else {
            self.write_bytes(text.as_bytes())
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<()> {
        let rows = rows.max(2);
        let cols = cols.max(10);
        if self.last_size == (rows, cols) {
            return Ok(());
        }
        if let Some(master) = self.master.as_mut() {
            master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })?;
        }
        if let Ok(mut parser) = self.parser.lock() {
            parser.screen_mut().set_size(rows, cols);
        }
        self.last_size = (rows, cols);
        Ok(())
    }

    pub fn kill(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
        if !matches!(self.status, SessionStatus::Exited(_)) {
            self.status = SessionStatus::Exited(None);
        }
    }

    pub fn is_exited(&self) -> bool {
        if matches!(self.status, SessionStatus::Exited(_)) {
            return true;
        }
        self.child
            .lock()
            .ok()
            .and_then(|mut c| c.try_wait().ok().flatten())
            .is_some()
    }

    /// Best-effort Ctrl-C (SIGINT / console Ctrl-C event).
    pub fn request_interrupt(&mut self) {
        let _ = self.write_bytes(b"\x03");
    }

    /// Closes the pty master (hangup + EOF for the child).
    pub fn close_master(&mut self) {
        self.master.take();
    }

    /// Graceful stop ladder: Ctrl-C twice (TUIs often trap the first),
    /// then pty hangup, then hard kill. Worst case ~1.1s.
    pub fn shutdown_graceful(&mut self) {
        if self.is_exited() {
            return;
        }
        self.request_interrupt();
        std::thread::sleep(Duration::from_millis(150));
        if self.is_exited() {
            return;
        }
        self.request_interrupt();
        if Self::poll_exited(self, Duration::from_millis(350)) {
            return;
        }
        self.close_master();
        if Self::poll_exited(self, Duration::from_millis(500)) {
            return;
        }
        self.kill();
    }

    fn poll_exited(&self, budget: Duration) -> bool {
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            if self.is_exited() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        self.is_exited()
    }

    pub fn refresh_status(&mut self) {
        if matches!(self.status, SessionStatus::Exited(_)) {
            return;
        }
        if let Ok(mut child) = self.child.lock() {
            if let Ok(Some(exit)) = child.try_wait() {
                self.status = SessionStatus::Exited(Some(exit.exit_code()));
                return;
            }
        }
        let elapsed = self
            .last_output_at
            .lock()
            .map(|t| t.elapsed())
            .unwrap_or_else(|_| Duration::from_secs(60));
        let bel = self.saw_bell.lock().map(|b| *b).unwrap_or(false);

        self.status = if elapsed < Duration::from_secs(3) {
            SessionStatus::Running
        } else if bel || elapsed < Duration::from_secs(15) {
            SessionStatus::Waiting
        } else {
            SessionStatus::Idle
        };
    }

    pub fn bracketed_paste_enabled(&self) -> bool {
        self.parser
            .lock()
            .map(|p| p.screen().bracketed_paste())
            .unwrap_or(false)
    }

    pub fn app_cursor_enabled(&self) -> bool {
        self.parser
            .lock()
            .map(|p| p.screen().application_cursor())
            .unwrap_or(false)
    }

    pub fn scrollback_offset(&self) -> usize {
        self.parser
            .lock()
            .map(|p| p.screen().scrollback())
            .unwrap_or(0)
    }

    pub fn scroll_up(&self, lines: usize) -> usize {
        if let Ok(mut p) = self.parser.lock() {
            let cur = p.screen().scrollback();
            p.screen_mut().set_scrollback(cur.saturating_add(lines));
            p.screen().scrollback()
        } else {
            0
        }
    }

    pub fn scroll_down(&self, lines: usize) -> usize {
        if let Ok(mut p) = self.parser.lock() {
            let cur = p.screen().scrollback();
            p.screen_mut().set_scrollback(cur.saturating_sub(lines));
            p.screen().scrollback()
        } else {
            0
        }
    }

    pub fn reset_scrollback(&self) {
        if let Ok(mut p) = self.parser.lock() {
            if p.screen().scrollback() > 0 {
                p.screen_mut().set_scrollback(0);
            }
        }
    }

    /// Total retained history lines (== maximum meaningful scrollback offset).
    /// vt100 exposes no length getter, so probe the clamp under one lock.
    pub fn scrollback_max(&self) -> usize {
        if let Ok(mut p) = self.parser.lock() {
            let cur = p.screen().scrollback();
            p.screen_mut().set_scrollback(usize::MAX);
            let max = p.screen().scrollback();
            p.screen_mut().set_scrollback(cur);
            max
        } else {
            0
        }
    }

    /// Jump to an absolute history offset (0 = live tail). Clamped by vt100.
    pub fn set_scrollback(&self, rows: usize) {
        if let Ok(mut p) = self.parser.lock() {
            p.screen_mut().set_scrollback(rows);
        }
    }

    pub fn mouse_scroll_context(&self) -> (vt100::MouseProtocolMode, bool, bool) {
        self.parser
            .lock()
            .map(|p| {
                let s = p.screen();
                (
                    s.mouse_protocol_mode(),
                    s.alternate_screen(),
                    s.application_cursor(),
                )
            })
            .unwrap_or((vt100::MouseProtocolMode::None, false, false))
    }
}

pub struct SessionSpawnSpec {
    pub id: String,
    pub title: String,
    pub project_dir: PathBuf,
    pub harness_id: String,
    pub preset_name: String,
    pub resolved_cmd: ResolvedCommand,
    pub args: Vec<String>,
    pub extra_args: Vec<String>,
    pub rows: u16,
    pub cols: u16,
}

pub struct SessionPool {
    sessions: HashMap<String, PtySession>,
    order: Vec<String>,
    next_seq: usize,
    event_tx: UnboundedSender<PtyEvent>,
}

impl SessionPool {
    pub fn new(event_tx: UnboundedSender<PtyEvent>) -> Self {
        Self {
            sessions: HashMap::new(),
            order: Vec::new(),
            next_seq: 1,
            event_tx,
        }
    }

    pub fn allocate_id(&mut self, prefix: &str) -> String {
        let id = format!("{}-{}", prefix, self.next_seq);
        self.next_seq += 1;
        id
    }

    pub fn spawn_session(&mut self, spec: SessionSpawnSpec) -> Result<String> {
        let rows = spec.rows.max(4);
        let cols = spec.cols.max(20);
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("Failed to allocate PTY pair")?;

        let mut cmd = CommandBuilder::new(&spec.resolved_cmd.program);
        for arg in &spec.resolved_cmd.prefix_args {
            cmd.arg(arg);
        }
        for arg in &spec.args {
            cmd.arg(arg);
        }
        for arg in &spec.extra_args {
            cmd.arg(arg);
        }
        if spec.project_dir.is_dir() {
            cmd.cwd(&spec.project_dir);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");

        let mut reader = pair
            .master
            .try_clone_reader()
            .context("Failed to clone PTY reader")?;
        let writer = pair
            .master
            .take_writer()
            .context("Failed to acquire PTY writer")?;

        let child = pair
            .slave
            .spawn_command(cmd)
            .with_context(|| format!("Failed to spawn {}", spec.resolved_cmd.program.display()))?;
        drop(pair.slave);

        let parser = Arc::new(Mutex::new(vt100::Parser::new(rows, cols, 2000)));
        let writer_arc = Arc::new(Mutex::new(writer));
        let child_arc = Arc::new(Mutex::new(child));
        let last_output_at = Arc::new(Mutex::new(Instant::now()));
        let saw_bell = Arc::new(Mutex::new(false));

        let reader_parser = Arc::clone(&parser);
        let reader_writer = Arc::clone(&writer_arc);
        let reader_child = Arc::clone(&child_arc);
        let reader_last_out = Arc::clone(&last_output_at);
        let reader_bell = Arc::clone(&saw_bell);
        let tx = self.event_tx.clone();
        let session_id = spec.id.clone();

        std::thread::Builder::new()
            .name(format!("pty-reader-{}", session_id))
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let chunk = &buf[..n];
                            if chunk.contains(&0x07) {
                                if let Ok(mut b) = reader_bell.lock() {
                                    *b = true;
                                }
                            }
                            let cursor_pos = if let Ok(mut p) = reader_parser.lock() {
                                p.process(chunk);
                                p.screen().cursor_position()
                            } else {
                                (0, 0)
                            };
                            // ConPTY queries DSR (`ESC [ 6 n`) at startup and blocks output until replied.
                            if chunk.windows(4).any(|w| w == b"\x1b[6n") {
                                let reply = format!(
                                    "\x1b[{};{}R",
                                    cursor_pos.0.saturating_add(1),
                                    cursor_pos.1.saturating_add(1)
                                );
                                if let Ok(mut w) = reader_writer.lock() {
                                    let _ = w.write_all(reply.as_bytes());
                                    let _ = w.flush();
                                }
                            }
                            if chunk.windows(3).any(|w| w == b"\x1b[c")
                                || chunk.windows(4).any(|w| w == b"\x1b[0c")
                            {
                                if let Ok(mut w) = reader_writer.lock() {
                                    let _ = w.write_all(b"\x1b[?1;2c");
                                    let _ = w.flush();
                                }
                            }
                            if let Ok(mut t) = reader_last_out.lock() {
                                *t = Instant::now();
                            }
                            let _ = tx.send(PtyEvent::Output(session_id.clone()));
                        }
                        Err(_) => break,
                    }
                }

                let code = reader_child
                    .lock()
                    .ok()
                    .and_then(|mut c| c.try_wait().ok().flatten())
                    .map(|s| s.exit_code());
                let _ = tx.send(PtyEvent::Exited(session_id, code));
            })
            .context("Failed to spawn PTY reader thread")?;

        let dir_missing = !spec.project_dir.is_dir();
        let session = PtySession {
            id: spec.id.clone(),
            title: spec.title,
            project_dir: spec.project_dir,
            dir_missing,
            harness_id: spec.harness_id,
            preset_name: spec.preset_name,
            extra_args: spec.extra_args,
            status: SessionStatus::Running,
            parser,
            master: Some(pair.master),
            writer: writer_arc,
            child: child_arc,
            last_output_at,
            saw_bell,
            last_size: (rows, cols),
        };

        let id = spec.id;
        if !self.order.contains(&id) {
            self.order.push(id.clone());
        }
        self.sessions.insert(id.clone(), session);
        Ok(id)
    }

    pub fn get(&self, id: &str) -> Option<&PtySession> {
        self.sessions.get(id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut PtySession> {
        self.sessions.get_mut(id)
    }

    pub fn ordered_sessions(&self) -> Vec<&PtySession> {
        self.order
            .iter()
            .filter_map(|id| self.sessions.get(id))
            .collect()
    }

    pub fn write_input(&mut self, id: &str, bytes: &[u8]) -> Result<()> {
        if let Some(s) = self.sessions.get_mut(id) {
            s.write_bytes(bytes)?;
        }
        Ok(())
    }

    pub fn write_paste(&mut self, id: &str, text: &str) -> Result<()> {
        if let Some(s) = self.sessions.get_mut(id) {
            let bracketed = s.bracketed_paste_enabled();
            s.write_paste(text, bracketed)?;
        }
        Ok(())
    }

    pub fn resize_session(&mut self, id: &str, rows: u16, cols: u16) -> Result<()> {
        if let Some(s) = self.sessions.get_mut(id) {
            s.resize(rows, cols)?;
        }
        Ok(())
    }

    pub fn mark_exited(&mut self, id: &str, code: Option<u32>) {
        if let Some(s) = self.sessions.get_mut(id) {
            s.status = SessionStatus::Exited(code);
        }
    }

    /// Graceful stop (Ctrl-C, hangup, kill fallback), then remove.
    pub fn kill_session(&mut self, id: &str) {
        if let Some(s) = self.sessions.get_mut(id) {
            s.shutdown_graceful();
        }
        if let Some(mut s) = self.sessions.remove(id) {
            s.kill();
        }
        self.order.retain(|item| item != id);
    }

    /// Parallel graceful shutdown of every session (quit path): same
    /// ladder as shutdown_graceful, broadcast so N sessions cost ~1.1s.
    pub fn shutdown_all(&mut self) {
        for s in self.sessions.values_mut() {
            if !s.is_exited() {
                s.request_interrupt();
            }
        }
        std::thread::sleep(Duration::from_millis(150));
        for s in self.sessions.values_mut() {
            if !s.is_exited() {
                s.request_interrupt();
            }
        }
        Self::poll_all_exited(&self.sessions, Duration::from_millis(350));
        for s in self.sessions.values_mut() {
            if !s.is_exited() {
                s.close_master();
            }
        }
        Self::poll_all_exited(&self.sessions, Duration::from_millis(500));
        for (_, mut s) in self.sessions.drain() {
            s.kill();
        }
        self.order.clear();
    }

    fn poll_all_exited(sessions: &std::collections::HashMap<String, PtySession>, budget: Duration) {
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            if sessions.values().all(|s| s.is_exited()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Immediate hard kill of everything (tests / last resort).
    pub fn kill_all(&mut self) {
        for (_, mut s) in self.sessions.drain() {
            s.kill();
        }
        self.order.clear();
    }

    pub fn refresh_statuses(&mut self) {
        for s in self.sessions.values_mut() {
            s.refresh_status();
        }
    }

    pub fn default_shell_cmd() -> ResolvedCommand {
        #[cfg(windows)]
        {
            if let Some(pwsh) = crate::harness::resolve_executable("pwsh") {
                return pwsh;
            }
            ResolvedCommand {
                program: PathBuf::from("cmd.exe"),
                prefix_args: vec![],
                resolved_path: PathBuf::from("cmd.exe"),
            }
        }
        #[cfg(not(windows))]
        {
            if let Some(sh) = crate::harness::resolve_executable("bash") {
                return sh;
            }
            ResolvedCommand {
                program: PathBuf::from("/bin/sh"),
                prefix_args: vec![],
                resolved_path: PathBuf::from("/bin/sh"),
            }
        }
    }

    pub fn project_label(dir: &Path) -> String {
        dir.file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| dir.to_string_lossy().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    #[test]
    fn test_spawn_real_pty_and_capture_output() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut pool = SessionPool::new(tx);
        let cwd = std::env::current_dir().unwrap();

        #[cfg(windows)]
        let (resolved, args) = (
            ResolvedCommand {
                program: PathBuf::from("cmd.exe"),
                prefix_args: vec![],
                resolved_path: PathBuf::from("cmd.exe"),
            },
            vec!["/Q".to_string()],
        );
        #[cfg(not(windows))]
        let (resolved, args) = (
            ResolvedCommand {
                program: PathBuf::from("/bin/sh"),
                prefix_args: vec![],
                resolved_path: PathBuf::from("/bin/sh"),
            },
            vec![],
        );

        let sess_id = pool.allocate_id("test");
        let id = pool
            .spawn_session(SessionSpawnSpec {
                id: sess_id,
                title: "test".to_string(),
                project_dir: cwd,
                harness_id: "shell".to_string(),
                preset_name: "Default".to_string(),
                resolved_cmd: resolved,
                args,
                extra_args: vec![],
                rows: 24,
                cols: 80,
            })
            .unwrap();

        pool.write_input(&id, b"echo SPOG_PTY_OK\r\nexit\r\n")
            .unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut saw_text = false;
        while Instant::now() < deadline {
            while let Ok(evt) = rx.try_recv() {
                if let PtyEvent::Exited(eid, code) = evt {
                    pool.mark_exited(&eid, code);
                }
            }
            if let Some(session) = pool.get(&id) {
                if let Ok(parser) = session.parser.lock() {
                    if parser.screen().contents().contains("SPOG_PTY_OK") {
                        saw_text = true;
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let last_contents = pool
            .get(&id)
            .and_then(|s| s.parser.lock().ok().map(|p| p.screen().contents()))
            .unwrap_or_default();
        assert!(
            saw_text,
            "Expected PTY vt100 screen to contain SPOG_PTY_OK; got: {:?}",
            last_contents
        );
        pool.kill_all();
    }

    fn find_python() -> Option<PathBuf> {
        ["python3", "python"].into_iter().find_map(|name| {
            std::process::Command::new(name)
                .arg("--version")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|_| PathBuf::from(name))
        })
    }

    #[test]
    fn test_graceful_shutdown_delivers_interrupt_before_kill() {
        let Some(python) = find_python() else {
            eprintln!("skipping interrupt-delivery test: no python on PATH");
            return;
        };
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut pool = SessionPool::new(tx);
        let cwd = std::env::current_dir().unwrap();
        let marker = cwd.join(format!("target/spog_int_{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        // Sleeps until SIGINT, then proves delivery with a marker file.
        let script = format!(
            "import signal,sys,time\ndef h(a,b):\n open(r'{}','w').write('int')\n sys.exit(0)\nsignal.signal(signal.SIGINT,h)\ntime.sleep(20)\n",
            marker.display()
        );
        let sess_id = pool.allocate_id("test");
        let id = pool
            .spawn_session(SessionSpawnSpec {
                id: sess_id,
                title: "test".to_string(),
                project_dir: cwd,
                harness_id: "shell".to_string(),
                preset_name: "Default".to_string(),
                resolved_cmd: ResolvedCommand {
                    program: python.clone(),
                    prefix_args: vec![],
                    resolved_path: python,
                },
                args: vec!["-c".to_string(), script],
                extra_args: vec![],
                rows: 24,
                cols: 80,
            })
            .unwrap();
        // Let the interpreter install its SIGINT handler.
        std::thread::sleep(Duration::from_millis(800));
        pool.kill_session(&id);
        assert!(pool.get(&id).is_none());
        let got = std::fs::read_to_string(&marker).unwrap_or_default();
        let _ = std::fs::remove_file(&marker);
        assert_eq!(
            got, "int",
            "child never saw Ctrl-C; graceful ladder fell through to kill"
        );
    }

    #[test]
    fn test_shutdown_all_clears_pool() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut pool = SessionPool::new(tx);
        let cwd = std::env::current_dir().unwrap();
        for _ in 0..2 {
            let sess_id = pool.allocate_id("test");
            pool.spawn_session(SessionSpawnSpec {
                id: sess_id,
                title: "test".to_string(),
                project_dir: cwd.clone(),
                harness_id: "shell".to_string(),
                preset_name: "Default".to_string(),
                resolved_cmd: SessionPool::default_shell_cmd(),
                args: vec![],
                extra_args: vec![],
                rows: 24,
                cols: 80,
            })
            .unwrap();
        }
        pool.shutdown_all();
        assert!(pool.ordered_sessions().is_empty());
        pool.kill_all();
    }
}
