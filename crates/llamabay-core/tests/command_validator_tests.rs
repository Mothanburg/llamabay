use std::net::TcpListener;
use std::path::PathBuf;

use llamabay_core::binary::{BinaryInfo, BinaryMode};
use llamabay_core::catalog::{Catalog, ParamValue};
use llamabay_core::command::{
    build_argv, extract_endpoint_urls, format_command_bash, format_command_powershell,
    split_extra_args,
};
use llamabay_core::validator::{ValidateOptions, validate_launch};
use tempfile::tempdir;

const FIXTURE_B13499: &str = include_str!("fixtures/llama_server_help_b13499.txt");

#[test]
fn extra_args_preserves_windows_backslashes_and_quotes() {
    let tokens = split_extra_args(r#"--model "C:\My Models\qwen 3.gguf" --alias 'my model' -v"#)
        .expect("parse extra args");
    assert_eq!(
        tokens,
        vec![
            "--model",
            r"C:\My Models\qwen 3.gguf",
            "--alias",
            "my model",
            "-v"
        ]
    );
    assert!(split_extra_args(r#"--model "unclosed"#).is_err());
}

#[test]
fn builds_argv_and_shell_previews() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    let mut values = catalog.default_values();
    values.insert(
        "--model".into(),
        ParamValue::Text("/models/my model.gguf".into()),
    );
    values.insert("--kv-offload".into(), ParamValue::Bool(false));
    values.insert("--spec-default".into(), ParamValue::Bool(true));

    let binary = BinaryInfo {
        executable: PathBuf::from("/usr/local/bin/llama"),
        mode: BinaryMode::UnifiedSubcommand("serve".into()),
        version_raw: String::new(),
        version_short: "b13499".into(),
    };

    let argv = build_argv(&binary, &catalog, &values, "--verbose").expect("build argv");
    assert_eq!(argv[0], "/usr/local/bin/llama");
    assert_eq!(argv[1], "serve");
    assert!(argv.contains(&"--no-kv-offload".to_string()));
    assert!(argv.contains(&"--spec-default".to_string()));
    assert!(argv.contains(&"--verbose".to_string()));

    let bash = format_command_bash(&argv);
    assert!(bash.contains("'/models/my model.gguf'"));
    let ps = format_command_powershell(&argv);
    assert!(ps.contains("'/models/my model.gguf'"));

    let ep = extract_endpoint_urls(&values, &catalog);
    assert_eq!(ep.health_url, "http://127.0.0.1:9931/health");
    assert_eq!(ep.openai_base_url, "http://127.0.0.1:9931/v1");

    values.insert("--api-prefix".into(), ParamValue::Text("/local/".into()));
    let ep = extract_endpoint_urls(&values, &catalog);
    assert_eq!(ep.web_url, "http://127.0.0.1:9931/local/");
    assert_eq!(ep.health_url, "http://127.0.0.1:9931/local/health");
}

#[test]
fn validates_port_conflict_json_draft_and_security_warnings() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    let dir = tempdir().unwrap();
    let fake_exe = dir.path().join("llama");
    let fake_model = dir.path().join("model.gguf");
    std::fs::write(&fake_exe, "").unwrap();
    std::fs::write(&fake_model, "").unwrap();

    // Occupy an ephemeral port to trigger port conflict check
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let occupied_port = listener.local_addr().unwrap().port();

    let mut values = catalog.default_values();
    values.insert(
        "--model".into(),
        ParamValue::Text(fake_model.display().to_string()),
    );
    values.insert("--ctx-size".into(), ParamValue::Text("8192".into()));
    values.insert("--host".into(), ParamValue::Text("0.0.0.0".into()));
    values.insert("--port".into(), ParamValue::Text(occupied_port.to_string()));
    values.insert(
        "--chat-template-kwargs".into(),
        ParamValue::Text("{invalid json".into()),
    );
    values.insert(
        "--spec-type".into(),
        ParamValue::List(vec!["draft-simple".into()]),
    );

    let report = validate_launch(
        &fake_exe.display().to_string(),
        "",
        &catalog,
        &values,
        "--ctx-size 4096",
        ValidateOptions::default(),
    );

    assert!(!report.is_ok());
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.focus_key.as_deref() == Some("--chat-template-kwargs"))
    );
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.focus_key.as_deref() == Some("--spec-draft-model"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.focus_key.as_deref() == Some("--api-key"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.focus_key.as_deref() == Some("launcher.extra_args"))
    );

    // Check explicit 127.0.0.1 port conflict
    values.insert("--host".into(), ParamValue::Text("127.0.0.1".into()));
    let report_port = validate_launch(
        &fake_exe.display().to_string(),
        "",
        &catalog,
        &values,
        "",
        ValidateOptions::default(),
    );
    assert!(
        report_port
            .errors
            .iter()
            .any(|e| e.focus_key.as_deref() == Some("--port"))
    );
    drop(listener);
}

#[test]
fn validates_comma_separated_lora_adapters() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    let dir = tempdir().unwrap();
    let fake_exe = dir.path().join("llama");
    let fake_model = dir.path().join("model.gguf");
    let lora_a = dir.path().join("adapter_a.gguf");
    let lora_b = dir.path().join("adapter_b.gguf");
    std::fs::write(&fake_exe, "").unwrap();
    std::fs::write(&fake_model, "").unwrap();
    std::fs::write(&lora_a, "").unwrap();
    std::fs::write(&lora_b, "").unwrap();

    let mut values = catalog.default_values();
    values.insert(
        "--model".into(),
        ParamValue::Text(fake_model.display().to_string()),
    );
    values.insert(
        "--lora".into(),
        ParamValue::Text(format!("{}, {}", lora_a.display(), lora_b.display())),
    );

    let ok_report = validate_launch(
        &fake_exe.display().to_string(),
        "",
        &catalog,
        &values,
        "",
        ValidateOptions {
            check_port: false,
            check_paths: true,
        },
    );
    assert!(
        !ok_report
            .errors
            .iter()
            .any(|e| e.focus_key.as_deref() == Some("--lora")),
        "unexpected --lora error: {:?}",
        ok_report.errors
    );

    let missing = dir.path().join("missing_lora.gguf");
    values.insert(
        "--lora".into(),
        ParamValue::Text(format!("{}, {}", lora_a.display(), missing.display())),
    );
    let err_report = validate_launch(
        &fake_exe.display().to_string(),
        "",
        &catalog,
        &values,
        "",
        ValidateOptions {
            check_port: false,
            check_paths: true,
        },
    );
    assert!(
        err_report
            .errors
            .iter()
            .any(|e| e.focus_key.as_deref() == Some("--lora"))
    );
}
