//! LlamaBay (`llamabay`) — Cross-platform single-binary GUI launcher for `llama.cpp` server.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod assets;
mod async_ops;
mod dialogs;
mod editor_state;
mod header;
mod launcher_bar;
mod log_drawer;
mod param_browser;
mod param_row;
mod runtime_state;
mod theme;
mod view_state;

use std::path::PathBuf;

use gpui_kit::{
    AppContext as _, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use llamabay_core::i18n;
use llamabay_core::state::{AppState, PresetFile, StateLoadOutcome, resolve_state_dir};

use crate::app::{ClearLogs, CopyCommand, FocusSearch, LlamaBayApp, StartServer, StopServer};

#[derive(Debug, Default)]
struct CliArgs {
    state_dir: Option<PathBuf>,
    preset: Option<PathBuf>,
    locale: Option<String>,
    show_help: bool,
    show_version: bool,
}

fn parse_cli_args() -> Result<CliArgs, String> {
    parse_cli_args_from(std::env::args().skip(1))
}

fn next_flag_value(
    args: &mut impl Iterator<Item = String>,
    flag: &str,
    hint: &str,
) -> Result<String, String> {
    match args.next() {
        Some(val) if !val.is_empty() && !val.starts_with('-') => Ok(val),
        _ => Err(format!("{flag} requires {hint}")),
    }
}

fn parse_cli_args_from<I: IntoIterator<Item = String>>(iter: I) -> Result<CliArgs, String> {
    let mut cli = CliArgs::default();
    let mut args = iter.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => cli.show_help = true,
            "-V" | "--version" => cli.show_version = true,
            "--state-dir" => {
                let val = next_flag_value(&mut args, "--state-dir", "a directory path")?;
                cli.state_dir = Some(PathBuf::from(val));
            }
            "--preset" => {
                let val = next_flag_value(&mut args, "--preset", "a file path")?;
                cli.preset = Some(PathBuf::from(val));
            }
            "--locale" => {
                let val = next_flag_value(&mut args, "--locale", "a locale code (en, zh-CN)")?;
                let canonical = i18n::parse_strict_locale(&val)
                    .ok_or_else(|| format!("unsupported locale '{val}' (supported: en, zh-CN)"))?;
                cli.locale = Some(canonical.to_string());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(cli)
}

fn print_help() {
    println!(
        "LlamaBay {} — Cross-platform GUI launcher for llama.cpp server\n\n\
         USAGE:\n    llamabay [OPTIONS]\n\n\
         OPTIONS:\n    \
           --state-dir <DIR>       Override configuration/cache directory\n    \
           --preset <FILE>         Load a JSON preset file on startup\n    \
           --locale <en|zh-CN>     Override interface language\n    \
           -V, --version           Print version and exit\n    \
           -h, --help              Print help and exit",
        llamabay_core::crate_version()
    );
}

fn main() {
    // Use the parent's console for CLI output without opening one on desktop launch.
    #[cfg(all(windows, not(debug_assertions)))]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        // SAFETY: ATTACH_PARENT_PROCESS takes no pointers or owned handles.
        unsafe {
            AttachConsole(u32::MAX);
        }
    }
    let cli = match parse_cli_args() {
        Ok(c) => c,
        Err(err) => {
            eprintln!("error: {err}\nRun `llamabay --help` for usage.");
            std::process::exit(2);
        }
    };

    if cli.show_help {
        print_help();
        return;
    }
    if cli.show_version {
        println!("llamabay {}", llamabay_core::crate_version());
        return;
    }

    let startup_preset = match cli.preset {
        Some(path) => match PresetFile::load(&path) {
            Ok(preset) => Some((path, preset)),
            Err(err) => {
                eprintln!("error: failed to load preset {}: {err}", path.display());
                std::process::exit(2);
            }
        },
        None => None,
    };

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let has_x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
        let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        if !has_x11 && !has_wayland {
            eprintln!(
                "error: no graphical display found (DISPLAY and WAYLAND_DISPLAY are unset). LlamaBay requires a desktop session."
            );
            std::process::exit(1);
        }
    }

    let state_dir = resolve_state_dir(cli.state_dir.as_deref());
    let (initial_state, corrupt_backup_notice) =
        match AppState::load_from_dir_with_backup(&state_dir) {
            Ok(StateLoadOutcome::Missing(s) | StateLoadOutcome::Loaded(s)) => (s, None),
            Ok(StateLoadOutcome::CorruptBackedUp {
                state,
                backup_path,
                error,
            }) => {
                eprintln!(
                    "warning: state.json was corrupt ({error}) and backed up to {}",
                    backup_path.display()
                );
                (state, Some(backup_path))
            }
            Err(err) => {
                eprintln!("warning: failed to read state.json: {err}");
                (AppState::default(), None)
            }
        };

    let locale = cli
        .locale
        .as_deref()
        .or(initial_state.locale.as_deref())
        .unwrap_or_else(|| i18n::detect_system_locale());
    i18n::set_locale(locale);

    gpui_kit::application()
        .with_assets(crate::assets::LlamaBayAssets)
        .run(move |cx| {
            gpui_kit::init(cx);

            cx.bind_keys([
                KeyBinding::new("f5", StartServer, Some("LlamaBay")),
                KeyBinding::new("shift-f5", StopServer, Some("LlamaBay")),
                KeyBinding::new("ctrl-f", FocusSearch, Some("LlamaBay")),
                KeyBinding::new("cmd-f", FocusSearch, Some("LlamaBay")),
                KeyBinding::new("ctrl-l", ClearLogs, Some("LlamaBay")),
                KeyBinding::new("cmd-l", ClearLogs, Some("LlamaBay")),
                KeyBinding::new("ctrl-shift-c", CopyCommand, Some("LlamaBay")),
                KeyBinding::new("cmd-shift-c", CopyCommand, Some("LlamaBay")),
            ]);

            let bounds = Bounds::centered(None, size(px(1280.0), px(860.0)), cx);
            let options = WindowOptions {
                window_min_size: Some(size(px(640.), px(480.))),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("LlamaBay".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            let state_dir_clone = state_dir.clone();
            let initial_state_clone = initial_state.clone();
            let preset_clone = startup_preset.clone();
            let corrupt_notice_clone = corrupt_backup_notice.clone();

            let opening = gpui_kit::open_window(options, cx, move |window, cx| {
                let entity = cx.new(|cx| {
                    LlamaBayApp::new(
                        state_dir_clone,
                        initial_state_clone,
                        preset_clone,
                        corrupt_notice_clone,
                        window,
                        cx,
                    )
                });
                let weak = entity.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    if let Some(app) = weak.upgrade() {
                        app.update(cx, |a, cx| a.request_close(window, cx))
                    } else {
                        true
                    }
                });
                entity
            });
            cx.spawn(async move |_| {
                if let Err(error) = opening.await {
                    eprintln!("LlamaBay could not open its main window: {error:#}");
                    std::process::exit(1);
                }
            })
            .detach();
        });
}

#[cfg(test)]
mod cli_tests {
    use super::parse_cli_args_from;

    fn parse(args: &[&str]) -> Result<super::CliArgs, String> {
        parse_cli_args_from(args.iter().map(|s| (*s).to_string()))
    }

    #[test]
    fn cli_rejects_flag_as_value_and_invalid_locale() {
        assert!(parse(&["--locale", "--version"]).is_err());
        assert!(parse(&["--locale", "wrong"]).is_err());
        assert!(parse(&["--preset", "--help"]).is_err());
        assert!(parse(&["--state-dir"]).is_err());
    }

    #[test]
    fn cli_accepts_valid_locale_and_preset() {
        let cli = parse(&["--locale", "zh-CN", "--preset", "/tmp/p.json"]).unwrap();
        assert_eq!(cli.locale.as_deref(), Some("zh-CN"));
        assert_eq!(
            cli.preset.as_deref(),
            Some(std::path::Path::new("/tmp/p.json"))
        );
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::app::LlamaBayApp;
    use llamabay_core::catalog::ParamValue;
    use llamabay_core::i18n;
    use llamabay_core::runner::ServerState;
    use llamabay_core::state::{
        AppState, LauncherConfig, PRESET_FORMAT, PresetFile, STATE_SCHEMA_VERSION,
    };

    const FIXTURE_B13499: &str =
        include_str!("../../llamabay-core/tests/fixtures/llama_server_help_b13499.txt");

    #[gpui_kit::test]
    async fn app_mounts_searches_switches_locale_redacts_secrets_and_isolates_runtime_snapshot(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            i18n::set_locale("en");
        });

        let state_dir = std::env::temp_dir().join("llamabay-ui-test-main");
        let _ = std::fs::remove_dir_all(&state_dir);
        let (view, vcx) = cx.add_window_view(|window, cx| {
            LlamaBayApp::new_with_help_fixture(state_dir, FIXTURE_B13499, window, cx)
        });
        vcx.run_until_parked();

        vcx.update(|_, cx| {
            view.read_with(cx, |app, _| {
                assert!(app.editor.catalog.params.len() >= 210);
                assert!(app.current_command_preview().contains("serve"));
                assert!(app.current_command_preview().contains("--port 9931"));
                assert!(!app.current_command_preview().contains("--ctx-size"));
                // First-screen defaults: neutral validation, collapsed empty drawer & advanced panel
                assert!(!app.view.has_attempted_launch);
                assert!(!app.view.drawer_visible);
                assert!(!app.view.advanced_params_expanded);
                assert!(!app.view.launcher_settings_expanded);
            });
        });

        // Switch locale en -> zh-CN and verify placeholders update immediately
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.toggle_locale(window, cx);
                assert_eq!(app.view.locale, "zh-CN");
                assert_eq!(i18n::tr("header.start"), "启动服务");
                assert_eq!(i18n::tr("header.more"), "更多");
                assert_eq!(i18n::tr("browser.quick_settings"), "常用配置");
                assert_eq!(i18n::tr("browser.advanced_params"), "高级参数");
                assert_eq!(
                    app.search_input
                        .read(cx)
                        .presentation()
                        .placeholder()
                        .as_ref(),
                    i18n::tr("browser.search_placeholder")
                );
                assert_eq!(
                    app.workdir_input
                        .read(cx)
                        .presentation()
                        .placeholder()
                        .as_ref(),
                    i18n::tr("launcher.working_dir_placeholder")
                );
            });
        });
        vcx.run_until_parked();

        // Update search query -> auto-expands advanced params, filters params, expands matching group
        vcx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.update_search_query("moe-cache".into());
                assert!(app.view.advanced_params_expanded);
                assert!(app.visible_param_count() >= 1);
                assert!(app.visible_param_count() < 15);
                cx.notify();
            });
        });
        vcx.run_until_parked();

        // Virtualized log list keeps all 5,000 buffered lines accessible (not capped at 600)
        vcx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.runtime.logs = (0..5_000).map(|i| format!("log-entry-{i}")).collect();
                app.sync_filtered_logs();
                app.view.drawer_visible = true;
                assert_eq!(app.runtime.logs.len(), 5_000);
                assert_eq!(app.log_line(0).unwrap(), "log-entry-0");
                assert_eq!(app.log_line(4999).unwrap(), "log-entry-4999");
                cx.notify();
            });
        });
        vcx.run_until_parked();
        vcx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.clear_all_logs(cx);
                app.view.drawer_visible = false;
            });
        });
        vcx.run_until_parked();

        // Modify a parameter -> command previews sync immediately
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.set_param_value(
                    "--ctx-size",
                    Some(ParamValue::Text("32768".into())),
                    window,
                    cx,
                );
                assert!(app.current_command_preview().contains("--ctx-size 32768"));
            });
        });
        vcx.run_until_parked();

        // Secret masking in preview vs full command
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.set_param_value(
                    "--api-key",
                    Some(ParamValue::Text("TOP-SECRET-99".into())),
                    window,
                    cx,
                );
                assert!(app.editor.draft_plan.has_secrets);
                assert!(!app.current_command_preview().contains("TOP-SECRET-99"));
                assert!(app.current_command_preview().contains("***"));
                assert!(app.current_command_full().contains("TOP-SECRET-99"));
            });
        });
        vcx.run_until_parked();

        // Typing partial model paths must not pollute recent_models
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.set_model_path("/tmp/a.gg".into(), window, cx);
                app.set_model_path("/tmp/a.ggu".into(), window, cx);
                assert!(app.editor.app_state.recent_models.is_empty());
            });
        });
        vcx.run_until_parked();

        // Running snapshot isolation: editing --port while Ready does not mutate live endpoint
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.set_param_value("--port", Some(ParamValue::Text("10661".into())), window, cx);
                app.runtime.active_plan = Some(app.editor.draft_plan.clone());
                app.runtime.server_state = ServerState::Ready;
                app.set_param_value("--port", Some(ParamValue::Text("19999".into())), window, cx);
                assert_eq!(app.editor.draft_plan.endpoint.port, 19999);
                assert_eq!(app.effective_endpoint().port, 10661);
            });
        });
        vcx.run_until_parked();

        // Duplicate start_server while active must be idempotent and keep logs intact
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.runtime.logs.push("existing server output".into());
                app.start_server(window, cx);
                assert_eq!(app.runtime.server_state, ServerState::Ready);
                assert_eq!(app.runtime.logs.len(), 1);
                assert_eq!(app.runtime.logs[0], "existing server output");
                app.runtime.server_state = ServerState::Stopped;
                app.runtime.active_plan = None;
            });
        });
        vcx.run_until_parked();

        // Editing executable input invalidates cached binary_info and updates preview
        let exec_input = vcx.update(|_, cx| {
            view.read_with(cx, |app, _| {
                assert!(app.editor.binary_info.is_some());
                app.exec_input.clone()
            })
        });
        vcx.update(|window, cx| {
            exec_input.update(cx, |s, cx| {
                s.replace_all("/bin/sh", window, cx);
            });
        });
        vcx.run_until_parked();
        vcx.update(|_, cx| {
            view.read_with(cx, |app, _| {
                assert!(app.editor.binary_info.is_none());
                assert!(app.current_command_preview().starts_with("/bin/sh"));
            });
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    async fn slow_probe_does_not_block_gui_and_preserves_startup_preset(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use std::os::unix::fs::PermissionsExt as _;
        use std::time::{Duration, Instant};

        cx.update(|cx| {
            gpui_kit::init(cx);
            i18n::set_locale("en");
        });

        let root =
            std::env::temp_dir().join(format!("llamabay-preset-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let help_file = root.join("help.txt");
        std::fs::write(&help_file, FIXTURE_B13499).unwrap();

        // Slow mock binary: sleeps 250ms before printing --help so we can verify GUI responsiveness
        let mock_bin = root.join("llama-server");
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo \"version: 1.2.0-dev (build 13499)\"\nelse\n  sleep 0.25\n  cat \"{}\"\nfi\n",
            help_file.display()
        );
        std::fs::write(&mock_bin, script).unwrap();
        let mut perms = std::fs::metadata(&mock_bin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&mock_bin, perms).unwrap();

        let mut params = std::collections::BTreeMap::new();
        params.insert(
            "--model".into(),
            ParamValue::Text("/tmp/example.gguf".into()),
        );
        params.insert("--ctx-size".into(), ParamValue::Text("32768".into()));
        params.insert("--port".into(), ParamValue::Text("10661".into()));

        let preset = PresetFile {
            format: PRESET_FORMAT.to_string(),
            version: STATE_SCHEMA_VERSION,
            name: "PresetTest".to_string(),
            launcher: LauncherConfig {
                executable: mock_bin.display().to_string(),
                subcommand_override: None,
                working_dir: String::new(),
                extra_args: String::new(),
            },
            params,
        };
        let preset_path = root.join("preset.json");
        let state_dir = root.join("state");

        let mount_start = Instant::now();
        let (view, vcx) = cx.add_window_view(|window, cx| {
            LlamaBayApp::new(
                state_dir,
                AppState {
                    launcher: preset.launcher.clone(),
                    ..Default::default()
                },
                Some((preset_path, preset)),
                None,
                window,
                cx,
            )
        });
        vcx.run_until_parked();

        // Window mounted immediately without blocking on the 250ms subprocess probe!
        assert!(mount_start.elapsed() < Duration::from_millis(200));

        // While probe is still in-flight, GUI interaction (locale toggle) responds immediately!
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                assert!(app.view.is_probing_binary);
                app.toggle_locale(window, cx);
                assert_eq!(app.view.locale, "zh-CN");
            });
        });

        // Wait for background OS probe thread to complete while advancing GPUI's test timer.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            vcx.run_until_parked();
            let done = vcx.update(|_, cx| view.read_with(cx, |app, _| !app.view.is_probing_binary));
            if done || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
            vcx.executor().advance_clock(Duration::from_millis(25));
        }

        vcx.update(|_, cx| {
            view.read_with(cx, |app, _| {
                assert!(!app.view.is_probing_binary);
                assert!(app.editor.binary_info.is_some());
                assert_eq!(app.get_param_text("--model"), "/tmp/example.gguf");
                assert_eq!(app.get_param_text("--ctx-size"), "32768");
                assert_eq!(app.get_param_text("--port"), "10661");
                assert!(app.current_command_preview().contains("--port 10661"));
                assert!(app.current_command_preview().contains("--ctx-size 32768"));
            });
        });

        let _ = std::fs::remove_dir_all(&root);
    }

    #[gpui_kit::test]
    async fn foreign_preset_corrupt_state_backup_and_focus_search(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::app::FocusSearch;
        use llamabay_core::state::StateLoadOutcome;

        cx.update(|cx| {
            gpui_kit::init(cx);
            i18n::set_locale("en");
        });

        let root =
            std::env::temp_dir().join(format!("llamabay-ui-test-m1c-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let state_dir = root.join("state");

        let (view, vcx) = cx.add_window_view(|window, cx| {
            LlamaBayApp::new_with_help_fixture(state_dir, FIXTURE_B13499, window, cx)
        });
        vcx.run_until_parked();

        // 1. Foreign executable detection and keeping current executable on apply_preset(..., false)
        let mut preset_params = std::collections::BTreeMap::new();
        preset_params.insert("--ctx-size".into(), ParamValue::Text("16384".into()));

        let same_empty_preset = PresetFile {
            format: PRESET_FORMAT.to_string(),
            version: STATE_SCHEMA_VERSION,
            name: "NoExe".to_string(),
            launcher: LauncherConfig::default(),
            params: preset_params.clone(),
        };

        let foreign_exe = if cfg!(windows) {
            "C:\\Windows\\System32\\cmd.exe"
        } else {
            "/bin/sh"
        };
        let foreign_preset = PresetFile {
            format: PRESET_FORMAT.to_string(),
            version: STATE_SCHEMA_VERSION,
            name: "ForeignExe".to_string(),
            launcher: LauncherConfig {
                executable: foreign_exe.to_string(),
                subcommand_override: None,
                working_dir: String::new(),
                extra_args: String::new(),
            },
            params: preset_params,
        };

        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                let original_exe = app.editor.app_state.launcher.executable.clone();
                assert!(!app.preset_has_foreign_executable(&same_empty_preset));
                assert!(app.preset_has_foreign_executable(&foreign_preset));

                // Applying params without permitting executable switch keeps the original binary.
                app.apply_preset(foreign_preset.clone(), false, window, cx);
                assert_eq!(app.editor.app_state.launcher.executable, original_exe);
                assert_eq!(app.get_param_text("--ctx-size"), "16384");

                // 2. FocusSearch action auto-expands the Advanced Parameters section.
                assert!(!app.view.advanced_params_expanded);
                app.focus_handle.focus(window, cx);
            });
        });
        vcx.run_until_parked();

        vcx.update(|window, cx| {
            window.dispatch_action(Box::new(FocusSearch), cx);
        });
        vcx.run_until_parked();

        vcx.update(|_, cx| {
            view.read_with(cx, |app, _| {
                assert!(app.view.advanced_params_expanded);
            });
        });

        // 3. Corrupt state.json is backed up intact and LlamaBayApp::new mounts cleanly with notice
        let corrupt_dir = root.join("corrupt-state");
        std::fs::create_dir_all(&corrupt_dir).unwrap();
        let corrupt_raw = "{not-valid-json";
        std::fs::write(corrupt_dir.join("state.json"), corrupt_raw).unwrap();

        let outcome = AppState::load_from_dir_with_backup(&corrupt_dir).unwrap();
        let (mut recovered_state, backup_path) = match outcome {
            StateLoadOutcome::CorruptBackedUp {
                state, backup_path, ..
            } => (state, backup_path),
            other => panic!("expected CorruptBackedUp, got {other:?}"),
        };
        assert!(backup_path.is_file());
        assert_eq!(std::fs::read_to_string(&backup_path).unwrap(), corrupt_raw);
        // Point to a nonexistent executable so the background probe completes immediately.
        recovered_state.launcher.executable = root.join("missing-llama").display().to_string();

        let corrupt_dir_for_win = corrupt_dir.clone();
        let open_task = cx.update(|cx| {
            use gpui_kit::AppContext as _;
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, move |window, cx| {
                cx.new(|cx| {
                    LlamaBayApp::new(
                        corrupt_dir_for_win,
                        recovered_state,
                        None,
                        Some(backup_path),
                        window,
                        cx,
                    )
                })
            })
        });
        cx.run_until_parked();
        let (_win_handle, corrupt_view) = open_task.await.unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            corrupt_view.read_with(cx, |app, _| {
                assert_eq!(app.editor.state_dir, corrupt_dir);
            });
        });

        let _ = std::fs::remove_dir_all(&root);
    }

    #[gpui_kit::test]
    async fn reset_only_affects_matching_rows(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        let (view, vcx) = cx.add_window_view(|w, cx| {
            LlamaBayApp::new_with_help_fixture(
                std::env::temp_dir().join("llamabay-reset-test"),
                FIXTURE_B13499,
                w,
                cx,
            )
        });
        vcx.update(|w, cx| {
            view.update(cx, |app, cx| {
                for (flag, value) in [
                    ("--model", "model.gguf"),
                    ("--ctx-size", "8192"),
                    ("--port", "12763"),
                ] {
                    app.set_param_value(flag, Some(ParamValue::Text(value.into())), w, cx);
                }
                app.update_search_query("--port".into());
                app.reset_group(llamabay_core::overlay::GroupId::Core, w, cx);
                assert_eq!(app.get_param_text("--port"), "9931");
                assert_eq!(app.get_param_text("--ctx-size"), "8192");
                assert_eq!(app.get_param_text("--model"), "model.gguf");
                app.update_search_query(String::new());
                app.reset_group(llamabay_core::overlay::GroupId::Core, w, cx);
                assert_eq!(app.get_param_text("--model"), "model.gguf");
            })
        });
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    async fn stop_works_while_browser_is_blocked(cx: &mut gpui_kit::TestAppContext) {
        use std::time::Duration;
        cx.update(gpui_kit::init);
        let (view, vcx) = cx.add_window_view(|w, cx| {
            LlamaBayApp::new_with_help_fixture(
                std::env::temp_dir().join("llamabay-browser-test"),
                FIXTURE_B13499,
                w,
                cx,
            )
        });
        let (started, wait_start) = std::sync::mpsc::channel();
        let (release, wait_release) = std::sync::mpsc::channel();
        vcx.update(|w, cx| {
            view.update(cx, |app, cx| {
                app.runtime
                    .runner
                    .start(llamabay_core::runner::LaunchRequest::new(vec![
                        "sleep".into(),
                        "30".into(),
                    ]))
                    .unwrap();
                app.runtime.server_state = ServerState::Ready;
                app.open_url_with(
                    "http://127.0.0.1".into(),
                    move |_| {
                        started.send(()).unwrap();
                        wait_release
                            .recv_timeout(Duration::from_secs(5))
                            .map_err(|e| e.to_string())
                    },
                    w,
                    cx,
                );
            })
        });
        vcx.run_until_parked();
        wait_start.recv_timeout(Duration::from_secs(2)).unwrap();
        vcx.update(|w, cx| {
            view.update(cx, |app, cx| {
                app.stop_server(w, cx);
                assert_eq!(app.runtime.server_state, ServerState::Stopping);
            })
        });
        for _ in 0..100 {
            vcx.run_until_parked();
            if vcx.update(|_, cx| view.read(cx).runtime.server_state == ServerState::Stopped) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            vcx.executor().advance_clock(Duration::from_millis(25));
        }
        vcx.update(|_, cx| assert_eq!(view.read(cx).runtime.server_state, ServerState::Stopped));
        release.send(()).unwrap();
    }
}
