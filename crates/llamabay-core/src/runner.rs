//! Cross-platform `llama-server` process supervision, single ANSI-stripped `LogRingBuffer`,
//! OS-level process-tree cleanup (Win32 Job Object / Unix PGID + Linux PR_SET_PDEATHSIG),
//! `run_id`-isolated lifecycle events, non-blocking async stop, and `/health` polling via `ureq`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    Loading,
    Ready,
    Unhealthy(String),
    Stopping,
    Failed(String),
}

impl ServerState {
    /// Returns `true` while a managed server process or stop sequence is in flight.
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Loading | Self::Ready | Self::Unhealthy(_) | Self::Stopping
        )
    }

    /// Returns `true` when the server is reachable or running past health-check timeout.
    pub fn can_open_webui(&self) -> bool {
        matches!(self, Self::Ready | Self::Unhealthy(_))
    }
}

/// Lifecycle events emitted by [`LlamaServerRunner`]. Every event carries its originating `run_id`
/// so stale background events from earlier processes can never corrupt a newer run.
#[derive(Debug, Clone)]
pub enum RunnerEvent {
    StateChanged { run_id: u64, state: ServerState },
    Pid { run_id: u64, pid: u32 },
    HealthReady { run_id: u64, web_url: String },
    HealthTimeout { run_id: u64, message: String },
    Exited { run_id: u64, code: Option<i32> },
}

impl RunnerEvent {
    pub fn run_id(&self) -> u64 {
        match self {
            Self::StateChanged { run_id, .. }
            | Self::Pid { run_id, .. }
            | Self::HealthReady { run_id, .. }
            | Self::HealthTimeout { run_id, .. }
            | Self::Exited { run_id, .. } => *run_id,
        }
    }
}

/// Single bounded ring buffer for server stdout/stderr logs with a monotonic version counter.
#[derive(Debug)]
pub struct LogRingBuffer {
    lines: VecDeque<String>,
    version: u64,
    capacity: usize,
}

impl Default for LogRingBuffer {
    fn default() -> Self {
        Self::with_capacity(MAX_LOG_LINES)
    }
}

impl LogRingBuffer {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            lines: VecDeque::with_capacity(capacity.min(256)),
            version: 0,
            capacity: capacity.max(1),
        }
    }

    pub fn push(&mut self, line: String) {
        if self.lines.len() >= self.capacity {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
        self.version = self.version.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.version = self.version.wrapping_add(1);
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn snapshot(&self) -> (u64, Vec<String>) {
        (self.version, self.lines.iter().cloned().collect())
    }
}

/// Launch specification passed to [`LlamaServerRunner::start`].
#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub argv: Vec<String>,
    pub working_dir: Option<PathBuf>,
    pub health_url: Option<String>,
    pub web_url: Option<String>,
    pub health_timeout: Duration,
    pub(crate) health_key: Option<String>,
}

impl LaunchRequest {
    pub fn new(argv: Vec<String>) -> Self {
        Self {
            argv,
            working_dir: None,
            health_url: None,
            web_url: None,
            health_key: None,
            health_timeout: Duration::from_secs(DEFAULT_HEALTH_TIMEOUT_SECS),
        }
    }
}

#[derive(Clone)]
struct HealthCheck {
    url: String,
    web_url: String,
    key: Option<String>,
    timeout: Duration,
}

struct ActiveProcess {
    run_id: u64,
    pid: u32,
    child: Arc<Mutex<Option<Child>>>,
    stopping: Arc<AtomicBool>,
    cancel_health: Arc<AtomicBool>,
    health: Option<HealthCheck>,
    exited: Arc<AtomicBool>,
    #[cfg(windows)]
    _job: Option<WindowsJob>,
}

/// Manages a single `llama-server` child process and streams its `run_id`-tagged lifecycle events.
pub struct LlamaServerRunner {
    state: Arc<Mutex<ServerState>>,
    logs: Arc<Mutex<LogRingBuffer>>,
    next_run_id: u64,
    active_run_id: Arc<AtomicU64>,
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
            logs: Arc::new(Mutex::new(LogRingBuffer::default())),
            next_run_id: 1,
            active_run_id: Arc::new(AtomicU64::new(0)),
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

    pub fn current_run_id(&self) -> u64 {
        self.active_run_id.load(Ordering::SeqCst)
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

    /// Drain pending lifecycle events produced by background watcher and health threads,
    /// automatically filtering out stale events from older runs.
    pub fn drain_events(&mut self) -> Vec<RunnerEvent> {
        let current = self.active_run_id.load(Ordering::SeqCst);
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            let ev_run = ev.run_id();
            if current != 0 && ev_run != current {
                continue;
            }
            if let RunnerEvent::Exited { run_id, .. } = ev
                && self.active.as_ref().is_some_and(|a| a.run_id == run_id)
            {
                self.active = None;
            }
            events.push(ev);
        }
        events
    }

    pub fn log_version(&self) -> u64 {
        self.logs.lock().map(|b| b.version()).unwrap_or(0)
    }

    pub fn logs_snapshot(&self) -> Vec<String> {
        self.logs.lock().map(|b| b.snapshot().1).unwrap_or_default()
    }

    pub fn logs_snapshot_with_version(&self) -> (u64, Vec<String>) {
        self.logs
            .lock()
            .map(|b| b.snapshot())
            .unwrap_or_else(|_| (0, Vec::new()))
    }

    pub fn sync_logs(&self, seen: &mut u64, lines: &mut Vec<String>) -> bool {
        let Ok(buf) = self.logs.lock() else {
            return false;
        };
        if *seen == buf.version {
            return false;
        }
        let added = buf.version.wrapping_sub(*seen) as usize;
        let keep = buf.len().saturating_sub(added).min(lines.len());
        lines.drain(..lines.len() - keep);
        lines.extend(buf.lines.iter().skip(keep).cloned());
        *seen = buf.version;
        true
    }

    /// The Linux parent-death signal is tied to the spawning thread. Keep that
    /// thread alive until the watcher has reaped the server.
    pub fn start_background(
        mut self,
        req: LaunchRequest,
    ) -> mpsc::Receiver<(Self, Result<u32, String>)> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = self.start(req);
            let child = self.active.as_ref().map(|a| Arc::downgrade(&a.child));
            if tx.send((self, result)).is_ok()
                && let Some(child) = child
            {
                while child.strong_count() > 0 {
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
        rx
    }

    pub fn clear_logs(&self) {
        if let Ok(mut b) = self.logs.lock() {
            b.clear();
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

        let run_id = self.next_run_id;
        self.next_run_id += 1;
        self.active_run_id.store(run_id, Ordering::SeqCst);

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

        self.set_state(run_id, ServerState::Starting);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                let msg = format!("failed to start {program}: {err}");
                self.push_log(&msg);
                self.set_state(run_id, ServerState::Failed(msg.clone()));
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

        let _ = self.tx.send(RunnerEvent::Pid { run_id, pid });

        if let Some(stdout) = child.stdout.take() {
            spawn_log_reader(stdout, self.logs.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_log_reader(stderr, self.logs.clone());
        }

        let child_arc = Arc::new(Mutex::new(Some(child)));
        let stopping = Arc::new(AtomicBool::new(false));
        let cancel_health = Arc::new(AtomicBool::new(false));

        let exited = Arc::new(AtomicBool::new(false));
        // Background watcher thread monitoring child exit.
        {
            let child_watch = child_arc.clone();
            let stopping_watch = stopping.clone();
            let cancel_watch = exited.clone();
            let state_watch = self.state.clone();
            let active_run_watch = self.active_run_id.clone();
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
                        if active_run_watch.load(Ordering::SeqCst) != run_id {
                            return;
                        }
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
                        let _ = tx_watch.send(RunnerEvent::StateChanged {
                            run_id,
                            state: new_state,
                        });
                        let _ = tx_watch.send(RunnerEvent::Exited { run_id, code });
                        return;
                    }

                    thread::sleep(Duration::from_millis(80));
                }
            });
        }

        // Background `/health` poller thread.
        let health = req.health_url.map(|url| HealthCheck {
            web_url: req.web_url.clone().unwrap_or_else(|| url.clone()),
            url,
            key: req.health_key,
            timeout: req.health_timeout,
        });
        if let Some(check) = health.clone() {
            spawn_health_poller(
                run_id,
                check,
                exited.clone(),
                cancel_health.clone(),
                self.active_run_id.clone(),
                self.state.clone(),
                self.logs.clone(),
                self.tx.clone(),
            );
        } else {
            self.set_state(run_id, ServerState::Ready);
            let _ = self.tx.send(RunnerEvent::HealthReady {
                run_id,
                web_url: req.web_url.unwrap_or_default(),
            });
        }

        self.active = Some(ActiveProcess {
            run_id,
            pid,
            child: child_arc,
            stopping,
            cancel_health,
            health,
            exited,
            #[cfg(windows)]
            _job: job,
        });

        Ok(pid)
    }

    /// Re-run `/health` polling on an active process (e.g. after transitioning to `Unhealthy`).
    pub fn retry_health_check(&mut self) -> bool {
        let Some(active) = self.active.as_mut() else {
            return false;
        };
        let Some(check) = active.health.clone() else {
            return false;
        };
        let exited = active.exited.clone();
        let run_id = active.run_id;
        active.cancel_health.store(true, Ordering::SeqCst);
        let new_cancel = Arc::new(AtomicBool::new(false));
        active.cancel_health = new_cancel.clone();

        self.set_state(run_id, ServerState::Loading);
        spawn_health_poller(
            run_id,
            check,
            exited,
            new_cancel,
            self.active_run_id.clone(),
            self.state.clone(),
            self.logs.clone(),
            self.tx.clone(),
        );
        true
    }

    /// Begin graceful termination of the managed process group on a background thread without
    /// blocking the caller. Returns a `JoinHandle` if an active process is being stopped.
    pub fn begin_stop(&mut self, wait: Duration) -> Option<thread::JoinHandle<()>> {
        let Some(active) = self.active.take() else {
            let run_id = self.active_run_id.load(Ordering::SeqCst);
            if !matches!(self.state(), ServerState::Stopped | ServerState::Failed(_)) {
                self.set_state(run_id, ServerState::Stopped);
            }
            return None;
        };

        let run_id = active.run_id;
        active.cancel_health.store(true, Ordering::SeqCst);
        active.stopping.store(true, Ordering::SeqCst);
        self.set_state(run_id, ServerState::Stopping);

        let state_arc = self.state.clone();
        let active_run_arc = self.active_run_id.clone();
        let tx = self.tx.clone();

        Some(thread::spawn(move || {
            terminate_active_process(active, wait);
            if active_run_arc.load(Ordering::SeqCst) == run_id {
                if let Ok(mut st) = state_arc.lock() {
                    *st = ServerState::Stopped;
                }
                let _ = tx.send(RunnerEvent::StateChanged {
                    run_id,
                    state: ServerState::Stopped,
                });
                let _ = tx.send(RunnerEvent::Exited { run_id, code: None });
            }
        }))
    }

    /// Synchronously terminate the managed server process group, escalating after default wait.
    pub fn stop(&mut self) {
        self.stop_with_timeout(Duration::from_millis(DEFAULT_STOP_WAIT_MS));
    }

    pub fn stop_with_timeout(&mut self, wait: Duration) {
        if let Some(handle) = self.begin_stop(wait) {
            let _ = handle.join();
        }
    }

    fn set_state(&self, run_id: u64, new_state: ServerState) {
        if self.active_run_id.load(Ordering::SeqCst) != run_id && run_id != 0 {
            return;
        }
        if let Ok(mut st) = self.state.lock() {
            if *st == new_state {
                return;
            }
            *st = new_state.clone();
        }
        let _ = self.tx.send(RunnerEvent::StateChanged {
            run_id,
            state: new_state,
        });
    }

    fn push_log(&self, line: &str) {
        push_ring_log(&self.logs, line);
    }
}

impl Drop for LlamaServerRunner {
    fn drop(&mut self) {
        self.stop_with_timeout(Duration::from_millis(1_500));
    }
}

fn terminate_active_process(active: ActiveProcess, wait: Duration) {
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
}

fn spawn_log_reader<R: std::io::Read + Send + 'static>(stream: R, logs: Arc<Mutex<LogRingBuffer>>) {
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
                        push_ring_log(&logs, &cleaned);
                    }
                }
                Err(_) => break,
            }
        }
    });
}

fn push_ring_log(logs: &Arc<Mutex<LogRingBuffer>>, line: &str) {
    if let Ok(mut buf) = logs.lock() {
        buf.push(line.to_string());
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_health_poller(
    run_id: u64,
    check: HealthCheck,
    exited: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    active_run_id: Arc<AtomicU64>,
    state: Arc<Mutex<ServerState>>,
    logs: Arc<Mutex<LogRingBuffer>>,
    tx: mpsc::Sender<RunnerEvent>,
) {
    thread::spawn(move || {
        let HealthCheck {
            url: health_url,
            web_url,
            key,
            timeout,
        } = check;
        let current = || {
            !cancel.load(Ordering::SeqCst)
                && !exited.load(Ordering::SeqCst)
                && active_run_id.load(Ordering::SeqCst) == run_id
        };
        let publish = |new_state: ServerState| {
            if let Ok(mut st) = state.lock()
                && current()
                && *st != new_state
            {
                *st = new_state.clone();
                let _ = tx.send(RunnerEvent::StateChanged {
                    run_id,
                    state: new_state,
                });
                return true;
            }
            false
        };
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_millis(1500)))
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .build();
        let agent: ureq::Agent = config.into();
        let deadline = Instant::now() + timeout;
        // Only send credentials to a literal loopback socket. The plan maps wildcard
        // binds and localhost to IP literals. Never follow a redirect or use a proxy.
        let local = health_url
            .split_once("://")
            .and_then(|(_, rest)| rest.split('/').next())
            .and_then(|addr| addr.parse::<std::net::SocketAddr>().ok())
            .is_some_and(|addr| addr.ip().is_loopback());
        while current() {
            let mut req = agent.get(&health_url);
            if local && let Some(key) = key.as_ref() {
                req = req.header("Authorization", format!("Bearer {key}"));
            }
            let status = req.call().ok().map(|r| r.status().as_u16());
            let message = match status {
                Some(200..=299) => {
                    if publish(ServerState::Ready) {
                        let _ = tx.send(RunnerEvent::HealthReady { run_id, web_url });
                    }
                    return;
                }
                Some(401 | 403) => Some(crate::i18n::tr("validation.health_auth")),
                Some(300..=399) => Some("Health check refused a redirect".into()),
                other => {
                    publish(if other == Some(503) {
                        ServerState::Loading
                    } else {
                        ServerState::Starting
                    });
                    (Instant::now() >= deadline).then(|| match other {
                        Some(503) => "Model still loading (HTTP 503)".into(),
                        Some(code) => format!("Health check failed (HTTP {code})"),
                        None => "Could not connect to the health endpoint".into(),
                    })
                }
            };
            if let Some(message) = message {
                if publish(ServerState::Unhealthy(message.clone())) {
                    push_ring_log(&logs, &format!("[llamabay] {message}"));
                    let _ = tx.send(RunnerEvent::HealthTimeout { run_id, message });
                }
                return;
            }
            thread::sleep(Duration::from_millis(200));
        }
    });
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

// Safety: A Win32 Job Object HANDLE is a process-wide kernel handle valid across threads.
#[cfg(windows)]
unsafe impl Send for WindowsJob {}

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
