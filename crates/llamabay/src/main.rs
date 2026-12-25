//! LlamaBay (`llamabay`) — Cross-platform single-binary GUI launcher for `llama.cpp` server.

mod app;
mod assets;
mod dialogs;
mod header;
mod launcher_bar;
mod log_drawer;
mod param_browser;
mod param_row;
mod theme;

use std::path::PathBuf;

use gpui_kit::{
    AppContext as _, Bounds, KeyBinding, TaskExt as _, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};
use llamabay_core::i18n;
use llamabay_core::state::{AppState, PresetFile, resolve_state_dir};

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
    let initial_state = AppState::load_from_dir(&state_dir).unwrap_or_default();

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

            gpui_kit::open_window(options, cx, move |window, cx| {
                let entity = cx.new(|cx| {
                    LlamaBayApp::new(
                        state_dir_clone,
                        initial_state_clone,
                        preset_clone,
                        window,
                        cx,
                    )
                });
                let weak = entity.downgrade();
                window.on_window_should_close(cx, move |_, cx| {
                    if let Some(app) = weak.upgrade() {
                        app.update(cx, |a, _| a.shutdown());
                    }
                    true
                });
                entity
            })
            .detach_and_log_err(cx);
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
    async fn app_mounts_searches_switches_locale_and_updates_command(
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
                assert!(app.catalog.params.len() >= 210);
                assert!(app.command_bash.contains("serve"));
                assert!(app.command_bash.contains("--port 9931"));
            });
        });

        // Switch locale en -> zh-CN and verify placeholders update immediately
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.toggle_locale(window, cx);
                assert_eq!(app.locale, "zh-CN");
                assert_eq!(i18n::tr("header.start"), "启动");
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

        // Update search query -> filters params and expands matching group
        vcx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.update_search_query("moe-cache".into());
                assert!(app.visible_param_count() >= 1);
                assert!(app.visible_param_count() < 15);
                cx.notify();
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
                assert!(app.command_bash.contains("--ctx-size 32768"));
                assert!(app.command_powershell.contains("--ctx-size 32768"));
            });
        });
        vcx.run_until_parked();

        // Typing partial model paths must not pollute recent_models
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.set_model_path("/tmp/a.gg".into(), window, cx);
                app.set_model_path("/tmp/a.ggu".into(), window, cx);
                assert!(app.app_state.recent_models.is_empty());
            });
        });
        vcx.run_until_parked();

        // Editing executable input invalidates cached binary_info and updates preview
        let exec_input = vcx.update(|_, cx| {
            view.read_with(cx, |app, _| {
                assert!(app.binary_info.is_some());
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
                assert!(app.binary_info.is_none());
                assert!(app.command_bash.starts_with("/bin/sh"));
            });
        });

        // Duplicate start_server while active must be idempotent and keep logs intact
        vcx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.server_state = ServerState::Running;
                app.logs.push("existing server output".into());
                app.start_server(window, cx);
                assert_eq!(app.server_state, ServerState::Running);
                assert_eq!(app.logs.len(), 1);
                assert_eq!(app.logs[0], "existing server output");
            });
        });
        vcx.run_until_parked();
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    async fn startup_preset_preserves_params_after_real_binary_probe(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use std::os::unix::fs::PermissionsExt as _;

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

        let mock_bin = root.join("llama-server");
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  echo \"version: 1.2.0-dev (build 13499)\"\nelse\n  cat \"{}\"\nfi\n",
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

        let (view, vcx) = cx.add_window_view(|window, cx| {
            LlamaBayApp::new(
                state_dir,
                AppState::default(),
                Some((preset_path, preset)),
                window,
                cx,
            )
        });
        vcx.run_until_parked();

        vcx.update(|_, cx| {
            view.read_with(cx, |app, _| {
                assert!(app.binary_info.is_some());
                assert_eq!(app.get_param_text("--model"), "/tmp/example.gguf");
                assert_eq!(app.get_param_text("--ctx-size"), "32768");
                assert_eq!(app.get_param_text("--port"), "10661");
                assert!(app.command_bash.contains("--port 10661"));
                assert!(app.command_bash.contains("--ctx-size 32768"));
            });
        });

        let _ = std::fs::remove_dir_all(&root);
    }
}
