use llamabay_core::catalog::{Catalog, ParamValue};
use llamabay_core::state::{AppState, LauncherConfig, PresetFile, reconcile_with_catalog};
use tempfile::tempdir;

const FIXTURE_B13499: &str = include_str!("fixtures/llama_server_help_b13499.txt");

#[test]
fn strips_secrets_from_state_and_presets() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    let dir = tempdir().unwrap();

    let mut state = AppState::default();
    state
        .params
        .insert("--ctx-size".into(), ParamValue::Text("16384".into()));
    state
        .params
        .insert("--api-key".into(), ParamValue::Text("sk-top-secret".into()));
    state.params.insert(
        "--hf-token".into(),
        ParamValue::Text("hf_secret_123".into()),
    );
    state
        .params
        .insert("--connect-code".into(), ParamValue::Text("999999".into()));

    state.save_to_dir(dir.path(), &catalog).expect("save state");
    let loaded = AppState::load_from_dir(dir.path()).expect("load state");
    assert_eq!(
        loaded.params.get("--ctx-size"),
        Some(&ParamValue::Text("16384".into()))
    );
    assert!(!loaded.params.contains_key("--api-key"));
    assert!(!loaded.params.contains_key("--hf-token"));
    assert!(!loaded.params.contains_key("--connect-code"));

    let preset_path = dir.path().join("my-preset.json");
    let preset = PresetFile::new("Coding", LauncherConfig::default(), &state.params, &catalog);
    preset.save(&preset_path, &catalog).expect("save preset");

    let loaded_preset = PresetFile::load(&preset_path).expect("load preset");
    assert_eq!(loaded_preset.name, "Coding");
    assert!(!loaded_preset.params.contains_key("--api-key"));
    assert!(!loaded_preset.params.contains_key("--hf-token"));
}

#[test]
fn strips_secrets_from_extra_args_and_blocks_unparseable_raw_output() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    let dir = tempdir().unwrap();

    let mut state = AppState::default();
    state.launcher.extra_args =
        "--verbose --api-key DUMMY-TEST --api-key=DUMMY-EQ -hft hf_secret --connect-code=999999 --ctx-size 8192"
            .to_string();

    state.save_to_dir(dir.path(), &catalog).expect("save state");
    let raw_state = std::fs::read_to_string(dir.path().join("state.json")).unwrap();
    assert!(!raw_state.contains("DUMMY-TEST"));
    assert!(!raw_state.contains("DUMMY-EQ"));
    assert!(!raw_state.contains("hf_secret"));
    assert!(!raw_state.contains("999999"));
    assert!(raw_state.contains("--verbose"));
    assert!(raw_state.contains("--ctx-size 8192"));

    let preset_path = dir.path().join("extra-secret-preset.json");
    let preset = PresetFile::new("Extra", state.launcher.clone(), &state.params, &catalog);
    preset.save(&preset_path, &catalog).expect("save preset");
    let raw_preset = std::fs::read_to_string(&preset_path).unwrap();
    assert!(!raw_preset.contains("DUMMY-TEST"));
    assert!(!raw_preset.contains("DUMMY-EQ"));
    assert!(!raw_preset.contains("hf_secret"));
    assert!(!raw_preset.contains("999999"));
    assert!(raw_preset.contains("--verbose"));

    // Unclosed quotes in extra_args must never persist raw secret text to disk.
    state.launcher.extra_args = r#"--api-key "unclosed-secret-token"#.to_string();
    state
        .save_to_dir(dir.path(), &catalog)
        .expect("save state with unclosed quote");
    let raw_unclosed = std::fs::read_to_string(dir.path().join("state.json")).unwrap();
    assert!(!raw_unclosed.contains("unclosed-secret-token"));
}

#[test]
fn detects_unsupported_and_newly_added_flags_on_upgrade() {
    let catalog = Catalog::from_help(FIXTURE_B13499);

    let mut old_params = std::collections::BTreeMap::new();
    // Legacy alias `--model-draft` resolves to `--spec-draft-model` cleanly
    old_params.insert(
        "--model-draft".into(),
        ParamValue::Text("/draft.gguf".into()),
    );
    // Removed flag `--draft-max` (no longer in b13499 catalog) triggers unsupported diff
    old_params.insert("--draft-max".into(), ParamValue::Text("8".into()));
    // Custom obsolete flag also triggers unsupported diff
    old_params.insert("--legacy-removed-flag".into(), ParamValue::Text("1".into()));

    let prev_snapshot = vec!["--model".to_string(), "--ctx-size".to_string()];
    let (normalized, diff) = reconcile_with_catalog(&old_params, &catalog, &prev_snapshot);

    assert_eq!(
        normalized.get("--spec-draft-model"),
        Some(&ParamValue::Text("/draft.gguf".into()))
    );
    assert_eq!(diff.unsupported.len(), 2);
    assert!(diff.unsupported.iter().any(|(k, _)| k == "--draft-max"));
    assert!(
        diff.unsupported
            .iter()
            .any(|(k, _)| k == "--legacy-removed-flag")
    );
    assert!(diff.newly_added.contains(&"--moe-cache-mib".to_string()));
}
