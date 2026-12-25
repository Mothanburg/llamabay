//! Editing configuration state, probed catalog, draft [`LaunchPlan`], GGUF inspection cache,
//! and background task generation counters.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use llamabay_core::binary::{BinaryInfo, DeviceInfo};
use llamabay_core::catalog::{Catalog, ParamSpec};
use llamabay_core::gguf::{GgufSummary, ModelInspection};
use llamabay_core::plan::LaunchPlan;
use llamabay_core::state::{AppState, FlagDiff};
use llamabay_core::validator::{ValidateOptions, resolve_relative};

pub type ModelCacheKey = (u64, Option<SystemTime>);

pub struct EditorState {
    pub state_dir: PathBuf,
    pub app_state: AppState,
    pub binary_info: Option<BinaryInfo>,
    pub probe_error: Option<String>,
    pub catalog: Catalog,
    pub flag_diff: FlagDiff,
    pub draft_plan: LaunchPlan,
    pub gguf_summary: Option<GgufSummary>,
    pub sibling_mmproj: Vec<PathBuf>,
    pub model_cache: HashMap<PathBuf, (ModelCacheKey, ModelInspection)>,
    pub cached_devices: Vec<DeviceInfo>,

    pub probe_gen: u64,
    pub probe_cancel: Option<Arc<AtomicBool>>,
    pub model_gen: u64,
    pub validate_gen: u64,
    pub save_gen: u64,
    pub devices_gen: u64,
    pub dirty_save: bool,
    pub last_save_error: Option<String>,
}

impl EditorState {
    pub fn new(state_dir: PathBuf, app_state: AppState) -> Self {
        let catalog = Catalog::empty();
        let draft_plan = LaunchPlan::build(
            None,
            &app_state.launcher.executable,
            app_state.launcher.subcommand_override.as_deref(),
            &app_state.launcher.working_dir,
            &catalog,
            &app_state.params,
            &app_state.launcher.extra_args,
            ValidateOptions {
                check_port: false,
                check_paths: false,
            },
        );
        Self {
            state_dir,
            app_state,
            binary_info: None,
            probe_error: None,
            catalog,
            flag_diff: FlagDiff::default(),
            draft_plan,
            gguf_summary: None,
            sibling_mmproj: Vec::new(),
            model_cache: HashMap::new(),
            cached_devices: Vec::new(),
            probe_gen: 0,
            probe_cancel: None,
            model_gen: 0,
            validate_gen: 0,
            save_gen: 0,
            devices_gen: 0,
            dirty_save: false,
            last_save_error: None,
        }
    }

    /// Recompute the draft `LaunchPlan` synchronously using pure in-memory checks (zero disk/port I/O).
    pub fn recompute_plan_fast(&mut self) {
        self.draft_plan = LaunchPlan::build(
            self.binary_info.as_ref(),
            &self.app_state.launcher.executable,
            self.app_state.launcher.subcommand_override.as_deref(),
            &self.app_state.launcher.working_dir,
            &self.catalog,
            &self.app_state.params,
            &self.app_state.launcher.extra_args,
            ValidateOptions {
                check_port: false,
                check_paths: false,
            },
        );
    }

    /// Recompute the draft `LaunchPlan` with full path & port checks (used in synchronous tests/fixtures).
    #[cfg(all(test, feature = "test-support"))]
    pub fn recompute_plan_full(&mut self, check_port: bool) {
        self.draft_plan = LaunchPlan::build(
            self.binary_info.as_ref(),
            &self.app_state.launcher.executable,
            self.app_state.launcher.subcommand_override.as_deref(),
            &self.app_state.launcher.working_dir,
            &self.catalog,
            &self.app_state.params,
            &self.app_state.launcher.extra_args,
            ValidateOptions {
                check_port,
                check_paths: true,
            },
        );
    }

    pub fn cancel_active_probe(&mut self) {
        if let Some(cancel) = self.probe_cancel.take() {
            cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn get_param_text(&self, flag: &str) -> String {
        let key = self.catalog.resolve_flag(flag).unwrap_or(flag);
        self.app_state
            .params
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    }

    pub fn is_param_modified(&self, spec: &ParamSpec) -> bool {
        let current = self.app_state.params.get(&spec.canonical_flag);
        match (&spec.initial, current) {
            (None, None) => false,
            (None, Some(v)) => !v.is_empty(),
            (Some(init), None) => !init.is_empty(),
            (Some(init), Some(cur)) => init != cur,
        }
    }

    /// Resolve the configured `--model` path relative to `draft_plan.working_dir` (expanding `~/`).
    pub fn resolved_model_path(&self) -> Option<PathBuf> {
        let raw = self.get_param_text("--model");
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        Some(resolve_relative(trimmed, &self.draft_plan.working_dir))
    }
}
