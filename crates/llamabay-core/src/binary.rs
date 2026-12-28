//! Binary auto-detection, mode identification, version probing, and device discovery.

use std::env;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Default timeout for external `--help`, `--version`, and `--list-devices` probes.
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// How the selected llama.cpp executable is invoked to launch the HTTP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "subcommand", rename_all = "snake_case")]
pub enum BinaryMode {
    /// Unified CLI binary invoked as `<bin> <subcommand> ...` (e.g. `llama serve` or `llama server`).
    UnifiedSubcommand(String),
    /// Standalone server binary invoked directly as `llama-server ...`.
    Standalone,
}

impl BinaryMode {
    pub fn subcommand(&self) -> Option<&str> {
        match self {
            BinaryMode::UnifiedSubcommand(sub) => Some(sub.as_str()),
            BinaryMode::Standalone => None,
        }
    }

    pub fn display_badge(&self) -> String {
        match self {
            BinaryMode::UnifiedSubcommand(sub) => format!("llama {sub}"),
            BinaryMode::Standalone => "llama-server".to_string(),
        }
    }
}

/// High-level launch mode (extensible for Phase 2 Router Mode `models.ini`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchMode {
    #[default]
    SingleModel,
    RouterPreset,
}

/// Metadata collected by probing a local `llama` / `llama-server` executable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinaryInfo {
    pub executable: PathBuf,
    pub mode: BinaryMode,
    pub version_raw: String,
    pub version_short: String,
}

/// A compute device reported by `--list-devices`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeError {
    pub message: String,
    pub is_timeout: bool,
    pub is_cancelled: bool,
}

impl std::fmt::Display for ProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ProbeError {}

impl ProbeError {
    fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
            is_timeout: false,
            is_cancelled: false,
        }
    }

    fn timeout(executable: &Path, timeout: Duration) -> Self {
        Self {
            message: format!(
                "timed out after {}s probing {}",
                timeout.as_secs().max(1),
                executable.display()
            ),
            is_timeout: true,
            is_cancelled: false,
        }
    }

    fn cancelled() -> Self {
        Self {
            message: "binary probe cancelled".to_string(),
            is_timeout: false,
            is_cancelled: true,
        }
    }
}

/// Find an executable in `PATH` (or verify a direct path).
pub fn resolve_executable(input: &str) -> Option<PathBuf> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let as_path = PathBuf::from(trimmed);
    if trimmed.contains('/') || trimmed.contains('\\') || as_path.is_absolute() {
        return as_path.is_file().then_some(as_path);
    }

    find_in_path(trimmed)
}

/// Search `PATH` for a binary name (handling `.exe` on Windows).
pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut candidates = vec![name.to_string()];
    #[cfg(windows)]
    if !name.to_ascii_lowercase().ends_with(".exe") {
        candidates.push(format!("{name}.exe"));
    }

    for dir in env::split_paths(&path_var) {
        for cand in &candidates {
            let full = dir.join(cand);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

/// Attempt to detect a default `llama` or `llama-server` binary on `PATH`.
pub fn detect_default_binary() -> Option<(BinaryInfo, String)> {
    detect_default_binary_with_options(DEFAULT_PROBE_TIMEOUT, None)
}

/// Attempt to detect a default `llama` or `llama-server` binary on `PATH` with timeout & cancellation.
pub fn detect_default_binary_with_options(
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Option<(BinaryInfo, String)> {
    let deadline = Instant::now() + timeout;
    for name in ["llama", "llama-server"] {
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            return None;
        }
        if let Some(path) = find_in_path(name)
            && let Ok(probed) = probe_binary_with_options(
                &path,
                None,
                deadline.saturating_duration_since(Instant::now()),
                cancel,
            )
        {
            return Some(probed);
        }
    }
    None
}

/// Probe a binary to discover its mode (`serve`/`server`/standalone), version, and `--help` output.
pub fn probe_binary(
    executable: &Path,
    subcommand_override: Option<&str>,
) -> Result<(BinaryInfo, String), ProbeError> {
    probe_binary_with_options(executable, subcommand_override, DEFAULT_PROBE_TIMEOUT, None)
}

/// Probe a binary with explicit timeout and optional cancellation flag.
pub fn probe_binary_with_options(
    executable: &Path,
    subcommand_override: Option<&str>,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<(BinaryInfo, String), ProbeError> {
    if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
        return Err(ProbeError::cancelled());
    }
    if !executable.is_file() {
        return Err(ProbeError::new(format!(
            "executable not found: {}",
            executable.display()
        )));
    }

    let deadline = Instant::now() + timeout;
    let (mode, help_text) = if let Some(override_sub) = subcommand_override {
        let trimmed = override_sub.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            let out = run_capture_with_options(executable, &["--help"], deadline, cancel)?;
            (BinaryMode::Standalone, out)
        } else {
            let out = run_capture_with_options(executable, &[trimmed, "--help"], deadline, cancel)?;
            (BinaryMode::UnifiedSubcommand(trimmed.to_string()), out)
        }
    } else {
        detect_mode_and_help(executable, deadline, cancel)?
    };

    if !looks_like_server_help(&help_text)
        || !crate::catalog::Catalog::from_help(&help_text).contains_flag("--port")
    {
        return Err(ProbeError::new(format!(
            "{} --help did not return server options (--port and --host). Check the launch mode.",
            mode.display_badge()
        )));
    }
    let version_raw = run_capture_with_options(executable, &["--version"], deadline, cancel)
        .or_else(|err| {
            if err.is_cancelled || err.is_timeout {
                return Err(err);
            }
            match &mode {
                BinaryMode::UnifiedSubcommand(sub) => {
                    run_capture_with_options(executable, &[sub, "--version"], deadline, cancel)
                }
                BinaryMode::Standalone => Ok(String::new()),
            }
        })
        .or_else(|e| {
            if e.is_timeout || e.is_cancelled {
                Err(e)
            } else {
                Ok(String::new())
            }
        })?;

    let version_short = summarize_version(&version_raw);
    let info = BinaryInfo {
        executable: executable.to_path_buf(),
        mode,
        version_raw: version_raw.trim().to_string(),
        version_short,
    };
    Ok((info, help_text))
}

fn detect_mode_and_help(
    executable: &Path,
    deadline: Instant,
    cancel: Option<&AtomicBool>,
) -> Result<(BinaryMode, String), ProbeError> {
    let stem = executable
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let prefer_unified = stem == "llama";

    let try_sub = |sub: &str| -> Result<Option<(BinaryMode, String)>, ProbeError> {
        match run_capture_with_options(executable, &[sub, "--help"], deadline, cancel) {
            Ok(out) if looks_like_server_help(&out) => {
                Ok(Some((BinaryMode::UnifiedSubcommand(sub.to_string()), out)))
            }
            Ok(_) => Ok(None),
            Err(err) if err.is_cancelled || err.is_timeout => Err(err),
            Err(_) => Ok(None),
        }
    };

    if prefer_unified {
        // Some unified CLIs delegate both serve and server to a detached
        // shared router. Only select the foreground entry if explicitly listed.
        match run_capture_with_options(executable, &["help", "all"], deadline, cancel) {
            Ok(commands)
                if commands
                    .lines()
                    .any(|line| line.split_whitespace().next() == Some("serve-child")) =>
            {
                if let Some(found) = try_sub("serve-child")? {
                    return Ok(found);
                }
            }
            Err(err) if err.is_cancelled || err.is_timeout => return Err(err),
            _ => {}
        }
        for sub in ["serve", "server"] {
            if let Some(found) = try_sub(sub)? {
                return Ok(found);
            }
        }
    }

    match run_capture_with_options(executable, &["--help"], deadline, cancel) {
        Ok(out) if looks_like_server_help(&out) => return Ok((BinaryMode::Standalone, out)),
        Ok(_) => {}
        Err(err) if err.is_cancelled || err.is_timeout => return Err(err),
        Err(_) => {}
    }

    if !prefer_unified {
        for sub in ["serve", "server"] {
            if let Some(found) = try_sub(sub)? {
                return Ok(found);
            }
        }
    }

    Err(ProbeError::new(format!(
        "failed to read llama.cpp server --help from {}",
        executable.display()
    )))
}

/// Heuristic check verifying `--help` output belongs to a `llama.cpp` HTTP server binary
/// rather than another CLI tool such as `llama-cli` or `llama-bench`.
pub fn looks_like_server_help(text: &str) -> bool {
    text.contains("--port")
        && (text.contains("--host")
            || text.contains("--metrics")
            || text.contains("--slots")
            || text.contains("--models-dir")
            || text.contains("--webui"))
}

fn run_capture_with_options(
    executable: &Path,
    args: &[&str],
    deadline: Instant,
    cancel: Option<&AtomicBool>,
) -> Result<String, ProbeError> {
    if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
        return Err(ProbeError::cancelled());
    }

    let timeout = deadline.saturating_duration_since(Instant::now());
    if timeout.is_zero() {
        return Err(ProbeError::timeout(executable, timeout));
    }
    let mut cmd = Command::new(executable);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Safety: setsid is async-signal-safe and ensures timeout/cancel kills grandchildren too.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| ProbeError::new(format!("failed to spawn {}: {e}", executable.display())))?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    const LIMIT: u64 = 2 * 1024 * 1024;
    let stdout_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(r) = stdout_pipe {
            let _ = r.take(LIMIT + 1).read_to_end(&mut buf);
        }
        buf
    });
    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(r) = stderr_pipe {
            let _ = r.take(LIMIT + 1).read_to_end(&mut buf);
        }
        buf
    });

    let kill_probe_child = |child: &mut std::process::Child| {
        #[cfg(unix)]
        unsafe {
            libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
        }
        let _ = child.kill();
        let _ = child.wait();
    };

    let status = loop {
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            kill_probe_child(&mut child);
            return Err(ProbeError::cancelled());
        }

        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {}
            Err(e) => {
                kill_probe_child(&mut child);
                return Err(ProbeError::new(format!(
                    "failed while waiting for {}: {e}",
                    executable.display()
                )));
            }
        }

        if Instant::now() >= deadline {
            kill_probe_child(&mut child);
            return Err(ProbeError::timeout(executable, timeout));
        }

        thread::sleep(Duration::from_millis(20));
    };

    while !stdout_thread.is_finished() || !stderr_thread.is_finished() {
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) || Instant::now() >= deadline {
            kill_probe_child(&mut child);
            return Err(if Instant::now() >= deadline {
                ProbeError::timeout(executable, timeout)
            } else {
                ProbeError::cancelled()
            });
        }
        thread::sleep(Duration::from_millis(10));
    }
    let collect = |t: thread::JoinHandle<Vec<u8>>| {
        let bytes = t
            .join()
            .map_err(|_| ProbeError::new("probe reader failed"))?;
        if bytes.len() as u64 > LIMIT {
            return Err(ProbeError::new("probe output exceeded 2 MiB"));
        }
        Ok(bytes)
    };
    let stdout_bytes = collect(stdout_thread)?;
    let stderr_bytes = collect(stderr_thread)?;

    let stdout = String::from_utf8_lossy(&stdout_bytes);
    let stderr = String::from_utf8_lossy(&stderr_bytes);
    let combined = if stdout.trim().is_empty() {
        stderr.into_owned()
    } else if stderr.trim().is_empty() {
        stdout.into_owned()
    } else {
        format!("{stdout}\n{stderr}")
    };

    if !status.success() && combined.trim().is_empty() {
        return Err(ProbeError::new(format!(
            "{} {:?} exited with {}",
            executable.display(),
            args,
            status
        )));
    }
    Ok(combined)
}

/// Extract a compact version badge from `llama --version` output.
pub fn summarize_version(raw: &str) -> String {
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((_, build)) = trimmed.split_once("build ") {
            let digits: String = build.chars().take_while(char::is_ascii_digit).collect();
            if !digits.is_empty() {
                return format!("b{digits}");
            }
        }
        if let Some(rest) = trimmed.strip_prefix("version:") {
            return rest.trim().to_string();
        }
        if trimmed.contains("build") || trimmed.contains("version") {
            return trimmed.to_string();
        }
    }
    raw.lines().next().unwrap_or("").trim().to_string()
}

/// Run `--list-devices` on the probed binary and parse available compute devices.
pub fn probe_devices(binary: &BinaryInfo) -> Result<Vec<DeviceInfo>, ProbeError> {
    probe_devices_with_options(binary, DEFAULT_PROBE_TIMEOUT, None)
}

/// Run `--list-devices` on the probed binary with explicit timeout and cancellation support.
pub fn probe_devices_with_options(
    binary: &BinaryInfo,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<DeviceInfo>, ProbeError> {
    let args: Vec<&str> = match &binary.mode {
        BinaryMode::UnifiedSubcommand(sub) => vec![sub.as_str(), "--list-devices"],
        BinaryMode::Standalone => vec!["--list-devices"],
    };
    let output =
        run_capture_with_options(&binary.executable, &args, Instant::now() + timeout, cancel)?;
    Ok(parse_devices_output(&output))
}

/// Parse the stdout/stderr output of `llama-server --list-devices`.
pub fn parse_devices_output(output: &str) -> Vec<DeviceInfo> {
    let mut devices = Vec::new();
    let mut in_list = false;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("Available devices:") {
            in_list = true;
            continue;
        }
        if !in_list {
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if let Some((id, desc)) = trimmed.split_once(':') {
            let id = id.trim();
            let desc = desc.trim();
            if !id.is_empty() && !id.contains(' ') {
                devices.push(DeviceInfo {
                    id: id.to_string(),
                    description: desc.to_string(),
                });
            }
        }
    }
    devices
}
