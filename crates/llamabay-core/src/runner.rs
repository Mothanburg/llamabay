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
    run_id: u64,
    pid: u32,
    child: Arc<Mutex<Option<Child>>>,
    stopping: Arc<AtomicBool>,
    cancel_health: Arc<AtomicBool>,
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

        // Background watcher thread monitoring child exit.
        {
            let child_watch = child_arc.clone();
            let stopping_watch = stopping.clone();
            let cancel_watch = cancel_health.clone();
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
        if let Some(health_url) = req.health_url {
            let web_url = req.web_url.unwrap_or_else(|| health_url.clone());
            spawn_health_poller(
                run_id,
                health_url,
                web_url,
                req.health_timeout,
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
            #[cfg(windows)]
            _job: job,
        });

        Ok(pid)
    }

    /// Re-run `/health` polling on an active process (e.g. after transitioning to `Unhealthy`).
    pub fn retry_health_check(
        &mut self,
        health_url: String,
        web_url: String,
        timeout: Duration,
    ) -> bool {
        let Some(active) = self.active.as_mut() else {
            return false;
        };
        let run_id = active.run_id;
        active.cancel_health.store(true, Ordering::SeqCst);
        let new_cancel = Arc::new(AtomicBool::new(false));
        active.cancel_health = new_cancel.clone();

        self.set_state(run_id, ServerState::Loading);
        spawn_health_poller(
            run_id,
            health_url,
            web_url,
            timeout,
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
    health_url: String,
    web_url: String,
    timeout: Duration,
    cancel: Arc<AtomicBool>,
    active_run_id: Arc<AtomicU64>,
    state: Arc<Mutex<ServerState>>,
    logs: Arc<Mutex<LogRingBuffer>>,
    tx: mpsc::Sender<RunnerEvent>,
) {
    thread::spawn(move || {
        poll_health_loop(
            run_id,
            &health_url,
            &web_url,
            timeout,
            cancel,
            active_run_id,
            state,
            logs,
            tx,
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn poll_health_loop(
    run_id: u64,
    health_url: &str,
    web_url: &str,
    timeout: Duration,
    cancel: Arc<AtomicBool>,
    active_run_id: Arc<AtomicU64>,
    state: Arc<Mutex<ServerState>>,
    logs: Arc<Mutex<LogRingBuffer>>,
    tx: mpsc::Sender<RunnerEvent>,
) {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(1500)))
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = config.into();
    let deadline = Instant::now() + timeout;
    let mut marked_loading = false;

    while !cancel.load(Ordering::SeqCst) && active_run_id.load(Ordering::SeqCst) == run_id {
        if let Ok(resp) = agent.get(health_url).call() {
            let status = resp.status().as_u16();
            if (200..300).contains(&status) {
                if !cancel.load(Ordering::SeqCst) && active_run_id.load(Ordering::SeqCst) == run_id
                {
                    if let Ok(mut st) = state.lock() {
                        *st = ServerState::Ready;
                    }
                    let _ = tx.send(RunnerEvent::StateChanged {
                        run_id,
                        state: ServerState::Ready,
                    });
                    let _ = tx.send(RunnerEvent::HealthReady {
                        run_id,
                        web_url: web_url.to_string(),
                    });
                }
                return;
            }
            if status == 503
                && !marked_loading
                && !cancel.load(Ordering::SeqCst)
                && active_run_id.load(Ordering::SeqCst) == run_id
            {
                marked_loading = true;
                if let Ok(mut st) = state.lock()
                    && matches!(*st, ServerState::Starting)
                {
                    *st = ServerState::Loading;
                    let _ = tx.send(RunnerEvent::StateChanged {
                        run_id,
                        state: ServerState::Loading,
                    });
                }
            }
        }

        if Instant::now() >= deadline {
            if !cancel.load(Ordering::SeqCst) && active_run_id.load(Ordering::SeqCst) == run_id {
                let msg = "health check timed out while process is still running".to_string();
                push_ring_log(&logs, &format!("[llamabay] {msg}"));
                let unhealthy = ServerState::Unhealthy(msg.clone());
                if let Ok(mut st) = state.lock() {
                    *st = unhealthy.clone();
                }
                let _ = tx.send(RunnerEvent::StateChanged {
                    run_id,
                    state: unhealthy,
                });
                let _ = tx.send(RunnerEvent::HealthTimeout {
                    run_id,
                    message: msg,
                });
            }
            return;
        }

        thread::sleep(Duration::from_millis(200));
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
