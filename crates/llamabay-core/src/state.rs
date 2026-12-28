//! Persistent application state (with secret stripping), named presets, and Upgrade Flag Diff.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, ParamValue, ParamValues};

static SAVE_SEQ: AtomicU64 = AtomicU64::new(0);

pub const STATE_SCHEMA_VERSION: u32 = 1;
pub const PRESET_FORMAT: &str = "llamabay-preset";
const MAX_RECENT_PATHS: usize = 12;

/// Flags that MUST NEVER be persisted to disk (`state.json` or exported preset files).
pub const SECRET_FLAGS: &[&str] = &["--api-key", "--hf-token", "-hft", "--connect-code"];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherConfig {
    #[serde(default)]
    pub executable: String,
    #[serde(default)]
    pub subcommand_override: Option<String>,
    #[serde(default)]
    pub working_dir: String,
    #[serde(default)]
    pub extra_args: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppState {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub launcher: LauncherConfig,
    #[serde(default)]
    pub params: ParamValues,
    /// Unsupported parameters preserved until the user explicitly removes or moves them.
    #[serde(default)]
    pub preserved_unsupported: ParamValues,
    #[serde(default)]
    pub recent_models: Vec<String>,
    #[serde(default)]
    pub recent_mmproj: Vec<String>,
    #[serde(default)]
    pub recent_drafts: Vec<String>,
    #[serde(default)]
    pub locale: Option<String>,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub drawer_height: Option<u16>,
    #[serde(default)]
    pub skip_close_confirmation: bool,
    #[serde(default)]
    pub last_binary_version: Option<String>,
    #[serde(default)]
    pub known_flags_snapshot: Vec<String>,
}

fn default_schema_version() -> u32 {
    STATE_SCHEMA_VERSION
}

fn default_theme() -> String {
    "system".to_string()
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            schema_version: STATE_SCHEMA_VERSION,
            launcher: LauncherConfig::default(),
            params: BTreeMap::new(),
            preserved_unsupported: BTreeMap::new(),
            recent_models: Vec::new(),
            recent_mmproj: Vec::new(),
            recent_drafts: Vec::new(),
            locale: None,
            theme: default_theme(),
            drawer_height: None,
            skip_close_confirmation: false,
            last_binary_version: None,
            known_flags_snapshot: Vec::new(),
        }
    }
}

/// Structured outcome when loading persisted application state with corrupt-file protection.
#[derive(Debug, Clone, PartialEq)]
pub enum StateLoadOutcome {
    Missing(AppState),
    Loaded(AppState),
    CorruptBackedUp {
        state: AppState,
        backup_path: PathBuf,
        error: String,
    },
}

impl AppState {
    /// Push a path to the front of a deduplicated recent-paths list.
    pub fn record_recent(list: &mut Vec<String>, path: &str) {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return;
        }
        list.retain(|p| p != trimmed);
        list.insert(0, trimmed.to_string());
        list.truncate(MAX_RECENT_PATHS);
    }

    /// Return a sanitized clone with all secret parameters (including `extra_args` and preserved flags)
    /// stripped before writing to disk.
    pub fn sanitized(&self, catalog: &Catalog) -> Self {
        let mut copy = self.clone();
        copy.params = strip_secrets(&copy.params, catalog);
        copy.preserved_unsupported = strip_secrets(&copy.preserved_unsupported, catalog);
        copy.launcher.extra_args =
            sanitize_extra_args(&copy.launcher.extra_args, catalog).unwrap_or_default();
        copy
    }

    /// Save sanitized state atomically to `<state_dir>/state.json` using a unique temp file.
    pub fn save_to_dir(&self, state_dir: &Path, catalog: &Catalog) -> io::Result<PathBuf> {
        fs::create_dir_all(state_dir)?;
        let target = state_dir.join("state.json");
        let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = state_dir.join(format!("state.json.{}.{}.tmp", std::process::id(), seq));
        let sanitized = self.sanitized(catalog);
        let json = serde_json::to_string_pretty(&sanitized)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(&tmp, json)?;
        if let Err(err) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        Ok(target)
    }

    /// Load state from `<state_dir>/state.json`, returning `AppState::default()` if absent.
    pub fn load_from_dir(state_dir: &Path) -> io::Result<Self> {
        let target = state_dir.join("state.json");
        if !target.is_file() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&target)?;
        let state: AppState = serde_json::from_str(&raw)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(state)
    }

    /// Load state from `<state_dir>/state.json`, backing up any corrupt file instead of discarding it.
    pub fn load_from_dir_with_backup(state_dir: &Path) -> io::Result<StateLoadOutcome> {
        let target = state_dir.join("state.json");
        if !target.is_file() {
            return Ok(StateLoadOutcome::Missing(Self::default()));
        }
        let raw = fs::read_to_string(&target)?;
        match serde_json::from_str::<AppState>(&raw) {
            Ok(state) => Ok(StateLoadOutcome::Loaded(state)),
            Err(err) => {
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let mut backup = state_dir.join(format!("state.json.corrupt.{ts}"));
                let mut suffix = 1u32;
                while backup.exists() {
                    backup = state_dir.join(format!("state.json.corrupt.{ts}-{suffix}"));
                    suffix += 1;
                }
                fs::rename(&target, &backup)?;
                Ok(StateLoadOutcome::CorruptBackedUp {
                    state: Self::default(),
                    backup_path: backup,
                    error: err.to_string(),
                })
            }
        }
    }
}

/// Named JSON preset format for explicit export/import.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetFile {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub launcher: LauncherConfig,
    #[serde(default)]
    pub params: ParamValues,
}

impl PresetFile {
    pub fn new(
        name: impl Into<String>,
        mut launcher: LauncherConfig,
        params: &ParamValues,
        catalog: &Catalog,
    ) -> Self {
        launcher.extra_args =
            sanitize_extra_args(&launcher.extra_args, catalog).unwrap_or_default();
        Self {
            format: PRESET_FORMAT.to_string(),
            version: STATE_SCHEMA_VERSION,
            name: name.into(),
            launcher,
            params: strip_secrets(params, catalog),
        }
    }

    pub fn save(&self, path: &Path, catalog: &Catalog) -> io::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let mut sanitized = self.clone();
        sanitized.params = strip_secrets(&sanitized.params, catalog);
        sanitized.launcher.extra_args =
            sanitize_extra_args(&sanitized.launcher.extra_args, catalog).unwrap_or_default();
        let json = serde_json::to_string_pretty(&sanitized)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let raw = fs::read_to_string(path)?;
        let preset: PresetFile = serde_json::from_str(&raw)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if preset.format != PRESET_FORMAT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unexpected preset format: {}", preset.format),
            ));
        }
        if preset.version > STATE_SCHEMA_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "preset version {} is newer than supported version {}",
                    preset.version, STATE_SCHEMA_VERSION
                ),
            ));
        }
        Ok(preset)
    }
}

/// Difference between saved/loaded parameters and the currently probed `llama` binary.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlagDiff {
    /// Non-empty flags present in saved state/preset that do not exist in the active catalog.
    pub unsupported: Vec<(String, ParamValue)>,
    /// Canonical flags newly available in the active catalog compared to `prev_known_flags`.
    pub newly_added: Vec<String>,
}

impl FlagDiff {
    pub fn is_empty(&self) -> bool {
        self.unsupported.is_empty() && self.newly_added.is_empty()
    }
}

/// Normalize saved params onto the active catalog's canonical flag names, returning
/// `(normalized_params, flag_diff)`.
pub fn reconcile_with_catalog(
    saved_params: &ParamValues,
    catalog: &Catalog,
    prev_known_flags: &[String],
) -> (ParamValues, FlagDiff) {
    let mut normalized = catalog.default_values();
    let mut unsupported = Vec::new();

    for (flag, value) in saved_params {
        if let Some(canonical) = catalog.resolve_flag(flag) {
            normalized.insert(canonical.to_string(), value.clone());
        } else if !value.is_empty() {
            unsupported.push((flag.clone(), value.clone()));
        }
    }

    let newly_added = if prev_known_flags.is_empty() {
        Vec::new()
    } else {
        let prev_set: HashSet<&str> = prev_known_flags.iter().map(|s| s.as_str()).collect();
        catalog
            .params
            .iter()
            .filter(|spec| !prev_set.contains(spec.canonical_flag.as_str()))
            .map(|spec| spec.canonical_flag.clone())
            .collect()
    };

    (
        normalized,
        FlagDiff {
            unsupported,
            newly_added,
        },
    )
}

/// Returns `true` if `flag` is a sensitive secret flag (hardcoded or marked `secret` in catalog).
pub fn is_secret_flag(flag: &str, catalog: &Catalog) -> bool {
    SECRET_FLAGS.contains(&flag) || catalog.get(flag).is_some_and(|spec| spec.secret)
}

/// Strip all secret flags from a parameter map.
pub fn strip_secrets(params: &ParamValues, catalog: &Catalog) -> ParamValues {
    params
        .iter()
        .filter(|(flag, _)| !is_secret_flag(flag, catalog))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Strip secret flags (including aliases and `--flag=value` forms) from raw `extra_args`.
///
/// Returns `Err` if `extra_args` cannot be parsed cleanly (e.g. unclosed quotes) so callers
/// never persist unparsed raw secrets to disk.
pub fn sanitize_extra_args(raw: &str, catalog: &Catalog) -> Result<String, String> {
    if raw.trim().is_empty() {
        return Ok(String::new());
    }
    let tokens = crate::command::split_extra_args(raw).map_err(|e| e.message)?;
    let mut kept = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.starts_with('-')
            && let Some((flag_part, _)) = tok.split_once('=')
            && is_secret_flag(flag_part, catalog)
        {
            i += 1;
            continue;
        }
        if is_secret_flag(tok, catalog) {
            i = (i + 2).min(tokens.len());
            continue;
        }
        kept.push(format_extra_arg_token(tok));
        i += 1;
    }
    Ok(kept.join(" "))
}

fn format_extra_arg_token(tok: &str) -> String {
    if tok.is_empty()
        || tok
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '\'')
    {
        format!("\"{}\"", tok.replace('"', "\\\""))
    } else {
        tok.to_string()
    }
}

/// Resolve the application state directory:
/// 1. Explicit CLI `--state-dir`
/// 2. `LLAMABAY_STATE_DIR` environment variable
/// 3. OS-standard config/data directory via `directories`
/// 4. Fallback to system temp dir
pub fn resolve_state_dir(cli_override: Option<&Path>) -> PathBuf {
    if let Some(dir) = cli_override {
        return dir.to_path_buf();
    }
    if let Ok(env_dir) = std::env::var("LLAMABAY_STATE_DIR")
        && !env_dir.trim().is_empty()
    {
        return PathBuf::from(env_dir.trim());
    }
    if let Some(proj) = ProjectDirs::from("io.github", "Mothanburg", "llamabay") {
        return proj.config_dir().to_path_buf();
    }
    std::env::temp_dir().join("llamabay")
}
