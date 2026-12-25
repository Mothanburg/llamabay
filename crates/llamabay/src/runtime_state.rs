//! Active server process runtime state, immutable running [`LaunchPlan`] snapshot, and
//! version-synced log cache backed by [`LlamaServerRunner`]'s single ring buffer.

use llamabay_core::plan::LaunchPlan;
use llamabay_core::runner::{LlamaServerRunner, ServerState};

pub struct RuntimeState {
    pub runner: LlamaServerRunner,
    pub server_state: ServerState,
    pub server_pid: Option<u32>,
    pub active_run_id: u64,
    pub active_plan: Option<LaunchPlan>,
    pub logs: Vec<String>,
    pub seen_log_version: u64,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeState {
    pub fn new() -> Self {
        Self {
            runner: LlamaServerRunner::new(),
            server_state: ServerState::Stopped,
            server_pid: None,
            active_run_id: 0,
            active_plan: None,
            logs: Vec::new(),
            seen_log_version: 0,
        }
    }

    /// Synchronize the rendered log snapshot only when the runner's ring buffer version changed.
    /// Returns `true` if new lines arrived.
    pub fn sync_logs_if_changed(&mut self) -> bool {
        let version = self.runner.log_version();
        if version == self.seen_log_version {
            return false;
        }
        let (ver, lines) = self.runner.logs_snapshot_with_version();
        self.seen_log_version = ver;
        self.logs = lines;
        true
    }

    pub fn clear_logs(&mut self) {
        self.runner.clear_logs();
        self.logs.clear();
        self.seen_log_version = self.runner.log_version();
    }
}
