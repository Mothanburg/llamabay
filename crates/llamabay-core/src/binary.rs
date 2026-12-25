//! Binary auto-detection, mode identification, version probing, and device discovery.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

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
    for name in ["llama", "llama-server"] {
        if let Some(path) = find_in_path(name)
            && let Ok(probed) = probe_binary(&path, None)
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
    if !executable.is_file() {
        return Err(ProbeError::new(format!(
            "executable not found: {}",
            executable.display()
        )));
    }

    let (mode, help_text) = if let Some(override_sub) = subcommand_override {
        let trimmed = override_sub.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            let out = run_capture(executable, &["--help"])?;
            (BinaryMode::Standalone, out)
        } else {
            let out = run_capture(executable, &[trimmed, "--help"])?;
            (BinaryMode::UnifiedSubcommand(trimmed.to_string()), out)
        }
    } else {
        detect_mode_and_help(executable)?
    };

    let version_raw = run_capture(executable, &["--version"])
        .or_else(|_| match &mode {
            BinaryMode::UnifiedSubcommand(sub) => run_capture(executable, &[sub, "--version"]),
            BinaryMode::Standalone => Ok(String::new()),
        })
        .unwrap_or_default();

    let version_short = summarize_version(&version_raw);
    let info = BinaryInfo {
        executable: executable.to_path_buf(),
        mode,
        version_raw: version_raw.trim().to_string(),
        version_short,
    };
    Ok((info, help_text))
}

fn detect_mode_and_help(executable: &Path) -> Result<(BinaryMode, String), ProbeError> {
    let stem = executable
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let prefer_unified = stem == "llama";

    if prefer_unified {
        for sub in ["serve", "server"] {
            if let Ok(out) = run_capture(executable, &[sub, "--help"])
                && looks_like_server_help(&out)
            {
                return Ok((BinaryMode::UnifiedSubcommand(sub.to_string()), out));
            }
        }
    }

    if let Ok(out) = run_capture(executable, &["--help"])
        && looks_like_server_help(&out)
    {
        return Ok((BinaryMode::Standalone, out));
    }

    if !prefer_unified {
        for sub in ["serve", "server"] {
            if let Ok(out) = run_capture(executable, &[sub, "--help"])
                && looks_like_server_help(&out)
            {
                return Ok((BinaryMode::UnifiedSubcommand(sub.to_string()), out));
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

fn run_capture(executable: &Path, args: &[&str]) -> Result<String, ProbeError> {
    let mut cmd = Command::new(executable);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let output = cmd
        .output()
        .map_err(|e| ProbeError::new(format!("failed to spawn {}: {e}", executable.display())))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = if stdout.trim().is_empty() {
        stderr.into_owned()
    } else if stderr.trim().is_empty() {
        stdout.into_owned()
    } else {
        format!("{stdout}\n{stderr}")
    };

    if !output.status.success() && combined.trim().is_empty() {
        return Err(ProbeError::new(format!(
            "{} {:?} exited with {}",
            executable.display(),
            args,
            output.status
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
    let args: Vec<&str> = match &binary.mode {
        BinaryMode::UnifiedSubcommand(sub) => vec![sub.as_str(), "--list-devices"],
        BinaryMode::Standalone => vec!["--list-devices"],
    };
    let output = run_capture(&binary.executable, &args)?;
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
