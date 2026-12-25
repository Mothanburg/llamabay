use llamabay_core::binary::{looks_like_server_help, parse_devices_output};
use llamabay_core::catalog::Catalog;
use llamabay_core::introspect::{InferredKind, parse_help};
use llamabay_core::overlay::{GroupId, WidgetKind};

const FIXTURE_B13499: &str = include_str!("fixtures/llama_server_help_b13499.txt");

#[test]
fn parses_real_b13499_help_cleanly() {
    let raw = parse_help(FIXTURE_B13499);
    assert!(
        raw.len() >= 220,
        "expected >= 220 raw params, got {}",
        raw.len()
    );

    // Every parsed entry must have a non-empty canonical flag starting with '-'
    for p in &raw {
        assert!(
            p.canonical_flag.starts_with('-'),
            "malformed canonical flag: {:?}",
            p
        );
        assert!(!p.flags.is_empty());
    }

    // Check multi-line `allowed values:` with f8_e4m3
    let ctk = raw
        .iter()
        .find(|p| p.canonical_flag == "--cache-type-k")
        .expect("--cache-type-k missing");
    match &ctk.kind {
        InferredKind::Enum(vals) => {
            assert!(vals.contains(&"f8_e4m3".to_string()), "got {:?}", vals);
            assert!(vals.contains(&"q8_0".to_string()), "got {:?}", vals);
            assert!(vals.contains(&"q5_1".to_string()), "got {:?}", vals);
        }
        other => panic!("expected Enum for --cache-type-k, got {:?}", other),
    }
    assert_eq!(ctk.default_value.as_deref(), Some("f16"));
    assert_eq!(ctk.env_var.as_deref(), Some("LLAMA_ARG_CACHE_TYPE_K"));

    // Check tristate negatable pairs
    let kvo = raw
        .iter()
        .find(|p| p.canonical_flag == "--kv-offload")
        .expect("--kv-offload missing");
    assert_eq!(kvo.kind, InferredKind::Tristate);
    assert_eq!(kvo.negative_flag.as_deref(), Some("--no-kv-offload"));

    let perf = raw
        .iter()
        .find(|p| p.canonical_flag == "--perf")
        .expect("--perf missing");
    assert_eq!(perf.kind, InferredKind::Tristate);
    assert_eq!(perf.negative_flag.as_deref(), Some("--no-perf"));

    // Check inline enums
    let fa = raw
        .iter()
        .find(|p| p.canonical_flag == "--flash-attn")
        .expect("--flash-attn missing");
    assert_eq!(
        fa.kind,
        InferredKind::Enum(vec!["on".into(), "off".into(), "auto".into()])
    );

    let rope = raw
        .iter()
        .find(|p| p.canonical_flag == "--rope-scaling")
        .expect("--rope-scaling missing");
    assert_eq!(
        rope.kind,
        InferredKind::Enum(vec!["none".into(), "linear".into(), "yarn".into()])
    );

    // Check newly added 2026 flags discovered automatically
    assert!(raw.iter().any(|p| p.canonical_flag == "--moe-cache-mib"));
    assert!(raw.iter().any(|p| p.canonical_flag == "--lazy-mode"));

    // Check removed speculative flags marked deprecated_or_removed
    let removed_draft = raw
        .iter()
        .find(|p| p.flags.contains(&"--draft-max".to_string()))
        .expect("removed --draft-max should be parsed");
    assert!(removed_draft.deprecated_or_removed);
}

#[test]
fn catalog_merges_overlay_and_filters_excluded() {
    let catalog = Catalog::from_help(FIXTURE_B13499);
    assert!(
        catalog.params.len() >= 210,
        "expected >= 210 catalog params, got {}",
        catalog.params.len()
    );

    // Meta & shortcut flags excluded
    assert!(!catalog.contains_flag("--help"));
    assert!(!catalog.contains_flag("--version"));
    assert!(!catalog.contains_flag("--list-devices"));
    assert!(!catalog.contains_flag("--fim-qwen-7b-default"));
    assert!(!catalog.contains_flag("--gpt-oss-20b-default"));
    assert!(!catalog.contains_flag("--vision-gemma-4b-default"));
    assert!(!catalog.contains_flag("--embd-gemma-default"));
    assert!(!catalog.contains_flag("--draft-max")); // removed in b13499

    // --spec-default retained!
    assert!(catalog.contains_flag("--spec-default"));

    // Alias lookup works across new & legacy names
    assert_eq!(catalog.resolve_flag("-c"), Some("--ctx-size"));
    assert_eq!(
        catalog.resolve_flag("--model-draft"),
        Some("--spec-draft-model")
    );

    // Curated overlay applied cleanly while preserving binary's real enum choices
    let spec_type = catalog.get("--spec-type").expect("--spec-type missing");
    assert_eq!(spec_type.group, GroupId::Speculative);
    assert_eq!(spec_type.widget, WidgetKind::MultiSelect);
    assert!(spec_type.choices.contains(&"draft-dflash2".to_string()));
    assert!(spec_type.choices.contains(&"draft-lilicorr".to_string()));

    let api_key = catalog.get("--api-key").expect("--api-key missing");
    assert!(api_key.secret);
    assert_eq!(api_key.widget, WidgetKind::Password);

    let temp = catalog.get("--temp").expect("--temp missing");
    assert_eq!(temp.group, GroupId::Sampling);
    assert_eq!(temp.widget, WidgetKind::SliderFloat);

    // --tools parses `available tools:` list and includes "all"
    let tools = catalog.get("--tools").expect("--tools missing");
    assert_eq!(tools.widget, WidgetKind::MultiSelect);
    assert!(tools.choices.contains(&"all".to_string()));
    assert!(tools.choices.contains(&"read_file".to_string()));
    assert!(tools.choices.contains(&"exec_shell_command".to_string()));
    assert!(tools.choices.contains(&"get_info".to_string()));
}

#[test]
fn parses_indented_fork_options_without_bullet_false_positives() {
    let fork_help = "\
----- common params -----
  -m, --model FNAME                     model path
                                        - bullet note inside description
  --custom-fork-flag N                  custom fork option (default: 4)
";
    let parsed = parse_help(fork_help);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].canonical_flag, "--model");
    assert_eq!(parsed[1].canonical_flag, "--custom-fork-flag");
    assert_eq!(parsed[1].default_value.as_deref(), Some("4"));
}

#[test]
fn server_help_detector_distinguishes_server_from_cli() {
    assert!(looks_like_server_help(FIXTURE_B13499));
    let cli_help = "\
----- common params -----
-m, --model FNAME                       model path
-c, --ctx-size N                        context size
";
    assert!(!looks_like_server_help(cli_help));
}

#[test]
fn parses_list_devices_output() {
    let sample = "Available devices:\n  Vulkan0: Intel(R) Graphics (RPL-S) (23827 MiB, 20079 MiB free)\n  CUDA0: NVIDIA GeForce RTX 4090 (24564 MiB, 24000 MiB free)\n";
    let devs = parse_devices_output(sample);
    assert_eq!(devs.len(), 2);
    assert_eq!(devs[0].id, "Vulkan0");
    assert!(devs[0].description.contains("Intel"));
    assert_eq!(devs[1].id, "CUDA0");
}

#[test]
fn parses_standalone_legacy_llama_server_help() {
    let legacy_help = "\
----- common params -----
-m,    --model FNAME                    model path (env: LLAMA_ARG_MODEL)
-c,    --ctx-size N                     size of the prompt context (default: 4096)
-ngl,  --gpu-layers N                   number of layers to store in VRAM
--mmap, --no-mmap                       memory-map model (default: enabled)
--mlock                                 force system to keep model in RAM (default: false)
-md,   --model-draft FNAME              draft model for speculative decoding
-td,   --threads-draft N                number of threads for draft generation

----- example-specific params -----
--host HOST                             ip address to listen (default: 127.0.0.1)
--port PORT                             port to listen (default: 8080)
--api-key KEY                           API key to use for authentication
";
    assert!(looks_like_server_help(legacy_help));
    let catalog = Catalog::from_help(legacy_help);
    assert!(catalog.contains_flag("--model"));
    assert!(catalog.contains_flag("--mmap"));
    assert!(catalog.contains_flag("--mlock"));
    assert_eq!(catalog.resolve_flag("-ngl"), Some("--gpu-layers"));
    assert_eq!(catalog.resolve_flag("-md"), Some("--model-draft"));

    let mmap = catalog.get("--mmap").expect("--mmap present");
    assert_eq!(mmap.widget, WidgetKind::Tristate);
    assert_eq!(mmap.negative_flag.as_deref(), Some("--no-mmap"));
    assert!(mmap.curated_title().is_some());

    let mlock = catalog.get("--mlock").expect("--mlock present");
    assert!(mlock.curated_title().is_some());

    let draft = catalog.get("--model-draft").expect("--model-draft present");
    assert!(draft.curated_title().is_some());
}

#[test]
fn parses_fork_custom_section_and_indented_help() {
    let fork_help = "\
----- common params -----
  -m, --model FNAME                     model path
                                        - note: supports split GGUF shards
  -c, --ctx-size N                      prompt context size (default: 4096)

----- example-specific params -----
  --host HOST                           listen host (default: 127.0.0.1)
  --port PORT                           listen port (default: 8080)

----- ik_llama params -----
  --iqk-mul-mat                         enable custom IQK matrix multiplication kernels (default: true)
                                        - note: recommended for quantized MoE models
  --smart-expert-reduction N            prune low-weight MoE experts dynamically (default: 0)
";
    assert!(looks_like_server_help(fork_help));
    let raw = parse_help(fork_help);
    assert_eq!(raw.len(), 6);

    let catalog = Catalog::from_help(fork_help);
    let iqk = catalog.get("--iqk-mul-mat").expect("--iqk-mul-mat present");
    assert_eq!(iqk.group, GroupId::Other);
    assert!(iqk.curated_title().is_none());
    assert_eq!(iqk.title(), "--iqk-mul-mat");
    let help_summary = iqk.short_help().expect("short_help present");
    assert!(help_summary.contains("IQK matrix multiplication"));
    assert!(!help_summary.contains("default:"));

    let ser = catalog
        .get("--smart-expert-reduction")
        .expect("--smart-expert-reduction present");
    assert_eq!(ser.group, GroupId::Other);
    assert_eq!(ser.default_display.as_deref(), Some("0"));
}

#[test]
fn probes_local_llama_binary_if_installed() {
    if let Some((info, help)) = llamabay_core::binary::detect_default_binary() {
        let catalog = Catalog::from_help(&help);
        assert!(
            catalog.params.len() >= 150,
            "expected >= 150 introspected params from {}, got {}",
            info.executable.display(),
            catalog.params.len()
        );
        let devices = llamabay_core::binary::probe_devices(&info).expect("probe --list-devices");
        let _ = devices;
    }
}
