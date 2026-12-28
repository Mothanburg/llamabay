use std::collections::BTreeMap;
use std::path::PathBuf;

use llamabay_core::binary::{BinaryInfo, BinaryMode};
use llamabay_core::catalog::{Catalog, ParamValue};
use llamabay_core::gguf::find_sibling_mmproj;
use llamabay_core::plan::{LaunchPlan, REDACTED_VALUE};
use llamabay_core::state::{AppState, StateLoadOutcome};
use llamabay_core::validator::ValidateOptions;
use tempfile::tempdir;

const FIXTURE_B13499: &str = include_str!("fixtures/llama_server_help_b13499.txt");

#[test]
fn default_launch_plan_emits_only_host_and_port() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    let mut values = catalog.default_values();
    values.insert("--model".into(), ParamValue::Text("/models/a.gguf".into()));

    let binary = BinaryInfo {
        executable: PathBuf::from("/usr/local/bin/llama"),
        mode: BinaryMode::UnifiedSubcommand("serve".into()),
        version_raw: String::new(),
        version_short: "b13499".into(),
    };

    let plan = LaunchPlan::build(
        Some(&binary),
        "/usr/local/bin/llama",
        None,
        "",
        &catalog,
        &values,
        "",
        ValidateOptions {
            check_port: false,
            check_paths: false,
        },
    );

    assert!(plan.argv.contains(&"--host".to_string()));
    assert!(plan.argv.contains(&"127.0.0.1".to_string()));
    assert!(plan.argv.contains(&"--port".to_string()));
    assert!(plan.argv.contains(&"9931".to_string()));
    // Upstream defaults must NOT be force-injected when untouched by the user.
    assert!(!plan.argv.contains(&"--ctx-size".to_string()));
    assert!(!plan.argv.contains(&"--n-gpu-layers".to_string()));
    assert!(!plan.argv.contains(&"--flash-attn".to_string()));
    assert!(!plan.argv.contains(&"--reasoning".to_string()));
    assert!(!plan.argv.contains(&"--parallel".to_string()));
}

#[test]
fn launch_plan_redacts_secrets_and_honors_extra_args_endpoint_overrides() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    let mut values = catalog.default_values();
    values.insert("--model".into(), ParamValue::Text("~/models/a.gguf".into()));
    values.insert(
        "--api-key".into(),
        ParamValue::Text("sk-structured-secret".into()),
    );

    let binary = BinaryInfo {
        executable: PathBuf::from("/usr/local/bin/llama"),
        mode: BinaryMode::UnifiedSubcommand("serve".into()),
        version_raw: String::new(),
        version_short: "b13499".into(),
    };

    let plan = LaunchPlan::build(
        Some(&binary),
        "/usr/local/bin/llama",
        None,
        "",
        &catalog,
        &values,
        "--port 11435 --host 0.0.0.0 -hft=hf_extra_secret",
        ValidateOptions {
            check_port: false,
            check_paths: false,
        },
    );

    assert!(plan.has_secrets);
    assert!(!plan.command_bash_redacted.contains("sk-structured-secret"));
    assert!(!plan.command_bash_redacted.contains("hf_extra_secret"));
    assert!(
        !plan
            .command_powershell_redacted
            .contains("sk-structured-secret")
    );
    assert!(plan.command_bash_redacted.contains(REDACTED_VALUE));
    assert!(plan.command_bash_full.contains("sk-structured-secret"));
    assert!(plan.command_bash_full.contains("hf_extra_secret"));

    // Endpoint reflects extra_args overrides (--port 11435, --host 0.0.0.0 -> 127.0.0.1)
    assert_eq!(plan.endpoint.port, 11435);
    assert_eq!(plan.endpoint.health_url, "http://127.0.0.1:11435/health");
    assert_eq!(plan.endpoint.openai_base_url, "http://127.0.0.1:11435/v1");

    // Tilde expansion occurs when HOME/USERPROFILE is set
    if std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .is_some()
    {
        let model_idx = plan.argv.iter().position(|a| a == "--model").unwrap();
        assert!(!plan.argv[model_idx + 1].starts_with("~/"));
    }
}

#[test]
fn corrupt_state_is_backed_up_and_preserved_unsupported_survives_save() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    let dir = tempdir().unwrap();

    // Write intentionally corrupt JSON
    std::fs::write(dir.path().join("state.json"), "{broken json!!!").unwrap();
    let outcome = AppState::load_from_dir_with_backup(dir.path()).expect("load with backup");
    match outcome {
        StateLoadOutcome::CorruptBackedUp {
            state, backup_path, ..
        } => {
            assert_eq!(state, AppState::default());
            assert!(backup_path.is_file());
            assert_eq!(
                std::fs::read_to_string(&backup_path).unwrap(),
                "{broken json!!!"
            );
        }
        other => panic!("expected CorruptBackedUp, got {other:?}"),
    }

    // Preserved unsupported flags survive saves (except secrets, which must still be stripped)
    let mut state = AppState::default();
    let mut unsupported = BTreeMap::new();
    unsupported.insert("--legacy-flag".into(), ParamValue::Text("42".into()));
    unsupported.insert("--api-key".into(), ParamValue::Text("must-not-save".into()));
    state.preserved_unsupported = unsupported;

    state.save_to_dir(dir.path(), &catalog).expect("save state");
    let loaded = AppState::load_from_dir(dir.path()).expect("reload state");
    assert_eq!(
        loaded.preserved_unsupported.get("--legacy-flag"),
        Some(&ParamValue::Text("42".into()))
    );
    assert!(!loaded.preserved_unsupported.contains_key("--api-key"));
}

#[test]
fn two_phase_mmproj_finder_handles_large_directories_fast() {
    let dir = tempdir().unwrap();
    let model = dir.path().join("qwen3-vl-8b.gguf");
    std::fs::write(&model, b"not-a-valid-gguf").unwrap();

    // Create 12 unrelated dummy .gguf files (> 8 fallback cap) plus 1 filename-matched mmproj
    for i in 0..12 {
        std::fs::write(dir.path().join(format!("unrelated-{i}.gguf")), b"junk").unwrap();
    }
    let mmproj = dir.path().join("qwen3-vl-mmproj-f16.gguf");
    std::fs::write(&mmproj, b"not-even-valid-header").unwrap();

    let found = find_sibling_mmproj(&model);
    assert_eq!(found, vec![mmproj]);
}

#[cfg(unix)]
#[test]
fn binary_probe_respects_timeout_and_cancel() {
    use llamabay_core::binary::probe_binary_with_options;
    use std::os::unix::fs::PermissionsExt as _;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::{Duration, Instant};

    let dir = tempdir().unwrap();
    let slow_bin = dir.path().join("llama-server");
    std::fs::write(&slow_bin, "#!/bin/sh\nsleep 10\n").unwrap();
    let mut perms = std::fs::metadata(&slow_bin).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&slow_bin, perms).unwrap();

    // 1. Timeout test
    let start = Instant::now();
    let err = probe_binary_with_options(&slow_bin, Some("none"), Duration::from_millis(200), None)
        .unwrap_err();
    assert!(err.is_timeout, "expected timeout error, got: {err:?}");
    assert!(start.elapsed() < Duration::from_secs(3));

    // 2. Cancellation test
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_trigger = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(120));
        cancel_trigger.store(true, Ordering::SeqCst);
    });
    let start_cancel = Instant::now();
    let err_cancel = probe_binary_with_options(
        &slow_bin,
        Some("none"),
        Duration::from_secs(10),
        Some(&cancel),
    )
    .unwrap_err();
    assert!(
        err_cancel.is_cancelled,
        "expected cancelled error, got: {err_cancel:?}"
    );
    assert!(start_cancel.elapsed() < Duration::from_secs(3));
}

#[cfg(unix)]
#[test]
fn explicit_mode_must_return_server_help() {
    use llamabay_core::binary::probe_binary;
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let bin = dir.path().join("llama");
    std::fs::write(&bin,"#!/bin/sh\nif [ \"$1\" = server ]; then echo '--port N          port'; echo '--host HOST          host'; else echo 'Usage: llama <command>'; fi\n").unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(probe_binary(&bin, Some("none")).is_err());
    assert!(probe_binary(&bin, Some("serve")).is_err());
    assert_eq!(
        probe_binary(&bin, None).unwrap().0.mode.subcommand(),
        Some("server")
    );
}

#[test]
fn effective_arguments_cover_sources_overrides_ui_risks_and_curl() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    let dir = tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let build = |values: &_, extra: &str| {
        LaunchPlan::build(
            None,
            exe.to_str().unwrap(),
            None,
            dir.path().to_str().unwrap(),
            &catalog,
            values,
            extra,
            ValidateOptions {
                check_port: false,
                check_paths: true,
            },
        )
    };
    let mut values = catalog.default_values();
    values.insert("--hf-repo".into(), ParamValue::Text("owner/model".into()));
    values.insert("--hf-file".into(), ParamValue::Text("remote.gguf".into()));
    assert_eq!(
        catalog.get("--hf-file").unwrap().widget,
        llamabay_core::overlay::WidgetKind::Text
    );
    assert!(build(&values, "").validation.is_ok());
    values = catalog.default_values();
    values.insert("--port".into(), ParamValue::Text("77777".into()));
    let plan = build(
        &values,
        r#"--models-dir . --port=11743 --host 192.168.1.10 --agent --no-webui -a 'a"b' "#,
    );
    assert!(plan.validation.is_ok(), "{:?}", plan.validation.errors);
    assert!(
        plan.validation
            .warnings
            .iter()
            .any(|w| w.focus_key.as_deref() == Some("--api-key"))
    );
    assert!(
        plan.validation
            .warnings
            .iter()
            .any(|w| w.focus_key.is_none())
    );
    assert!(!plan.endpoint.webui_enabled);
    assert_eq!(plan.endpoint.port, 11743);
    let cmd = shlex::split(&plan.endpoint.curl_snippet(None)).unwrap();
    let json: serde_json::Value = serde_json::from_str(cmd.last().unwrap()).unwrap();
    assert_eq!(json["model"], "a\"b");
    let plan = build(
        &catalog.default_values(),
        "--models-dir . --api-key=demo-test --api-prefix /local --no-ui",
    );
    assert!(!plan.endpoint.webui_enabled);
    let curl = plan.endpoint.curl_snippet(None);
    assert!(curl.contains("$LLAMA_API_KEY") && !curl.contains("demo-test"));
    assert!(curl.contains("/local/v1/chat/completions"));
    std::fs::write(dir.path().join("bad.gguf"), b"{}").unwrap();
    assert!(
        !build(&catalog.default_values(), "-m bad.gguf")
            .validation
            .is_ok()
    );
    std::fs::write(dir.path().join("bad.gguf"), b"GGUF\x09\0\0\0").unwrap();
    let plan = build(&catalog.default_values(), "-m bad.gguf");
    assert!(plan.validation.is_ok() && !plan.validation.warnings.is_empty());
}
