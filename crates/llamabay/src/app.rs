//! Central `LlamaBayApp` entity coordinating core domain logic, process supervision, and GPUI views.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::resizable::{resizable_panel, v_resizable};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, Render,
    ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Window, actions, div,
    px,
};

use llamabay_core::binary::{
    BinaryInfo, BinaryMode, DeviceInfo, detect_default_binary, probe_binary, resolve_executable,
};
use llamabay_core::catalog::{Catalog, ParamSpec, ParamValue, ParamValues};
use llamabay_core::command::{
    EndpointInfo, build_argv, extract_endpoint_urls, format_command_bash, format_command_powershell,
};
use llamabay_core::gguf::{GgufSummary, find_sibling_mmproj, read_gguf_summary};
use llamabay_core::i18n;
use llamabay_core::overlay::{EmitPolicy, GroupId, WidgetKind};
use llamabay_core::runner::{LaunchRequest, LlamaServerRunner, RunnerEvent, ServerState};
use llamabay_core::state::{AppState, FlagDiff, PresetFile, reconcile_with_catalog};
use llamabay_core::validator::{ValidateOptions, ValidationReport, validate_launch};

use crate::theme::{AppThemeMode, canvas_bg};

actions!(
    llamabay,
    [StartServer, StopServer, FocusSearch, ClearLogs, CopyCommand]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamFilter {
    All,
    Modified,
    Warnings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerTab {
    Logs,
    Command,
    StatusApi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Bash,
    PowerShell,
}

pub struct LlamaBayApp {
    pub(crate) focus_handle: FocusHandle,
    pub(crate) state_dir: PathBuf,
    pub(crate) app_state: AppState,
    pub(crate) binary_info: Option<BinaryInfo>,
    pub(crate) probe_error: Option<String>,
    pub(crate) catalog: Catalog,
    pub(crate) flag_diff: FlagDiff,
    pub(crate) validation: ValidationReport,
    pub(crate) endpoint: EndpointInfo,
    pub(crate) command_bash: String,
    pub(crate) command_powershell: String,
    pub(crate) gguf_summary: Option<GgufSummary>,
    pub(crate) sibling_mmproj: Vec<PathBuf>,
    pub(crate) cached_devices: Vec<DeviceInfo>,

    pub(crate) runner: LlamaServerRunner,
    pub(crate) server_state: ServerState,
    pub(crate) server_pid: Option<u32>,
    pub(crate) logs: Vec<String>,
    pub(crate) auto_scroll: bool,
    pub(crate) log_filter_input: Entity<InputState>,
    pub(crate) log_filter_query: String,
    pub(crate) log_scroll: ScrollHandle,
    pub(crate) main_scroll: ScrollHandle,

    pub(crate) theme_mode: AppThemeMode,
    pub(crate) locale: String,
    pub(crate) search_input: Entity<InputState>,
    pub(crate) search_query: String,
    pub(crate) filter_mode: ParamFilter,
    pub(crate) expanded_groups: HashSet<GroupId>,
    pub(crate) pre_search_expanded: Option<HashSet<GroupId>>,
    pub(crate) drawer_tab: DrawerTab,
    pub(crate) shell_kind: ShellKind,
    pub(crate) drawer_visible: bool,

    pub(crate) exec_input: Entity<InputState>,
    pub(crate) workdir_input: Entity<InputState>,
    pub(crate) model_input: Entity<InputState>,
    pub(crate) extra_args_input: Entity<InputState>,
    pub(crate) param_inputs: HashMap<String, Entity<InputState>>,
    pub(crate) param_sliders: HashMap<String, Entity<SliderState>>,
    pub(crate) syncing_inputs: bool,
    pub(crate) _subscriptions: Vec<Subscription>,
}

impl LlamaBayApp {
    pub fn new(
        state_dir: PathBuf,
        initial_state: AppState,
        startup_preset: Option<(PathBuf, PresetFile)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut app = Self::build_skeleton(state_dir, initial_state, window, cx);
        app.theme_mode.apply(window, cx);

        let pending_params = if let Some((_, preset)) = startup_preset {
            if !preset.launcher.executable.trim().is_empty() {
                app.app_state.launcher.executable = preset.launcher.executable;
            }
            app.app_state.launcher.subcommand_override = preset.launcher.subcommand_override;
            app.app_state.launcher.working_dir = preset.launcher.working_dir;
            app.app_state.launcher.extra_args = preset.launcher.extra_args;
            Some(preset.params)
        } else {
            None
        };

        // Initial binary probe (target executable first, then auto-detect on PATH).
        let saved_exe = app.app_state.launcher.executable.trim().to_string();
        if !saved_exe.is_empty() {
            app.reprobe_binary_with_params(pending_params, window, cx);
        } else if let Some((info, help_text)) = detect_default_binary() {
            app.app_state.launcher.executable = info.executable.display().to_string();
            let params_to_reconcile =
                pending_params.unwrap_or_else(|| app.app_state.params.clone());
            app.apply_probed_binary(info, &help_text, &params_to_reconcile, window, cx);
        } else {
            if let Some(params) = pending_params {
                app.app_state.params = params;
            }
            app.sync_launcher_inputs(window, cx);
            app.inspect_current_model();
            app.recompute_derived_state();
        }

        app.focus_handle.focus(window, cx);
        app.spawn_runner_poller(window, cx);
        app
    }

    #[cfg(all(test, feature = "test-support"))]
    pub fn new_with_help_fixture(
        state_dir: PathBuf,
        help_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut app = Self::build_skeleton(state_dir, AppState::default(), window, cx);
        let info = BinaryInfo {
            executable: PathBuf::from("/usr/local/bin/llama"),
            mode: BinaryMode::UnifiedSubcommand("serve".into()),
            version_raw: "version: 1.2.0-dev (build 13499)".into(),
            version_short: "1.2.0-dev (build 13499)".into(),
        };
        app.app_state.launcher.executable = info.executable.display().to_string();
        let initial_params = app.app_state.params.clone();
        app.apply_probed_binary(info, help_text, &initial_params, window, cx);
        app.focus_handle.focus(window, cx);
        app
    }

    fn build_skeleton(
        state_dir: PathBuf,
        app_state: AppState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme_mode = AppThemeMode::parse(&app_state.theme);
        let locale = i18n::current_locale();

        let exec_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder(i18n::tr("launcher.executable_placeholder"));
            if !app_state.launcher.executable.is_empty() {
                s.set_value(app_state.launcher.executable.clone(), window, cx);
            }
            s
        });
        let workdir_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder(i18n::tr("launcher.working_dir_placeholder"));
            if !app_state.launcher.working_dir.is_empty() {
                s.set_value(app_state.launcher.working_dir.clone(), window, cx);
            }
            s
        });
        let initial_model = app_state
            .params
            .get("--model")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let model_input = cx.new(|cx| {
            let mut s =
                InputState::new(window, cx).placeholder(i18n::tr("launcher.model_placeholder"));
            if !initial_model.is_empty() {
                s.set_value(initial_model, window, cx);
            }
            s
        });
        let extra_args_input = cx.new(|cx| {
            let mut s =
                InputState::new(window, cx).placeholder(i18n::tr("browser.extra_args_placeholder"));
            if !app_state.launcher.extra_args.is_empty() {
                s.set_value(app_state.launcher.extra_args.clone(), window, cx);
            }
            s
        });
        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n::tr("browser.search_placeholder"))
        });
        let log_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n::tr("drawer.log_filter_placeholder"))
        });

        let mut subscriptions = Vec::new();

        subscriptions.push(
            cx.subscribe_in(&exec_input, window, |this, state, ev, window, cx| {
                if this.syncing_inputs {
                    return;
                }
                match ev {
                    InputEvent::Change => {
                        this.app_state.launcher.executable = state.read(cx).value().to_string();
                        this.binary_info = None;
                        this.probe_error = None;
                        this.recompute_derived_state();
                        this.save_state_quietly();
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } | InputEvent::Blur
                        if this.binary_info.is_none()
                            && !this.app_state.launcher.executable.trim().is_empty() =>
                    {
                        this.reprobe_binary(window, cx);
                    }
                    _ => {}
                }
            }),
        );

        subscriptions.push(
            cx.subscribe_in(&workdir_input, window, |this, state, ev, _, cx| {
                if this.syncing_inputs {
                    return;
                }
                if matches!(ev, InputEvent::Change) {
                    this.app_state.launcher.working_dir = state.read(cx).value().to_string();
                    this.recompute_derived_state();
                    this.save_state_quietly();
                    cx.notify();
                }
            }),
        );

        subscriptions.push(
            cx.subscribe_in(&model_input, window, |this, state, ev, window, cx| {
                if this.syncing_inputs {
                    return;
                }
                match ev {
                    InputEvent::Change => {
                        let path = state.read(cx).value().to_string();
                        this.set_model_path(path, window, cx);
                    }
                    InputEvent::PressEnter { .. } | InputEvent::Blur => {
                        let path = state.read(cx).value().trim().to_string();
                        if !path.is_empty() && Path::new(&path).is_file() {
                            AppState::record_recent(&mut this.app_state.recent_models, &path);
                            this.save_state_quietly();
                            cx.notify();
                        }
                    }
                    _ => {}
                }
            }),
        );

        subscriptions.push(
            cx.subscribe_in(&extra_args_input, window, |this, state, ev, _, cx| {
                if this.syncing_inputs {
                    return;
                }
                if matches!(ev, InputEvent::Change) {
                    this.app_state.launcher.extra_args = state.read(cx).value().to_string();
                    this.recompute_derived_state();
                    this.save_state_quietly();
                    cx.notify();
                }
            }),
        );

        subscriptions.push(
            cx.subscribe_in(&search_input, window, |this, state, ev, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let q = state.read(cx).value().to_string();
                    this.update_search_query(q);
                    cx.notify();
                }
            }),
        );

        subscriptions.push(
            cx.subscribe_in(&log_filter_input, window, |this, state, ev, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.log_filter_query = state.read(cx).value().to_string();
                    cx.notify();
                }
            }),
        );

        let expanded_groups: HashSet<GroupId> = GroupId::ALL
            .iter()
            .copied()
            .filter(|g| g.default_expanded())
            .collect();

        let catalog = Catalog::empty();
        let endpoint = extract_endpoint_urls(&app_state.params, &catalog);

        Self {
            focus_handle: cx.focus_handle(),
            state_dir,
            app_state,
            binary_info: None,
            probe_error: None,
            catalog,
            flag_diff: FlagDiff::default(),
            validation: ValidationReport::default(),
            endpoint,
            command_bash: String::new(),
            command_powershell: String::new(),
            gguf_summary: None,
            sibling_mmproj: Vec::new(),
            cached_devices: Vec::new(),
            runner: LlamaServerRunner::new(),
            server_state: ServerState::Stopped,
            server_pid: None,
            logs: Vec::new(),
            auto_scroll: true,
            log_filter_input,
            log_filter_query: String::new(),
            log_scroll: ScrollHandle::new(),
            main_scroll: ScrollHandle::new(),
            theme_mode,
            locale,
            search_input,
            search_query: String::new(),
            filter_mode: ParamFilter::All,
            expanded_groups,
            pre_search_expanded: None,
            drawer_tab: DrawerTab::Logs,
            shell_kind: if cfg!(windows) {
                ShellKind::PowerShell
            } else {
                ShellKind::Bash
            },
            drawer_visible: true,
            exec_input,
            workdir_input,
            model_input,
            extra_args_input,
            param_inputs: HashMap::new(),
            param_sliders: HashMap::new(),
            syncing_inputs: false,
            _subscriptions: subscriptions,
        }
    }

    fn spawn_runner_poller(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let keep_going = this
                    .update_in(cx, |app, window, cx| {
                        let events = app.runner.drain_events();
                        if events.is_empty() {
                            return;
                        }
                        for ev in events {
                            match ev {
                                RunnerEvent::StateChanged(st) => {
                                    app.server_state = st;
                                }
                                RunnerEvent::LogLine(line) => {
                                    if app.logs.len() >= llamabay_core::runner::MAX_LOG_LINES {
                                        app.logs.remove(0);
                                    }
                                    app.logs.push(line);
                                    if app.auto_scroll {
                                        app.log_scroll.scroll_to_bottom();
                                    }
                                }
                                RunnerEvent::Pid(pid) => {
                                    app.server_pid = Some(pid);
                                }
                                RunnerEvent::HealthReady(url) => {
                                    app.server_state = ServerState::Running;
                                    window.push_notification(
                                        Notification::success(format!(
                                            "{} — {url}",
                                            i18n::tr("status.running")
                                        )),
                                        cx,
                                    );
                                }
                                RunnerEvent::HealthTimeout => {
                                    app.server_state = ServerState::Running;
                                    window.push_notification(
                                        Notification::warning(i18n::tr("status.running")),
                                        cx,
                                    );
                                }
                                RunnerEvent::Exited(code) => {
                                    app.server_pid = None;
                                    if let Some(c) = code
                                        && c != 0
                                        && matches!(app.server_state, ServerState::Failed(_))
                                    {
                                        window.push_notification(
                                            Notification::error(format!(
                                                "{} (exit {c})",
                                                i18n::tr("status.failed")
                                            )),
                                            cx,
                                        );
                                    }
                                }
                            }
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    /// Probe the currently configured executable and rebuild the parameter catalog.
    pub fn reprobe_binary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reprobe_binary_with_params(None, window, cx);
    }

    pub(crate) fn reprobe_binary_with_params(
        &mut self,
        params_override: Option<ParamValues>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let exe_text = self.app_state.launcher.executable.trim().to_string();
        let Some(path) = resolve_executable(&exe_text) else {
            self.binary_info = None;
            self.probe_error = Some(i18n::tr("header.no_binary"));
            if let Some(params) = params_override {
                self.app_state.params = params;
            }
            self.sync_launcher_inputs(window, cx);
            self.inspect_current_model();
            self.recompute_derived_state();
            cx.notify();
            return;
        };

        let sub_override = self.app_state.launcher.subcommand_override.as_deref();
        match probe_binary(&path, sub_override) {
            Ok((info, help_text)) => {
                self.probe_error = None;
                let source_params =
                    params_override.unwrap_or_else(|| self.app_state.params.clone());
                self.apply_probed_binary(info, &help_text, &source_params, window, cx);
            }
            Err(err) => {
                self.binary_info = None;
                self.probe_error = Some(err.message);
                if let Some(params) = params_override {
                    self.app_state.params = params;
                }
                self.sync_launcher_inputs(window, cx);
                self.inspect_current_model();
                self.recompute_derived_state();
                cx.notify();
            }
        }
    }

    pub(crate) fn apply_probed_binary(
        &mut self,
        info: BinaryInfo,
        help_text: &str,
        source_params: &ParamValues,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let catalog = Catalog::from_help(help_text);
        let (normalized, diff) = reconcile_with_catalog(
            source_params,
            &catalog,
            &self.app_state.known_flags_snapshot,
        );

        self.app_state.params = normalized;
        self.app_state.last_binary_version = Some(info.version_short.clone());
        self.app_state.known_flags_snapshot = catalog.canonical_flags();
        self.binary_info = Some(info);
        self.catalog = catalog;
        self.flag_diff = diff;

        // Drop stale lazy input caches so controls re-sync cleanly to reconciled values.
        self.param_inputs.clear();
        self.param_sliders.clear();

        self.sync_launcher_inputs(window, cx);
        self.inspect_current_model();
        self.recompute_derived_state();
        self.save_state_quietly();
        cx.notify();
    }

    pub(crate) fn sync_launcher_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.syncing_inputs = true;
        let exe = self.app_state.launcher.executable.clone();
        let workdir = self.app_state.launcher.working_dir.clone();
        let extra = self.app_state.launcher.extra_args.clone();
        let model = self.get_param_text("--model");

        self.exec_input
            .update(cx, |s, cx| s.set_value(exe, window, cx));
        self.workdir_input
            .update(cx, |s, cx| s.set_value(workdir, window, cx));
        self.extra_args_input
            .update(cx, |s, cx| s.set_value(extra, window, cx));
        self.model_input
            .update(cx, |s, cx| s.set_value(model, window, cx));
        self.syncing_inputs = false;
    }

    pub(crate) fn recompute_derived_state(&mut self) {
        self.validation = validate_launch(
            &self.app_state.launcher.executable,
            &self.app_state.launcher.working_dir,
            &self.catalog,
            &self.app_state.params,
            &self.app_state.launcher.extra_args,
            ValidateOptions {
                check_port: !self.runner.is_active(),
                check_paths: true,
            },
        );
        self.endpoint = extract_endpoint_urls(&self.app_state.params, &self.catalog);

        let effective_bin = self.binary_info.clone().unwrap_or_else(|| BinaryInfo {
            executable: PathBuf::from(if self.app_state.launcher.executable.trim().is_empty() {
                "llama-server"
            } else {
                self.app_state.launcher.executable.trim()
            }),
            mode: match self.app_state.launcher.subcommand_override.as_deref() {
                Some(s) if !s.trim().is_empty() && !s.eq_ignore_ascii_case("none") => {
                    BinaryMode::UnifiedSubcommand(s.trim().to_string())
                }
                _ => BinaryMode::Standalone,
            },
            version_raw: String::new(),
            version_short: String::new(),
        });

        match build_argv(
            &effective_bin,
            &self.catalog,
            &self.app_state.params,
            &self.app_state.launcher.extra_args,
        ) {
            Ok(argv) => {
                self.command_bash = format_command_bash(&argv);
                self.command_powershell = format_command_powershell(&argv);
            }
            Err(err) => {
                let msg = format!("# {}", err.message);
                self.command_bash = msg.clone();
                self.command_powershell = msg;
            }
        }
    }

    pub(crate) fn get_param_text(&self, flag: &str) -> String {
        let key = self.catalog.resolve_flag(flag).unwrap_or(flag);
        self.app_state
            .params
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    }

    pub(crate) fn is_param_modified(&self, spec: &ParamSpec) -> bool {
        let current = self.app_state.params.get(&spec.canonical_flag);
        match (&spec.initial, current) {
            (None, None) => false,
            (None, Some(v)) => !v.is_empty(),
            (Some(init), None) => !init.is_empty(),
            (Some(init), Some(cur)) => init != cur,
        }
    }

    pub(crate) fn set_param_value(
        &mut self,
        canonical_flag: &str,
        value: Option<ParamValue>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match value {
            Some(v) if !v.is_empty() || matches!(v, ParamValue::Bool(_)) => {
                self.app_state
                    .params
                    .insert(canonical_flag.to_string(), v.clone());
                if canonical_flag == "--model"
                    && let Some(p) = v.as_str()
                {
                    self.syncing_inputs = true;
                    self.model_input
                        .update(cx, |s, cx| s.set_value(p.to_string(), window, cx));
                    self.syncing_inputs = false;
                    self.inspect_current_model();
                }
            }
            _ => {
                self.app_state.params.remove(canonical_flag);
                if canonical_flag == "--model" {
                    self.syncing_inputs = true;
                    self.model_input
                        .update(cx, |s, cx| s.set_value(String::new(), window, cx));
                    self.syncing_inputs = false;
                    self.gguf_summary = None;
                    self.sibling_mmproj.clear();
                }
            }
        }

        self.recompute_derived_state();
        self.save_state_quietly();
        cx.notify();
    }

    pub(crate) fn set_model_path(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model_flag = self
            .catalog
            .resolve_flag("--model")
            .unwrap_or("--model")
            .to_string();
        let trimmed = path.trim().to_string();
        if trimmed.is_empty() {
            self.app_state.params.remove(&model_flag);
            self.gguf_summary = None;
            self.sibling_mmproj.clear();
        } else {
            self.app_state
                .params
                .insert(model_flag.clone(), ParamValue::Text(trimmed.clone()));
            self.inspect_current_model();
        }
        // Keep the param row input synced if already instantiated
        if let Some(inp) = self.param_inputs.get(&model_flag).cloned() {
            self.syncing_inputs = true;
            inp.update(cx, |s, cx| s.set_value(trimmed, window, cx));
            self.syncing_inputs = false;
        }
        self.recompute_derived_state();
        self.save_state_quietly();
        cx.notify();
    }

    pub(crate) fn apply_mmproj_path(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mmproj_flag = self
            .catalog
            .resolve_flag("--mmproj")
            .unwrap_or("--mmproj")
            .to_string();
        let text = path.display().to_string();
        self.set_param_value(
            &mmproj_flag,
            Some(ParamValue::Text(text.clone())),
            window,
            cx,
        );
        if let Some(inp) = self.param_inputs.get(&mmproj_flag).cloned() {
            self.syncing_inputs = true;
            inp.update(cx, |s, cx| s.set_value(text, window, cx));
            self.syncing_inputs = false;
        }
    }

    pub(crate) fn inspect_current_model(&mut self) {
        let model_path_str = self.get_param_text("--model");
        if model_path_str.is_empty() {
            self.gguf_summary = None;
            self.sibling_mmproj.clear();
            return;
        }
        let path = PathBuf::from(&model_path_str);
        if path.is_file() {
            self.gguf_summary = read_gguf_summary(&path).ok();
            self.sibling_mmproj = find_sibling_mmproj(&path);
        } else {
            self.gguf_summary = None;
            self.sibling_mmproj.clear();
        }
    }

    pub(crate) fn reset_param(
        &mut self,
        canonical_flag: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let init = self
            .catalog
            .get(canonical_flag)
            .and_then(|s| s.initial.clone());
        match &init {
            Some(v) => {
                self.app_state
                    .params
                    .insert(canonical_flag.to_string(), v.clone());
            }
            None => {
                self.app_state.params.remove(canonical_flag);
            }
        }
        if let Some(inp) = self.param_inputs.get(canonical_flag).cloned() {
            let text = init
                .as_ref()
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            self.syncing_inputs = true;
            inp.update(cx, |s, cx| s.set_value(text, window, cx));
            self.syncing_inputs = false;
        }
        if let Some(sl) = self.param_sliders.get(canonical_flag).cloned() {
            let default_num = self
                .catalog
                .get(canonical_flag)
                .and_then(|s| s.default_display.as_deref())
                .and_then(|d| d.parse::<f32>().ok())
                .unwrap_or(0.0);
            sl.update(cx, |s, cx| {
                s.set_value(SliderValue::Single(default_num), window, cx);
            });
        }
        if canonical_flag == "--model" {
            self.syncing_inputs = true;
            self.model_input
                .update(cx, |s, cx| s.set_value(String::new(), window, cx));
            self.syncing_inputs = false;
            self.gguf_summary = None;
            self.sibling_mmproj.clear();
        }
        self.recompute_derived_state();
        self.save_state_quietly();
        cx.notify();
    }

    pub(crate) fn reset_group(
        &mut self,
        group: GroupId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let flags: Vec<String> = self
            .catalog
            .params_in_group(group)
            .into_iter()
            .map(|p| p.canonical_flag.clone())
            .collect();
        for f in flags {
            self.reset_param(&f, window, cx);
        }
    }

    pub(crate) fn reset_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.app_state.params = self.catalog.default_values();
        self.app_state.launcher.extra_args.clear();
        self.param_inputs.clear();
        self.param_sliders.clear();
        self.flag_diff.unsupported.clear();
        self.sync_launcher_inputs(window, cx);
        self.inspect_current_model();
        self.recompute_derived_state();
        self.save_state_quietly();
        cx.notify();
    }

    pub(crate) fn update_search_query(&mut self, query: String) {
        let was_empty = self.search_query.trim().is_empty();
        let now_empty = query.trim().is_empty();
        self.search_query = query;

        if was_empty && !now_empty {
            self.pre_search_expanded = Some(self.expanded_groups.clone());
        }

        if now_empty {
            if let Some(prev) = self.pre_search_expanded.take() {
                self.expanded_groups = prev;
            }
        } else {
            let q = self.search_query.trim().to_ascii_lowercase();
            let matching_groups: HashSet<GroupId> = self
                .catalog
                .params
                .iter()
                .filter(|p| p.matches_query(&q))
                .map(|p| p.group)
                .collect();
            self.expanded_groups = matching_groups;
        }
    }

    pub(crate) fn ensure_param_input(
        &mut self,
        spec: &ParamSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(existing) = self.param_inputs.get(&spec.canonical_flag) {
            return existing.clone();
        }
        let flag = spec.canonical_flag.clone();
        let placeholder = spec
            .default_display
            .as_deref()
            .map(|d| i18n::tr_fmt("browser.default_prefix", &[("value", d)]))
            .unwrap_or_else(|| spec.canonical_flag.clone());
        let initial_text = self
            .app_state
            .params
            .get(&flag)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let is_secret = spec.widget == WidgetKind::Password || spec.secret;

        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(placeholder);
            if is_secret {
                s = s.masked(true);
            }
            if !initial_text.is_empty() {
                s.set_value(initial_text, window, cx);
            }
            s
        });

        let flag_for_sub = flag.clone();
        let sub = cx.subscribe_in(&input, window, move |this, state, ev, window, cx| {
            if this.syncing_inputs {
                return;
            }
            if matches!(ev, InputEvent::Change) {
                let text = state.read(cx).value().to_string();
                let val = if text.trim().is_empty() {
                    None
                } else {
                    Some(ParamValue::Text(text))
                };
                this.set_param_value(&flag_for_sub, val, window, cx);
            }
        });
        self._subscriptions.push(sub);
        self.param_inputs.insert(flag, input.clone());
        input
    }

    pub(crate) fn ensure_param_slider(
        &mut self,
        spec: &ParamSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SliderState> {
        if let Some(existing) = self.param_sliders.get(&spec.canonical_flag) {
            return existing.clone();
        }
        let flag = spec.canonical_flag.clone();
        let min = spec.min.unwrap_or(0.0) as f32;
        let max = spec.max.unwrap_or(1.0) as f32;
        let step = spec.step.unwrap_or(0.05) as f32;
        let decimals = spec.decimals as usize;
        let current = self
            .app_state
            .params
            .get(&flag)
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<f32>().ok())
            .or_else(|| {
                spec.default_display
                    .as_deref()
                    .and_then(|d| d.parse::<f32>().ok())
            })
            .unwrap_or(min)
            .clamp(min, max);

        let slider = cx.new(|_| {
            SliderState::new()
                .min(min)
                .max(max)
                .step(step)
                .default_value(SliderValue::Single(current))
        });

        let flag_for_sub = flag.clone();
        let sub = cx.subscribe_in(&slider, window, move |this, _state, ev, window, cx| {
            let SliderEvent::Change(val) = ev else {
                return;
            };
            let num = val.start();
            let formatted = format!("{num:.decimals$}");
            this.set_param_value(&flag_for_sub, Some(ParamValue::Text(formatted)), window, cx);
        });
        self._subscriptions.push(sub);
        self.param_sliders.insert(flag, slider.clone());
        slider
    }

    pub(crate) fn start_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Idempotent guard: ignore duplicate start triggers (e.g. repeated F5) while active.
        if self.runner.is_active()
            || matches!(
                self.server_state,
                ServerState::Starting | ServerState::Running | ServerState::Stopping
            )
        {
            return;
        }

        self.recompute_derived_state();
        if !self.validation.is_ok() {
            self.drawer_visible = true;
            self.drawer_tab = DrawerTab::StatusApi;
            if let Some(first) = self.validation.errors.first() {
                window.push_notification(Notification::error(first.message.clone()), cx);
            }
            cx.notify();
            return;
        }

        let Some(binary) = self.binary_info.clone() else {
            window.push_notification(Notification::error(i18n::tr("header.no_binary")), cx);
            return;
        };
        let resolved_exe = resolve_executable(self.app_state.launcher.executable.trim());
        if resolved_exe.as_deref() != Some(binary.executable.as_path()) {
            self.binary_info = None;
            window.push_notification(Notification::error(i18n::tr("header.no_binary")), cx);
            cx.notify();
            return;
        }

        let argv = match build_argv(
            &binary,
            &self.catalog,
            &self.app_state.params,
            &self.app_state.launcher.extra_args,
        ) {
            Ok(a) => a,
            Err(err) => {
                window.push_notification(Notification::error(err.message), cx);
                return;
            }
        };

        let mut req = LaunchRequest::new(argv);
        let wd = self.app_state.launcher.working_dir.trim();
        if !wd.is_empty() {
            req.working_dir = Some(PathBuf::from(wd));
        }
        req.health_url = Some(self.endpoint.health_url.clone());
        req.web_url = Some(self.endpoint.web_url.clone());

        self.logs.clear();
        self.runner.clear_logs();
        self.drawer_visible = true;
        self.drawer_tab = DrawerTab::Logs;

        match self.runner.start(req) {
            Ok(pid) => {
                self.server_pid = Some(pid);
                self.server_state = ServerState::Starting;
                let model = self.get_param_text("--model");
                if !model.is_empty() {
                    AppState::record_recent(&mut self.app_state.recent_models, &model);
                }
                let mmproj = self.get_param_text("--mmproj");
                if !mmproj.is_empty() {
                    AppState::record_recent(&mut self.app_state.recent_mmproj, &mmproj);
                }
                let draft = self.get_param_text("--model-draft");
                if !draft.is_empty() {
                    AppState::record_recent(&mut self.app_state.recent_drafts, &draft);
                }
                self.save_state_quietly();
            }
            Err(err) => {
                self.server_state = ServerState::Failed(err.clone());
                window.push_notification(Notification::error(err), cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn stop_server(&mut self, cx: &mut Context<Self>) {
        self.runner.stop();
        self.server_state = ServerState::Stopped;
        self.server_pid = None;
        self.recompute_derived_state();
        cx.notify();
    }

    pub(crate) fn toggle_locale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = if self.locale == "zh-CN" {
            "en"
        } else {
            "zh-CN"
        };
        i18n::set_locale(next);
        self.locale = next.to_string();
        self.app_state.locale = Some(self.locale.clone());
        self.refresh_input_placeholders(window, cx);
        self.recompute_derived_state();
        self.save_state_quietly();
        cx.notify();
    }

    pub(crate) fn refresh_input_placeholders(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.exec_input.update(cx, |s, cx| {
            s.set_placeholder(i18n::tr("launcher.executable_placeholder"), window, cx);
        });
        self.workdir_input.update(cx, |s, cx| {
            s.set_placeholder(i18n::tr("launcher.working_dir_placeholder"), window, cx);
        });
        self.model_input.update(cx, |s, cx| {
            s.set_placeholder(i18n::tr("launcher.model_placeholder"), window, cx);
        });
        self.extra_args_input.update(cx, |s, cx| {
            s.set_placeholder(i18n::tr("browser.extra_args_placeholder"), window, cx);
        });
        self.search_input.update(cx, |s, cx| {
            s.set_placeholder(i18n::tr("browser.search_placeholder"), window, cx);
        });
        self.log_filter_input.update(cx, |s, cx| {
            s.set_placeholder(i18n::tr("drawer.log_filter_placeholder"), window, cx);
        });
        for (flag, input) in &self.param_inputs {
            let placeholder = self
                .catalog
                .get(flag)
                .and_then(|spec| spec.default_display.as_deref())
                .map(|d| i18n::tr_fmt("browser.default_prefix", &[("value", d)]))
                .unwrap_or_else(|| flag.clone());
            input.update(cx, |s, cx| {
                s.set_placeholder(placeholder, window, cx);
            });
        }
    }

    pub(crate) fn cycle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_mode = self.theme_mode.next();
        self.theme_mode.apply(window, cx);
        self.app_state.theme = self.theme_mode.as_str().to_string();
        self.save_state_quietly();
        cx.notify();
    }

    pub(crate) fn copy_to_clipboard(&self, text: &str, window: &mut Window, cx: &mut App) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        window.push_notification(Notification::info(i18n::tr("drawer.copied")), cx);
    }

    pub(crate) fn browse_path(
        &self,
        directories: bool,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_selected: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: !directories,
            directories,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(first) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |app, window, cx| {
                    on_selected(app, first, window, cx);
                });
            }
        })
        .detach();
    }

    pub(crate) fn apply_preset_from_path(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let preset = PresetFile::load(path).map_err(|e| e.to_string())?;
        self.apply_preset(preset, window, cx);
        Ok(())
    }

    pub(crate) fn apply_preset(
        &mut self,
        preset: PresetFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prev_exe = self.app_state.launcher.executable.trim().to_string();
        let prev_sub = self.app_state.launcher.subcommand_override.clone();

        if !preset.launcher.executable.trim().is_empty() {
            self.app_state.launcher.executable = preset.launcher.executable;
        }
        self.app_state.launcher.subcommand_override = preset.launcher.subcommand_override;
        self.app_state.launcher.working_dir = preset.launcher.working_dir;
        self.app_state.launcher.extra_args = preset.launcher.extra_args;

        let exe_changed = self.app_state.launcher.executable.trim() != prev_exe
            || self.app_state.launcher.subcommand_override != prev_sub;

        if exe_changed || self.binary_info.is_none() {
            self.binary_info = None;
            self.reprobe_binary_with_params(Some(preset.params), window, cx);
            return;
        }

        let (normalized, diff) = reconcile_with_catalog(
            &preset.params,
            &self.catalog,
            &self.app_state.known_flags_snapshot,
        );
        self.app_state.params = normalized;
        self.flag_diff = diff;
        self.param_inputs.clear();
        self.param_sliders.clear();
        self.sync_launcher_inputs(window, cx);
        self.inspect_current_model();
        self.recompute_derived_state();
        self.save_state_quietly();
        cx.notify();
    }

    pub(crate) fn move_unsupported_to_extra(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut additions = Vec::new();
        for (flag, val) in self.flag_diff.unsupported.drain(..) {
            match val {
                ParamValue::Bool(true) => additions.push(flag),
                ParamValue::Bool(false) => {}
                ParamValue::List(items) if !items.is_empty() => {
                    additions.push(flag);
                    additions.push(items.join(","));
                }
                ParamValue::Text(s) if !s.trim().is_empty() => {
                    additions.push(flag);
                    if s.contains(' ') {
                        additions.push(format!("\"{s}\""));
                    } else {
                        additions.push(s);
                    }
                }
                _ => {}
            }
        }
        if !additions.is_empty() {
            if !self.app_state.launcher.extra_args.trim().is_empty() {
                self.app_state.launcher.extra_args.push(' ');
            }
            self.app_state
                .launcher
                .extra_args
                .push_str(&additions.join(" "));
            self.sync_launcher_inputs(window, cx);
            self.recompute_derived_state();
            self.save_state_quietly();
        }
        cx.notify();
    }

    pub(crate) fn clear_unsupported_flags(&mut self, cx: &mut Context<Self>) {
        self.flag_diff.unsupported.clear();
        self.save_state_quietly();
        cx.notify();
    }

    pub(crate) fn save_state_quietly(&self) {
        let _ = self.app_state.save_to_dir(&self.state_dir, &self.catalog);
    }

    pub(crate) fn current_command_preview(&self) -> &str {
        match self.shell_kind {
            ShellKind::Bash => &self.command_bash,
            ShellKind::PowerShell => &self.command_powershell,
        }
    }

    pub(crate) fn shutdown(&mut self) {
        self.save_state_quietly();
        self.runner.stop();
    }

    pub(crate) fn visible_param_count(&self) -> usize {
        let q = self.search_query.trim().to_ascii_lowercase();
        self.catalog
            .params
            .iter()
            .filter(|spec| self.param_passes_filter(spec, &q))
            .count()
    }

    pub(crate) fn param_passes_filter(&self, spec: &ParamSpec, query_lower: &str) -> bool {
        if !spec.is_applicable(&self.app_state.params, &self.catalog) {
            return false;
        }
        if !spec.matches_query(query_lower) {
            return false;
        }
        match self.filter_mode {
            ParamFilter::All => true,
            ParamFilter::Modified => self.is_param_modified(spec),
            ParamFilter::Warnings => {
                let flag = &spec.canonical_flag;
                spec.dangerous
                    || self
                        .validation
                        .errors
                        .iter()
                        .chain(self.validation.warnings.iter())
                        .any(|i| i.focus_key.as_deref() == Some(flag.as_str()))
            }
        }
    }

    pub(crate) fn active_values(&self) -> &ParamValues {
        &self.app_state.params
    }

    pub(crate) fn is_always_emitted(&self, spec: &ParamSpec) -> bool {
        spec.emit == EmitPolicy::Always
    }
}

impl Drop for LlamaBayApp {
    fn drop(&mut self) {
        self.runner.stop();
    }
}

impl Render for LlamaBayApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let top_content = div()
            .id("main-scroll-area")
            .size_full()
            .overflow_y_scroll()
            .scrollbar(
                &self.main_scroll,
                gpui_kit::component::scroll::ScrollbarAxis::Vertical,
            )
            .track_scroll(&self.main_scroll)
            .p_4()
            .child(
                v_flex()
                    .gap_4()
                    .w_full()
                    .child(self.render_launcher_bar(window, cx))
                    .child(self.render_param_browser(window, cx)),
            );

        let body: gpui_kit::AnyElement = if self.drawer_visible {
            let drawer = self.render_log_drawer(window, cx);
            v_resizable("main-split")
                .child(resizable_panel().child(top_content))
                .child(
                    resizable_panel()
                        .size(px(240.0))
                        .size_range(px(140.0)..px(520.0))
                        .child(drawer),
                )
                .into_any_element()
        } else {
            top_content.into_any_element()
        };

        v_flex()
            .key_context("LlamaBay")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &StartServer, window, cx| {
                this.start_server(window, cx);
            }))
            .on_action(cx.listener(|this, _: &StopServer, _, cx| {
                this.stop_server(cx);
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.search_input.focus_handle(cx).focus(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ClearLogs, _, cx| {
                this.logs.clear();
                this.runner.clear_logs();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CopyCommand, window, cx| {
                let cmd = this.current_command_preview().to_string();
                this.copy_to_clipboard(&cmd, window, cx);
            }))
            .size_full()
            .bg(canvas_bg(cx))
            .text_color(cx.theme().foreground)
            .child(self.render_header(window, cx))
            .child(div().flex_1().min_h_0().w_full().child(body))
    }
}
