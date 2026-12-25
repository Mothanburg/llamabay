//! Central `LlamaBayApp` controller coordinating [`EditorState`], [`ViewState`],
//! [`RuntimeState`], background OS threads (zero Tokio), and GPUI views.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::resizable::{resizable_panel, v_resizable};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{ActiveTheme as _, VirtualListScrollHandle, WindowExt as _, v_flex};
use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, Render,
    ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Window, actions, div,
    px,
};

use llamabay_core::binary::{
    BinaryInfo, DEFAULT_PROBE_TIMEOUT, detect_default_binary_with_options,
    probe_binary_with_options, resolve_executable,
};
use llamabay_core::catalog::{Catalog, ParamSpec, ParamValue, ParamValues};
use llamabay_core::command::EndpointInfo;
use llamabay_core::gguf::inspect_model_file;
use llamabay_core::i18n;
use llamabay_core::overlay::{EmitPolicy, GroupId, WidgetKind};
use llamabay_core::plan::LaunchPlan;
use llamabay_core::runner::{RunnerEvent, ServerState};
use llamabay_core::state::{AppState, PresetFile, reconcile_with_catalog};
use llamabay_core::validator::{ValidateOptions, expand_tilde, validate_launch};

use crate::async_ops::spawn_blocking_thread;
use crate::editor_state::EditorState;
use crate::runtime_state::RuntimeState;
use crate::theme::canvas_bg;
use crate::view_state::{DrawerTab, ParamFilter, ShellKind, ViewState};

actions!(
    llamabay,
    [StartServer, StopServer, FocusSearch, ClearLogs, CopyCommand]
);

pub struct LlamaBayApp {
    pub(crate) focus_handle: FocusHandle,
    pub(crate) editor: EditorState,
    pub(crate) view: ViewState,
    pub(crate) runtime: RuntimeState,

    pub(crate) log_filter_input: Entity<InputState>,
    pub(crate) log_scroll: VirtualListScrollHandle,
    pub(crate) filtered_logs: Vec<String>,
    pub(crate) main_scroll: ScrollHandle,
    pub(crate) search_input: Entity<InputState>,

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
        corrupt_backup_notice: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut app = Self::build_skeleton(state_dir, initial_state, window, cx);
        app.view.theme_mode.apply(window, cx);

        if let Some(backup_path) = corrupt_backup_notice {
            let p = backup_path.display().to_string();
            window.defer(cx, move |window, cx| {
                window.push_notification(
                    Notification::warning(i18n::tr_fmt(
                        "notification.corrupt_state_backup",
                        &[("path", &p)],
                    )),
                    cx,
                );
            });
        }

        let pending_params = if let Some((_, preset)) = startup_preset {
            if !preset.launcher.executable.trim().is_empty() {
                app.editor.app_state.launcher.executable = preset.launcher.executable;
            }
            app.editor.app_state.launcher.subcommand_override = preset.launcher.subcommand_override;
            app.editor.app_state.launcher.working_dir = preset.launcher.working_dir;
            app.editor.app_state.launcher.extra_args = preset.launcher.extra_args;
            Some(preset.params)
        } else {
            None
        };

        app.sync_launcher_inputs(window, cx);
        app.editor.recompute_plan_fast();

        // Kick off initial binary probe asynchronously so the window never blocks on startup.
        app.start_binary_probe(pending_params, true, window, cx);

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
        use llamabay_core::binary::BinaryMode;

        let mut app = Self::build_skeleton(state_dir, AppState::default(), window, cx);
        let info = BinaryInfo {
            executable: PathBuf::from("/usr/local/bin/llama"),
            mode: BinaryMode::UnifiedSubcommand("serve".into()),
            version_raw: "version: 1.2.0-dev (build 13499)".into(),
            version_short: "1.2.0-dev (build 13499)".into(),
        };
        app.editor.app_state.launcher.executable = info.executable.display().to_string();
        let initial_params = app.editor.app_state.params.clone();
        app.apply_probed_binary(info, help_text, &initial_params, window, cx);
        app.editor.recompute_plan_full(false);
        app.focus_handle.focus(window, cx);
        app
    }

    fn build_skeleton(
        state_dir: PathBuf,
        app_state: AppState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let locale = i18n::current_locale();
        let has_extra_args = !app_state.launcher.extra_args.trim().is_empty();
        let view = ViewState::new(&app_state.theme, locale, has_extra_args);
        let editor = EditorState::new(state_dir, app_state);

        let exec_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder(i18n::tr("launcher.executable_placeholder"));
            if !editor.app_state.launcher.executable.is_empty() {
                s.set_value(editor.app_state.launcher.executable.clone(), window, cx);
            }
            s
        });
        let workdir_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder(i18n::tr("launcher.working_dir_placeholder"));
            if !editor.app_state.launcher.working_dir.is_empty() {
                s.set_value(editor.app_state.launcher.working_dir.clone(), window, cx);
            }
            s
        });
        let initial_model = editor
            .app_state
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
            if !editor.app_state.launcher.extra_args.is_empty() {
                s.set_value(editor.app_state.launcher.extra_args.clone(), window, cx);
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
                        this.editor.app_state.launcher.executable =
                            state.read(cx).value().to_string();
                        this.editor.cancel_active_probe();
                        this.editor.binary_info = None;
                        this.editor.probe_error = None;
                        this.view.is_probing_binary = false;
                        this.on_config_edited(window, cx);
                    }
                    InputEvent::PressEnter { .. } | InputEvent::Blur
                        if this.editor.binary_info.is_none()
                            && !this.editor.app_state.launcher.executable.trim().is_empty() =>
                    {
                        this.reprobe_binary(window, cx);
                    }
                    _ => {}
                }
            }),
        );

        subscriptions.push(cx.subscribe_in(
            &workdir_input,
            window,
            |this, state, ev, window, cx| {
                if this.syncing_inputs {
                    return;
                }
                if matches!(ev, InputEvent::Change) {
                    this.editor.app_state.launcher.working_dir = state.read(cx).value().to_string();
                    this.on_config_edited(window, cx);
                    this.schedule_model_inspection(window, cx);
                }
            },
        ));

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
                        if !path.is_empty()
                            && this
                                .editor
                                .resolved_model_path()
                                .is_some_and(|p| p.is_file())
                        {
                            AppState::record_recent(
                                &mut this.editor.app_state.recent_models,
                                &path,
                            );
                            this.schedule_save(window, cx);
                            cx.notify();
                        }
                    }
                    _ => {}
                }
            }),
        );

        subscriptions.push(cx.subscribe_in(
            &extra_args_input,
            window,
            |this, state, ev, window, cx| {
                if this.syncing_inputs {
                    return;
                }
                if matches!(ev, InputEvent::Change) {
                    this.editor.app_state.launcher.extra_args = state.read(cx).value().to_string();
                    this.on_config_edited(window, cx);
                }
            },
        ));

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
                    this.view.log_filter_query = state.read(cx).value().to_string();
                    this.sync_filtered_logs();
                    cx.notify();
                }
            }),
        );

        Self {
            focus_handle: cx.focus_handle(),
            editor,
            view,
            runtime: RuntimeState::new(),
            log_filter_input,
            log_scroll: VirtualListScrollHandle::new(),
            filtered_logs: Vec::new(),
            main_scroll: ScrollHandle::new(),
            search_input,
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
                        let events = app.runtime.runner.drain_events();
                        let logs_changed = app.runtime.sync_logs_if_changed();
                        if events.is_empty() && !logs_changed {
                            return;
                        }
                        if logs_changed {
                            app.sync_filtered_logs();
                            if app.view.auto_scroll {
                                app.log_scroll.scroll_to_bottom();
                            }
                        }
                        for ev in events {
                            if app.runtime.active_run_id != 0
                                && ev.run_id() != app.runtime.active_run_id
                            {
                                continue;
                            }
                            match ev {
                                RunnerEvent::StateChanged { state, .. } => {
                                    app.runtime.server_state = state;
                                }
                                RunnerEvent::Pid { pid, .. } => {
                                    app.runtime.server_pid = Some(pid);
                                }
                                RunnerEvent::HealthReady { web_url, .. } => {
                                    app.runtime.server_state = ServerState::Ready;
                                    window.push_notification(
                                        Notification::success(format!(
                                            "{} — {web_url}",
                                            i18n::tr("status.running")
                                        )),
                                        cx,
                                    );
                                }
                                RunnerEvent::HealthTimeout { message, .. } => {
                                    app.runtime.server_state = ServerState::Unhealthy(message);
                                    window.push_notification(
                                        Notification::warning(i18n::tr(
                                            "notification.health_unhealthy",
                                        )),
                                        cx,
                                    );
                                }
                                RunnerEvent::Exited { code, .. } => {
                                    app.runtime.server_pid = None;
                                    app.runtime.active_plan = None;
                                    if let Some(c) = code
                                        && c != 0
                                        && matches!(
                                            app.runtime.server_state,
                                            ServerState::Failed(_)
                                        )
                                    {
                                        window.push_notification(
                                            Notification::error(format!(
                                                "{} (exit {c})",
                                                i18n::tr("status.failed")
                                            )),
                                            cx,
                                        );
                                    }
                                    app.schedule_full_validation(window, cx);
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

    /// Re-probe the currently configured executable asynchronously.
    pub fn reprobe_binary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_binary_probe(None, false, window, cx);
    }

    pub(crate) fn start_binary_probe(
        &mut self,
        params_override: Option<ParamValues>,
        auto_detect_if_empty: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor.cancel_active_probe();
        self.editor.probe_gen = self.editor.probe_gen.wrapping_add(1);
        let my_gen = self.editor.probe_gen;

        let exe_text = self.editor.app_state.launcher.executable.trim().to_string();
        let sub_override = self.editor.app_state.launcher.subcommand_override.clone();

        if exe_text.is_empty() && !auto_detect_if_empty {
            self.editor.binary_info = None;
            self.editor.probe_error = Some(i18n::tr("header.no_binary"));
            self.view.is_probing_binary = false;
            if let Some(params) = params_override {
                self.editor.app_state.params = params;
            }
            self.sync_launcher_inputs(window, cx);
            self.editor.recompute_plan_fast();
            self.schedule_full_validation(window, cx);
            self.schedule_model_inspection(window, cx);
            cx.notify();
            return;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        self.editor.probe_cancel = Some(cancel.clone());
        self.editor.probe_error = None;
        self.view.is_probing_binary = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            enum ProbeOutcome {
                Found(BinaryInfo, String),
                NotFound,
                Failed(String),
                Cancelled,
            }

            let outcome = spawn_blocking_thread(cx.background_executor(), move || {
                if exe_text.is_empty() {
                    match detect_default_binary_with_options(DEFAULT_PROBE_TIMEOUT, Some(&cancel)) {
                        Some((info, help)) => ProbeOutcome::Found(info, help),
                        None if cancel.load(std::sync::atomic::Ordering::SeqCst) => {
                            ProbeOutcome::Cancelled
                        }
                        None => ProbeOutcome::NotFound,
                    }
                } else {
                    let expanded = expand_tilde(&exe_text);
                    let Some(path) = resolve_executable(&expanded.to_string_lossy()) else {
                        return ProbeOutcome::NotFound;
                    };
                    match probe_binary_with_options(
                        &path,
                        sub_override.as_deref(),
                        DEFAULT_PROBE_TIMEOUT,
                        Some(&cancel),
                    ) {
                        Ok((info, help)) => ProbeOutcome::Found(info, help),
                        Err(err) if err.is_cancelled => ProbeOutcome::Cancelled,
                        Err(err) => ProbeOutcome::Failed(err.message),
                    }
                }
            })
            .await;

            let _ = this.update_in(cx, |app, window, cx| {
                if app.editor.probe_gen != my_gen {
                    return;
                }
                app.view.is_probing_binary = false;
                app.editor.probe_cancel = None;

                match outcome {
                    ProbeOutcome::Cancelled => {}
                    ProbeOutcome::Found(info, help_text) => {
                        app.editor.probe_error = None;
                        if app.editor.app_state.launcher.executable.trim().is_empty() {
                            app.editor.app_state.launcher.executable =
                                info.executable.display().to_string();
                        }
                        let mut merged_source = params_override.unwrap_or_else(|| {
                            let mut combined = app.editor.app_state.preserved_unsupported.clone();
                            combined.extend(app.editor.app_state.params.clone());
                            combined
                        });
                        // Preserve any previously unsupported entries if not explicitly overridden
                        for (k, v) in &app.editor.app_state.preserved_unsupported {
                            merged_source.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                        app.apply_probed_binary(info, &help_text, &merged_source, window, cx);
                    }
                    ProbeOutcome::NotFound => {
                        app.editor.binary_info = None;
                        app.editor.probe_error =
                            if app.editor.app_state.launcher.executable.trim().is_empty() {
                                None
                            } else {
                                Some(i18n::tr("header.no_binary"))
                            };
                        if let Some(params) = params_override {
                            app.editor.app_state.params = params;
                        }
                        app.sync_launcher_inputs(window, cx);
                        app.editor.recompute_plan_fast();
                        app.schedule_full_validation(window, cx);
                        app.schedule_model_inspection(window, cx);
                        cx.notify();
                    }
                    ProbeOutcome::Failed(msg) => {
                        app.editor.binary_info = None;
                        app.editor.probe_error = Some(msg);
                        if let Some(params) = params_override {
                            app.editor.app_state.params = params;
                        }
                        app.sync_launcher_inputs(window, cx);
                        app.editor.recompute_plan_fast();
                        app.schedule_full_validation(window, cx);
                        app.schedule_model_inspection(window, cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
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
            &self.editor.app_state.known_flags_snapshot,
        );

        self.editor.app_state.params = normalized;
        self.editor.app_state.preserved_unsupported = diff.unsupported.iter().cloned().collect();
        self.editor.app_state.last_binary_version = Some(info.version_short.clone());
        self.editor.app_state.known_flags_snapshot = catalog.canonical_flags();
        self.editor.binary_info = Some(info);
        self.editor.catalog = catalog;
        self.editor.flag_diff = diff;

        self.param_inputs.clear();
        self.param_sliders.clear();

        self.sync_launcher_inputs(window, cx);
        self.editor.recompute_plan_fast();
        self.schedule_full_validation(window, cx);
        self.schedule_model_inspection(window, cx);
        self.schedule_save(window, cx);
        cx.notify();
    }

    pub(crate) fn sync_launcher_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.syncing_inputs = true;
        let exe = self.editor.app_state.launcher.executable.clone();
        let workdir = self.editor.app_state.launcher.working_dir.clone();
        let extra = self.editor.app_state.launcher.extra_args.clone();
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

    /// Fast in-memory update + debounced background path/port validation + debounced save.
    pub(crate) fn on_config_edited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.recompute_plan_fast();
        self.schedule_full_validation(window, cx);
        self.schedule_save(window, cx);
        cx.notify();
    }

    /// Schedule debounced (300ms) off-thread path and TCP port validation.
    pub(crate) fn schedule_full_validation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.validate_gen = self.editor.validate_gen.wrapping_add(1);
        let my_gen = self.editor.validate_gen;

        let exe = self.editor.app_state.launcher.executable.clone();
        let wd = self.editor.app_state.launcher.working_dir.clone();
        let catalog = self.editor.catalog.clone();
        let params = self.editor.app_state.params.clone();
        let extra = self.editor.app_state.launcher.extra_args.clone();
        let check_port = !self.runtime.runner.is_active();

        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;

            let still_current = this
                .read_with(cx, |app, _| app.editor.validate_gen == my_gen)
                .unwrap_or(false);
            if !still_current {
                return;
            }

            let report = spawn_blocking_thread(cx.background_executor(), move || {
                validate_launch(
                    &exe,
                    &wd,
                    &catalog,
                    &params,
                    &extra,
                    ValidateOptions {
                        check_port,
                        check_paths: true,
                    },
                )
            })
            .await;

            let _ = this.update_in(cx, |app, _, cx| {
                if app.editor.validate_gen != my_gen {
                    return;
                }
                app.editor.draft_plan = app.editor.draft_plan.clone().with_validation(report);
                cx.notify();
            });
        })
        .detach();
    }

    /// Schedule debounced (500ms) off-thread atomic persistence of sanitized `AppState`.
    pub(crate) fn schedule_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.dirty_save = true;
        self.editor.save_gen = self.editor.save_gen.wrapping_add(1);
        let my_gen = self.editor.save_gen;

        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;

            let snapshot = this
                .read_with(cx, |app, _| {
                    if app.editor.save_gen != my_gen || !app.editor.dirty_save {
                        return None;
                    }
                    Some((
                        app.editor.state_dir.clone(),
                        app.editor.app_state.clone(),
                        app.editor.catalog.clone(),
                    ))
                })
                .ok()
                .flatten();

            let Some((state_dir, state_clone, catalog_clone)) = snapshot else {
                return;
            };

            let save_res = spawn_blocking_thread(cx.background_executor(), move || {
                state_clone
                    .save_to_dir(&state_dir, &catalog_clone)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            })
            .await;

            let _ = this.update_in(cx, |app, window, cx| match save_res {
                Ok(()) => {
                    if app.editor.save_gen == my_gen {
                        app.editor.dirty_save = false;
                    }
                    app.editor.last_save_error = None;
                }
                Err(err) => {
                    if app.editor.last_save_error.as_deref() != Some(err.as_str()) {
                        app.editor.last_save_error = Some(err.clone());
                        window.push_notification(
                            Notification::warning(i18n::tr_fmt(
                                "notification.save_failed",
                                &[("error", &err)],
                            )),
                            cx,
                        );
                    }
                }
            });
        })
        .detach();
    }

    /// Inspect the currently selected GGUF file & sibling `mmproj` candidates on a background thread.
    pub(crate) fn schedule_model_inspection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor.model_gen = self.editor.model_gen.wrapping_add(1);
        let my_gen = self.editor.model_gen;

        let Some(path) = self.editor.resolved_model_path() else {
            self.editor.gguf_summary = None;
            self.editor.sibling_mmproj.clear();
            self.view.is_inspecting_model = false;
            return;
        };

        self.view.is_inspecting_model = true;
        let cached_entry = self.editor.model_cache.get(&path).cloned();

        cx.spawn_in(window, async move |this, cx| {
            let result = spawn_blocking_thread(cx.background_executor(), move || {
                let Ok(meta) = std::fs::metadata(&path) else {
                    return (path, None, llamabay_core::gguf::ModelInspection::default());
                };
                if !meta.is_file() {
                    return (path, None, llamabay_core::gguf::ModelInspection::default());
                }
                let key = (meta.len(), meta.modified().ok());
                if let Some((cached_key, cached_insp)) = cached_entry
                    && cached_key == key
                {
                    return (path, Some(key), cached_insp);
                }
                let insp = inspect_model_file(&path);
                (path, Some(key), insp)
            })
            .await;

            let _ = this.update_in(cx, |app, _, cx| {
                if app.editor.model_gen != my_gen {
                    return;
                }
                app.view.is_inspecting_model = false;
                let (path, maybe_key, insp) = result;
                if let Some(key) = maybe_key {
                    app.editor.model_cache.insert(path, (key, insp.clone()));
                }
                app.editor.gguf_summary = insp.summary;
                app.editor.sibling_mmproj = insp.sibling_mmproj;
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn get_param_text(&self, flag: &str) -> String {
        self.editor.get_param_text(flag)
    }

    pub(crate) fn is_param_modified(&self, spec: &ParamSpec) -> bool {
        self.editor.is_param_modified(spec)
    }

    pub(crate) fn effective_endpoint(&self) -> &EndpointInfo {
        if self.runtime.server_state.is_active()
            && let Some(plan) = &self.runtime.active_plan
        {
            return &plan.endpoint;
        }
        &self.editor.draft_plan.endpoint
    }

    pub(crate) fn sync_filtered_logs(&mut self) {
        let q = self.view.log_filter_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            self.filtered_logs = self.runtime.logs.clone();
        } else {
            self.filtered_logs = self
                .runtime
                .logs
                .iter()
                .filter(|line| line.to_ascii_lowercase().contains(&q))
                .cloned()
                .collect();
        }
    }

    pub(crate) fn clear_all_logs(&mut self, cx: &mut Context<Self>) {
        self.runtime.clear_logs();
        self.filtered_logs.clear();
        cx.notify();
    }

    pub(crate) fn set_param_value(
        &mut self,
        canonical_flag: &str,
        value: Option<ParamValue>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.view.touched_flags.insert(canonical_flag.to_string());
        let mut model_changed = false;
        match value {
            Some(v) if !v.is_empty() || matches!(v, ParamValue::Bool(_)) => {
                self.editor
                    .app_state
                    .params
                    .insert(canonical_flag.to_string(), v.clone());
                if canonical_flag == "--model"
                    && let Some(p) = v.as_str()
                {
                    self.syncing_inputs = true;
                    self.model_input
                        .update(cx, |s, cx| s.set_value(p.to_string(), window, cx));
                    self.syncing_inputs = false;
                    model_changed = true;
                }
            }
            _ => {
                self.editor.app_state.params.remove(canonical_flag);
                if canonical_flag == "--model" {
                    self.syncing_inputs = true;
                    self.model_input
                        .update(cx, |s, cx| s.set_value(String::new(), window, cx));
                    self.syncing_inputs = false;
                    self.editor.gguf_summary = None;
                    self.editor.sibling_mmproj.clear();
                    model_changed = true;
                }
            }
        }

        self.on_config_edited(window, cx);
        if model_changed {
            self.schedule_model_inspection(window, cx);
        }
    }

    pub(crate) fn set_model_path(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model_flag = self
            .editor
            .catalog
            .resolve_flag("--model")
            .unwrap_or("--model")
            .to_string();
        self.view.touched_flags.insert(model_flag.clone());
        let trimmed = path.trim().to_string();
        if trimmed.is_empty() {
            self.editor.app_state.params.remove(&model_flag);
            self.editor.gguf_summary = None;
            self.editor.sibling_mmproj.clear();
        } else {
            self.editor
                .app_state
                .params
                .insert(model_flag.clone(), ParamValue::Text(trimmed.clone()));
        }
        if let Some(inp) = self.param_inputs.get(&model_flag).cloned() {
            self.syncing_inputs = true;
            inp.update(cx, |s, cx| s.set_value(trimmed, window, cx));
            self.syncing_inputs = false;
        }
        self.on_config_edited(window, cx);
        self.schedule_model_inspection(window, cx);
    }

    pub(crate) fn apply_mmproj_path(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mmproj_flag = self
            .editor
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

    fn reset_param_inner(
        &mut self,
        canonical_flag: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let init = self
            .editor
            .catalog
            .get(canonical_flag)
            .and_then(|s| s.initial.clone());
        match &init {
            Some(v) => {
                self.editor
                    .app_state
                    .params
                    .insert(canonical_flag.to_string(), v.clone());
            }
            None => {
                self.editor.app_state.params.remove(canonical_flag);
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
                .editor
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
            self.editor.gguf_summary = None;
            self.editor.sibling_mmproj.clear();
            return true;
        }
        false
    }

    pub(crate) fn reset_param(
        &mut self,
        canonical_flag: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model_changed = self.reset_param_inner(canonical_flag, window, cx);
        self.on_config_edited(window, cx);
        if model_changed {
            self.schedule_model_inspection(window, cx);
        }
    }

    pub(crate) fn reset_group(
        &mut self,
        group: GroupId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let flags: Vec<String> = self
            .editor
            .catalog
            .params_in_group(group)
            .into_iter()
            .map(|p| p.canonical_flag.clone())
            .collect();
        let mut model_changed = false;
        for f in flags {
            if self.reset_param_inner(&f, window, cx) {
                model_changed = true;
            }
        }
        self.on_config_edited(window, cx);
        if model_changed {
            self.schedule_model_inspection(window, cx);
        }
    }

    pub(crate) fn reset_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.app_state.params = self.editor.catalog.default_values();
        self.editor.app_state.preserved_unsupported.clear();
        self.editor.app_state.launcher.extra_args.clear();
        self.param_inputs.clear();
        self.param_sliders.clear();
        self.editor.flag_diff.unsupported.clear();
        self.sync_launcher_inputs(window, cx);
        self.on_config_edited(window, cx);
        self.schedule_model_inspection(window, cx);
    }

    pub(crate) fn update_search_query(&mut self, query: String) {
        self.view.update_search_query(query, &self.editor.catalog);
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
            .editor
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
            .editor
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
        self.view.has_attempted_launch = true;
        // Idempotent guard: ignore duplicate start triggers (e.g. repeated F5) while active.
        if self.runtime.runner.is_active()
            || self.runtime.server_state.is_active()
            || self.view.is_starting_launch
            || self.view.is_probing_binary
        {
            return;
        }

        let Some(binary) = self.editor.binary_info.clone() else {
            window.push_notification(Notification::error(i18n::tr("header.no_binary")), cx);
            return;
        };

        let exe_input = self.editor.app_state.launcher.executable.clone();
        let sub_override = self.editor.app_state.launcher.subcommand_override.clone();
        let wd_input = self.editor.app_state.launcher.working_dir.clone();
        let catalog = self.editor.catalog.clone();
        let params = self.editor.app_state.params.clone();
        let extra = self.editor.app_state.launcher.extra_args.clone();

        self.view.is_starting_launch = true;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let verified_plan = spawn_blocking_thread(cx.background_executor(), move || {
                let expanded_exe = expand_tilde(exe_input.trim());
                let resolved_exe = resolve_executable(&expanded_exe.to_string_lossy());
                if resolved_exe.as_deref() != Some(binary.executable.as_path()) {
                    return Err(i18n::tr("header.no_binary"));
                }
                let plan = LaunchPlan::build(
                    Some(&binary),
                    &exe_input,
                    sub_override.as_deref(),
                    &wd_input,
                    &catalog,
                    &params,
                    &extra,
                    ValidateOptions {
                        check_port: true,
                        check_paths: true,
                    },
                );
                Ok(plan)
            })
            .await;

            let _ = this.update_in(cx, |app, window, cx| {
                app.view.is_starting_launch = false;
                if app.runtime.runner.is_active() || app.runtime.server_state.is_active() {
                    return;
                }

                let plan = match verified_plan {
                    Ok(p) => p,
                    Err(msg) => {
                        app.editor.binary_info = None;
                        window.push_notification(Notification::error(msg), cx);
                        cx.notify();
                        return;
                    }
                };

                app.editor.draft_plan = plan.clone();
                if !plan.validation.is_ok() {
                    app.view.drawer_visible = true;
                    app.view.drawer_tab = DrawerTab::StatusApi;
                    if let Some(first) = plan.validation.errors.first() {
                        window.push_notification(Notification::error(first.message.clone()), cx);
                    }
                    cx.notify();
                    return;
                }
                if plan.argv.is_empty() {
                    window.push_notification(Notification::error(i18n::tr("header.no_binary")), cx);
                    cx.notify();
                    return;
                }

                app.runtime.clear_logs();
                app.filtered_logs.clear();
                app.view.drawer_visible = true;
                app.view.drawer_tab = DrawerTab::Logs;

                match app.runtime.runner.start(plan.to_launch_request()) {
                    Ok(pid) => {
                        app.runtime.server_pid = Some(pid);
                        app.runtime.active_run_id = app.runtime.runner.current_run_id();
                        app.runtime.server_state = ServerState::Starting;
                        app.runtime.active_plan = Some(plan);

                        let model = app.get_param_text("--model");
                        if !model.is_empty() {
                            AppState::record_recent(
                                &mut app.editor.app_state.recent_models,
                                &model,
                            );
                        }
                        let mmproj = app.get_param_text("--mmproj");
                        if !mmproj.is_empty() {
                            AppState::record_recent(
                                &mut app.editor.app_state.recent_mmproj,
                                &mmproj,
                            );
                        }
                        let draft = app.get_param_text("--model-draft");
                        if !draft.is_empty() {
                            AppState::record_recent(
                                &mut app.editor.app_state.recent_drafts,
                                &draft,
                            );
                        }
                        app.schedule_save(window, cx);
                    }
                    Err(err) => {
                        app.runtime.server_state = ServerState::Failed(err.clone());
                        window.push_notification(Notification::error(err), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Gracefully stop the running server without blocking the UI thread.
    pub(crate) fn stop_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.runtime.server_state,
            ServerState::Stopped | ServerState::Stopping
        ) && !self.runtime.runner.is_active()
        {
            return;
        }

        let handle = self.runtime.runner.begin_stop(Duration::from_secs(3));
        self.runtime.server_state = ServerState::Stopping;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            if let Some(h) = handle {
                spawn_blocking_thread(cx.background_executor(), move || {
                    let _ = h.join();
                })
                .await;
            }
            let _ = this.update_in(cx, |app, window, cx| {
                if !app.runtime.runner.is_active() {
                    app.runtime.server_state = ServerState::Stopped;
                    app.runtime.server_pid = None;
                    app.runtime.active_plan = None;
                    app.schedule_full_validation(window, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn retry_health_check(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.runtime.server_state, ServerState::Unhealthy(_)) {
            return;
        }
        let Some(plan) = self.runtime.active_plan.clone() else {
            return;
        };
        if self.runtime.runner.retry_health_check(
            plan.endpoint.health_url,
            plan.endpoint.web_url,
            Duration::from_secs(180),
        ) {
            self.runtime.server_state = ServerState::Loading;
            cx.notify();
        }
    }

    /// Handle window close asynchronously so stopping a child or flushing state never freezes UI.
    pub(crate) fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.runtime.runner.is_active() && !self.editor.dirty_save {
            return true;
        }
        if self.view.is_closing {
            return true;
        }

        self.view.is_closing = true;
        let stop_handle = self.runtime.runner.begin_stop(Duration::from_millis(1_500));
        if stop_handle.is_some() {
            self.runtime.server_state = ServerState::Stopping;
        }
        let save_payload = if self.editor.dirty_save {
            Some((
                self.editor.state_dir.clone(),
                self.editor.app_state.clone(),
                self.editor.catalog.clone(),
            ))
        } else {
            None
        };

        cx.spawn_in(window, async move |this, cx| {
            spawn_blocking_thread(cx.background_executor(), move || {
                if let Some((dir, state, catalog)) = save_payload {
                    let _ = state.save_to_dir(&dir, &catalog);
                }
                if let Some(h) = stop_handle {
                    let _ = h.join();
                }
            })
            .await;

            let _ = this.update_in(cx, |app, window, _| {
                app.editor.dirty_save = false;
                window.remove_window();
            });
        })
        .detach();

        cx.notify();
        false
    }

    pub(crate) fn toggle_locale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = if self.view.locale == "zh-CN" {
            "en"
        } else {
            "zh-CN"
        };
        i18n::set_locale(next);
        self.view.locale = next.to_string();
        self.editor.app_state.locale = Some(self.view.locale.clone());
        self.refresh_input_placeholders(window, cx);
        self.on_config_edited(window, cx);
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
                .editor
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
        self.view.theme_mode = self.view.theme_mode.next();
        self.view.theme_mode.apply(window, cx);
        self.editor.app_state.theme = self.view.theme_mode.as_str().to_string();
        self.schedule_save(window, cx);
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

    pub(crate) fn preset_has_foreign_executable(&self, preset: &PresetFile) -> bool {
        let preset_exe = preset.launcher.executable.trim();
        if preset_exe.is_empty() {
            return false;
        }
        let current_exe = self.editor.app_state.launcher.executable.trim();
        if current_exe == preset_exe {
            return false;
        }
        let preset_resolved = resolve_executable(&expand_tilde(preset_exe).to_string_lossy());
        let current_resolved = self
            .editor
            .binary_info
            .as_ref()
            .map(|b| b.executable.clone())
            .or_else(|| resolve_executable(&expand_tilde(current_exe).to_string_lossy()));
        match (preset_resolved, current_resolved) {
            (Some(a), Some(b)) => a != b,
            _ => true,
        }
    }

    pub(crate) fn apply_preset(
        &mut self,
        preset: PresetFile,
        allow_executable_switch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prev_exe = self.editor.app_state.launcher.executable.trim().to_string();
        let prev_sub = self.editor.app_state.launcher.subcommand_override.clone();

        if allow_executable_switch && !preset.launcher.executable.trim().is_empty() {
            self.editor.app_state.launcher.executable = preset.launcher.executable;
            self.editor.app_state.launcher.subcommand_override =
                preset.launcher.subcommand_override;
        }
        self.editor.app_state.launcher.working_dir = preset.launcher.working_dir;
        self.editor.app_state.launcher.extra_args = preset.launcher.extra_args;

        let exe_changed = self.editor.app_state.launcher.executable.trim() != prev_exe
            || self.editor.app_state.launcher.subcommand_override != prev_sub;

        if (allow_executable_switch && exe_changed) || self.editor.binary_info.is_none() {
            self.editor.binary_info = None;
            self.start_binary_probe(Some(preset.params), false, window, cx);
            return;
        }

        let (normalized, diff) = reconcile_with_catalog(
            &preset.params,
            &self.editor.catalog,
            &self.editor.app_state.known_flags_snapshot,
        );
        self.editor.app_state.params = normalized;
        self.editor.app_state.preserved_unsupported = diff.unsupported.iter().cloned().collect();
        self.editor.flag_diff = diff;
        self.param_inputs.clear();
        self.param_sliders.clear();
        self.sync_launcher_inputs(window, cx);
        self.on_config_edited(window, cx);
        self.schedule_model_inspection(window, cx);
    }

    pub(crate) fn move_unsupported_to_extra(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut additions = Vec::new();
        for (flag, val) in self.editor.flag_diff.unsupported.drain(..) {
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
        self.editor.app_state.preserved_unsupported.clear();
        if !additions.is_empty() {
            if !self.editor.app_state.launcher.extra_args.trim().is_empty() {
                self.editor.app_state.launcher.extra_args.push(' ');
            }
            self.editor
                .app_state
                .launcher
                .extra_args
                .push_str(&additions.join(" "));
            self.sync_launcher_inputs(window, cx);
        }
        self.on_config_edited(window, cx);
    }

    pub(crate) fn clear_unsupported_flags(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.flag_diff.unsupported.clear();
        self.editor.app_state.preserved_unsupported.clear();
        self.schedule_save(window, cx);
        cx.notify();
    }

    /// Masked command preview (secrets replaced with `***`). Used for display and default copy.
    pub(crate) fn current_command_preview(&self) -> &str {
        match self.view.shell_kind {
            ShellKind::Bash => &self.editor.draft_plan.command_bash_redacted,
            ShellKind::PowerShell => &self.editor.draft_plan.command_powershell_redacted,
        }
    }

    /// Full unmasked command string. Used only when the user explicitly requests full copy.
    pub(crate) fn current_command_full(&self) -> &str {
        match self.view.shell_kind {
            ShellKind::Bash => &self.editor.draft_plan.command_bash_full,
            ShellKind::PowerShell => &self.editor.draft_plan.command_powershell_full,
        }
    }

    pub(crate) fn visible_param_count(&self) -> usize {
        let q = self.view.search_query.trim().to_ascii_lowercase();
        self.editor
            .catalog
            .params
            .iter()
            .filter(|spec| self.param_passes_filter(spec, &q))
            .count()
    }

    pub(crate) fn param_passes_filter(&self, spec: &ParamSpec, query_lower: &str) -> bool {
        if spec.canonical_flag == "--model" {
            return false;
        }
        if !spec.is_applicable(&self.editor.app_state.params, &self.editor.catalog) {
            return false;
        }
        if !spec.matches_query(query_lower) {
            return false;
        }
        match self.view.filter_mode {
            ParamFilter::All => true,
            ParamFilter::Modified => self.is_param_modified(spec),
            ParamFilter::Warnings => {
                let flag = &spec.canonical_flag;
                spec.dangerous
                    || self
                        .editor
                        .draft_plan
                        .validation
                        .errors
                        .iter()
                        .chain(self.editor.draft_plan.validation.warnings.iter())
                        .any(|i| i.focus_key.as_deref() == Some(flag.as_str()))
            }
        }
    }

    pub(crate) fn active_values(&self) -> &ParamValues {
        &self.editor.app_state.params
    }

    pub(crate) fn is_always_emitted(&self, spec: &ParamSpec) -> bool {
        spec.emit == EmitPolicy::Always
    }
}

impl Drop for LlamaBayApp {
    fn drop(&mut self) {
        self.editor.cancel_active_probe();
        if self.editor.dirty_save {
            let _ = self
                .editor
                .app_state
                .save_to_dir(&self.editor.state_dir, &self.editor.catalog);
        }
        self.runtime.runner.stop();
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

        let body: gpui_kit::AnyElement = if self.view.drawer_visible {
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
            .on_action(cx.listener(|this, _: &StopServer, window, cx| {
                this.stop_server(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.view.advanced_params_expanded = true;
                this.search_input.focus_handle(cx).focus(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ClearLogs, _, cx| {
                this.clear_all_logs(cx);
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
            .child(self.render_bottom_bar(cx))
    }
}
