//! Cross-platform `llama-server` process supervision, ANSI-stripped log streaming,
//! OS-level process-tree cleanup (Win32 Job Object / Unix PGID + Linux PR_SET_PDEATHSIG),
//! and `/health` polling via `ureq`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

pub const MAX_LOG_LINES: usize = 5_000;
const DEFAULT_STOP_WAIT_MS: u64 = 3_000;
const DEFAULT_HEALTH_TIMEOUT_SECS: u64 = 180;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum RunnerEvent {
    StateChanged(ServerState),
    LogLine(String),
    Pid(u32),
    HealthReady(String),
    HealthTimeout,
    Exited(Option<i32>),
}

/// Launch specification passed to [`LlamaServerRunner::start`].
#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub argv: Vec<String>,
    pub working_dir: Option<PathBuf>,
    pub health_url: Option<String>,
    pub web_url: Option<String>,
    pub health_timeout: Duration,
}

impl LaunchRequest {
    pub fn new(argv: Vec<String>) -> Self {
        Self {
            argv,
            working_dir: None,
            health_url: None,
            web_url: None,
            health_timeout: Duration::from_secs(DEFAULT_HEALTH_TIMEOUT_SECS),
        }
    }
}

struct ActiveProcess {
    pid: u32,
    child: Arc<Mutex<Option<Child>>>,
    stopping: Arc<AtomicBool>,
    cancel_health: Arc<AtomicBool>,
    #[cfg(windows)]
    _job: Option<WindowsJob>,
}

/// Manages a single `llama-server` child process and streams its lifecycle events.
pub struct LlamaServerRunner {
    state: Arc<Mutex<ServerState>>,
    logs: Arc<Mutex<VecDeque<String>>>,
    active: Option<ActiveProcess>,
    tx: mpsc::Sender<RunnerEvent>,
    rx: mpsc::Receiver<RunnerEvent>,
}

impl Default for LlamaServerRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl LlamaServerRunner {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            state: Arc::new(Mutex::new(ServerState::Stopped)),
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(256))),
            active: None,
            tx,
            rx,
        }
    }

    pub fn state(&self) -> ServerState {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or(ServerState::Stopped)
    }

    pub fn pid(&self) -> Option<u32> {
        self.active.as_ref().map(|a| a.pid)
    }

    pub fn is_active(&self) -> bool {
        if let Some(active) = &self.active
            && let Ok(guard) = active.child.lock()
        {
            return guard.is_some();
        }
        false
    }

    /// Drain pending events produced by background reader, watcher, and health threads.
    pub fn drain_events(&mut self) -> Vec<RunnerEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            if matches!(ev, RunnerEvent::Exited(_)) {
                self.active = None;
            }
            events.push(ev);
        }
        events
    }

    pub fn logs_snapshot(&self) -> Vec<String> {
        self.logs
            .lock()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear_logs(&self) {
        if let Ok(mut q) = self.logs.lock() {
            q.clear();
        }
    }

    /// Spawn the configured command and start streaming stdout/stderr + `/health` polling.
    pub fn start(&mut self, req: LaunchRequest) -> Result<u32, String> {
        if self.is_active() {
            return Err("server is already running".to_string());
        }
        let Some((program, args)) = req.argv.split_first() else {
            return Err("empty command argv".to_string());
        };

        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if let Some(dir) = &req.working_dir
            && !dir.as_os_str().is_empty()
        {
            cmd.current_dir(dir);
        }

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // Safety: setsid and prctl are async-signal-safe syscalls.
            unsafe {
                cmd.pre_exec(|| {
                    if libc::setsid() == -1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    #[cfg(target_os = "linux")]
                    {
                        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                    }
                    Ok(())
                });
            }
        }

        self.set_state(ServerState::Starting);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                let msg = format!("failed to start {program}: {err}");
                self.push_log(&msg);
                self.set_state(ServerState::Failed(msg.clone()));
                return Err(msg);
            }
        };

        let pid = child.id();

        #[cfg(windows)]
        let job = match WindowsJob::create() {
            Ok(job) => {
                if let Err(err) = job.assign_pid(pid) {
                    self.push_log(&format!(
                        "[llamabay] Warning: failed to assign server PID {pid} to Windows Job Object: {err}"
                    ));
                }
                Some(job)
            }
            Err(err) => {
                self.push_log(&format!(
                    "[llamabay] Warning: failed to create Windows Job Object: {err}"
                ));
                None
            }
        };

        let _ = self.tx.send(RunnerEvent::Pid(pid));

        if let Some(stdout) = child.stdout.take() {
            spawn_log_reader(stdout, self.logs.clone(), self.tx.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_log_reader(stderr, self.logs.clone(), self.tx.clone());
        }

        let child_arc = Arc::new(Mutex::new(Some(child)));
        let stopping = Arc::new(AtomicBool::new(false));
        let cancel_health = Arc::new(AtomicBool::new(false));

        // Background watcher thread monitoring child exit.
        {
            let child_watch = child_arc.clone();
            let stopping_watch = stopping.clone();
            let cancel_watch = cancel_health.clone();
            let state_watch = self.state.clone();
            let tx_watch = self.tx.clone();
            thread::spawn(move || {
                loop {
                    let exit_status = {
                        let Ok(mut guard) = child_watch.lock() else {
                            return;
                        };
                        let Some(ch) = guard.as_mut() else {
                            return;
                        };
                        match ch.try_wait() {
                            Ok(Some(status)) => {
                                *guard = None;
                                Some(status.code())
                            }
                            Ok(None) => None,
                            Err(_) => {
                                *guard = None;
                                Some(None)
                            }
                        }
                    };

                    if let Some(code) = exit_status {
                        cancel_watch.store(true, Ordering::SeqCst);
                        let was_stopping = stopping_watch.load(Ordering::SeqCst);
                        let new_state = if was_stopping || code == Some(0) {
                            ServerState::Stopped
                        } else {
                            ServerState::Failed(format!(
                                "server exited with code {}",
                                code.map(|c| c.to_string())
                                    .unwrap_or_else(|| "signal".into())
                            ))
                        };
                        if let Ok(mut st) = state_watch.lock() {
                            *st = new_state.clone();
                        }
                        let _ = tx_watch.send(RunnerEvent::StateChanged(new_state));
                        let _ = tx_watch.send(RunnerEvent::Exited(code));
                        return;
                    }

                    thread::sleep(Duration::from_millis(80));
                }
            });
        }

        // Background `/health` poller thread.
        if let Some(health_url) = req.health_url {
            let web_url = req.web_url.unwrap_or_else(|| health_url.clone());
            let cancel = cancel_health.clone();
            let state_arc = self.state.clone();
            let logs_arc = self.logs.clone();
            let tx = self.tx.clone();
            let timeout = req.health_timeout;
            thread::spawn(move || {
                poll_health_loop(
                    &health_url,
                    &web_url,
                    timeout,
                    cancel,
                    state_arc,
                    logs_arc,
                    tx,
                );
            });
        } else {
            self.set_state(ServerState::Running);
            let _ = self
                .tx
                .send(RunnerEvent::HealthReady(req.web_url.unwrap_or_default()));
        }

        self.active = Some(ActiveProcess {
            pid,
            child: child_arc,
            stopping,
            cancel_health,
            #[cfg(windows)]
            _job: job,
        });

        Ok(pid)
    }

    /// Gracefully terminate the managed server process group, escalating to SIGKILL / kill after `wait_ms`.
    pub fn stop(&mut self) {
        self.stop_with_timeout(Duration::from_millis(DEFAULT_STOP_WAIT_MS));
    }

    pub fn stop_with_timeout(&mut self, wait: Duration) {
        let Some(active) = self.active.take() else {
            if !matches!(self.state(), ServerState::Stopped | ServerState::Failed(_)) {
                self.set_state(ServerState::Stopped);
            }
            return;
        };

        active.cancel_health.store(true, Ordering::SeqCst);
        active.stopping.store(true, Ordering::SeqCst);
        self.set_state(ServerState::Stopping);

        #[cfg(unix)]
        let pid = active.pid;

        #[cfg(unix)]
        {
            // Send SIGTERM to the entire process group (-pgid).
            unsafe {
                libc::kill(-(pid as libc::pid_t), libc::SIGTERM);
            }
        }

        #[cfg(windows)]
        {
            if let Some(ref job) = active._job {
                job.terminate();
            }
            if let Ok(mut guard) = active.child.lock()
                && let Some(ch) = guard.as_mut()
            {
                let _ = ch.kill();
            }
        }

        let deadline = Instant::now() + wait;
        loop {
            let exited = {
                let Ok(mut guard) = active.child.lock() else {
                    break;
                };
                match guard.as_mut() {
                    None => true,
                    Some(ch) => match ch.try_wait() {
                        Ok(Some(_)) => {
                            *guard = None;
                            true
                        }
                        Ok(None) => false,
                        Err(_) => {
                            *guard = None;
                            true
                        }
                    },
                }
            };

            if exited {
                break;
            }
            if Instant::now() >= deadline {
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
                }
                if let Ok(mut guard) = active.child.lock()
                    && let Some(ch) = guard.as_mut()
                {
                    let _ = ch.kill();
                    let _ = ch.wait();
                    *guard = None;
                }
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }

        self.set_state(ServerState::Stopped);
    }

    fn set_state(&self, new_state: ServerState) {
        if let Ok(mut st) = self.state.lock() {
            if *st == new_state {
                return;
            }
            *st = new_state.clone();
        }
        let _ = self.tx.send(RunnerEvent::StateChanged(new_state));
    }

    fn push_log(&self, line: &str) {
        push_ring_log(&self.logs, &self.tx, line);
    }
}

impl Drop for LlamaServerRunner {
    fn drop(&mut self) {
        self.stop_with_timeout(Duration::from_millis(1_500));
    }
}

fn spawn_log_reader<R: std::io::Read + Send + 'static>(
    stream: R,
    logs: Arc<Mutex<VecDeque<String>>>,
    tx: mpsc::Sender<RunnerEvent>,
) {
    thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::with_capacity(256);
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    let raw = String::from_utf8_lossy(&buf);
                    let cleaned = strip_ansi(raw.trim_end_matches(['\r', '\n']));
                    if !cleaned.is_empty() {
                        push_ring_log(&logs, &tx, &cleaned);
                    }
                }
                Err(_) => break,
            }
        }
    });
}

fn push_ring_log(logs: &Arc<Mutex<VecDeque<String>>>, tx: &mpsc::Sender<RunnerEvent>, line: &str) {
    if let Ok(mut q) = logs.lock() {
        if q.len() >= MAX_LOG_LINES {
            q.pop_front();
        }
        q.push_back(line.to_string());
    }
    let _ = tx.send(RunnerEvent::LogLine(line.to_string()));
}

fn poll_health_loop(
    health_url: &str,
    web_url: &str,
    timeout: Duration,
    cancel: Arc<AtomicBool>,
    state: Arc<Mutex<ServerState>>,
    logs: Arc<Mutex<VecDeque<String>>>,
    tx: mpsc::Sender<RunnerEvent>,
) {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(1500)))
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = config.into();
    let deadline = Instant::now() + timeout;

    while !cancel.load(Ordering::SeqCst) {
        if let Ok(resp) = agent.get(health_url).call() {
            let status = resp.status().as_u16();
            if (200..300).contains(&status) {
                if !cancel.load(Ordering::SeqCst) {
                    if let Ok(mut st) = state.lock() {
                        *st = ServerState::Running;
                    }
                    let _ = tx.send(RunnerEvent::StateChanged(ServerState::Running));
                    let _ = tx.send(RunnerEvent::HealthReady(web_url.to_string()));
                }
                return;
            }
            // 503 means model is still loading; keep polling.
        }

        if Instant::now() >= deadline {
            if !cancel.load(Ordering::SeqCst) {
                push_ring_log(
                    &logs,
                    &tx,
                    "[llamabay] Health check timed out while process is still running; WebUI unlocked.",
                );
                if let Ok(mut st) = state.lock() {
                    *st = ServerState::Running;
                }
                let _ = tx.send(RunnerEvent::StateChanged(ServerState::Running));
                let _ = tx.send(RunnerEvent::HealthTimeout);
            }
            return;
        }

        thread::sleep(Duration::from_millis(400));
    }
}

/// Strip ANSI CSI (`ESC [ ...`) and OSC (`ESC ] ... BEL/ST`) escape sequences from log lines.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    // CSI sequence ends with a byte in 0x40..=0x7E
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    // OSC sequence ends with BEL (\x07) or ESC \
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => break,
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(windows)]
struct WindowsJob {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl WindowsJob {
    fn create() -> Result<Self, String> {
        use std::mem::size_of;
        use std::ptr::null_mut;
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };

        unsafe {
            let handle = CreateJobObjectW(null_mut(), null_mut());
            if handle.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                let err = std::io::Error::last_os_error().to_string();
                windows_sys::Win32::Foundation::CloseHandle(handle);
                return Err(err);
            }
            Ok(Self { handle })
        }
    }

    fn assign_pid(&self, pid: u32) -> Result<(), String> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        unsafe {
            let proc_handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if proc_handle.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let ok = AssignProcessToJobObject(self.handle, proc_handle);
            let err = if ok == 0 {
                Some(std::io::Error::last_os_error().to_string())
            } else {
                None
            };
            CloseHandle(proc_handle);
            match err {
                None => Ok(()),
                Some(e) => Err(e),
            }
        }
    }

    fn terminate(&self) {
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        unsafe {
            let _ = TerminateJobObject(self.handle, 1);
        }
    }
}

#[cfg(windows)]
impl Drop for WindowsJob {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}
