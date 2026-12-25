use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use llamabay_core::catalog::Catalog;
use llamabay_core::i18n;

const FIXTURE_B13499: &str = include_str!("fixtures/llama_server_help_b13499.txt");

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn parse_yaml_keys(path: &Path) -> BTreeSet<String> {
    let content = fs::read_to_string(path).expect("read locale yaml");
    let mut keys = BTreeSet::new();
    let mut section: Option<String> = None;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') && !line.starts_with('\t') && trimmed.ends_with(':') {
            section = Some(trimmed.trim_end_matches(':').to_string());
        } else if line.starts_with("  ")
            && let Some(sec) = &section
            && let Some((k, _)) = trimmed.split_once(':')
        {
            let key = k.trim();
            if !key.is_empty() {
                keys.insert(format!("{sec}.{key}"));
            }
        }
    }
    keys
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs_files(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
}

fn is_valid_i18n_key(s: &str) -> bool {
    s.contains('.')
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
}

fn extract_referenced_keys(src: &str, out: &mut BTreeSet<String>) {
    for prefix in ["i18n::tr(", "i18n::tr_fmt(", "i18n_key: Some("] {
        let mut rest = src;
        while let Some(idx) = rest.find(prefix) {
            let after = rest[idx + prefix.len()..].trim_start();
            if let Some(after_quote) = after.strip_prefix('"')
                && let Some(end) = after_quote.find('"')
            {
                let candidate = &after_quote[..end];
                if is_valid_i18n_key(candidate) {
                    out.insert(candidate.to_string());
                }
            }
            rest = &rest[idx + prefix.len()..];
        }
    }

    let mut rest = src;
    while let Some(idx) = rest.find("\"group.") {
        let after_quote = &rest[idx + 1..];
        if let Some(end) = after_quote.find('"') {
            let candidate = &after_quote[..end];
            if is_valid_i18n_key(candidate) {
                out.insert(candidate.to_string());
            }
        }
        rest = &rest[idx + 7..];
    }
}

/// Sequential runtime test covering all locale-switching assertions so global `rust_i18n`
/// state never races across parallel test threads.
#[test]
fn locales_are_compiled_in_sync_and_parameter_titles_never_parrot() {
    let root = workspace_root();
    let en_keys = parse_yaml_keys(&root.join("locales/en.yml"));
    let zh_keys = parse_yaml_keys(&root.join("locales/zh-CN.yml"));

    assert!(!en_keys.is_empty());
    assert_eq!(
        en_keys, zh_keys,
        "locales/en.yml and locales/zh-CN.yml must contain identical keys"
    );

    // Collect every i18n key referenced across both crates' source files.
    let mut rs_files = Vec::new();
    collect_rs_files(&root.join("crates/llamabay-core/src"), &mut rs_files);
    collect_rs_files(&root.join("crates/llamabay/src"), &mut rs_files);
    let mut referenced = BTreeSet::new();
    for file in &rs_files {
        let src = fs::read_to_string(file).expect("read rs source");
        extract_referenced_keys(&src, &mut referenced);
    }

    for required in [
        "header.more",
        "browser.quick_settings",
        "browser.advanced_params",
        "launcher.onboarding_title",
        "drawer.logs_count",
    ] {
        assert!(
            referenced.contains(required),
            "expected key {required} to be referenced in source"
        );
    }

    // Verify EVERY YAML key and EVERY referenced source key resolves at runtime in both locales.
    for locale in ["en", "zh-CN"] {
        i18n::set_locale(locale);
        for key in &en_keys {
            let val = i18n::tr(key);
            assert!(
                val != *key && !val.trim().is_empty(),
                "stale or missing compiled translation for '{key}' in locale '{locale}' (got '{val}')"
            );
        }
        for key in &referenced {
            let val = i18n::tr(key);
            assert!(
                val != *key && !val.trim().is_empty(),
                "referenced key '{key}' did not resolve in locale '{locale}'"
            );
        }
    }

    let catalog = Catalog::from_help(FIXTURE_B13499);

    // Check English curated titles & anti-parroting
    i18n::set_locale("en");
    let perf = catalog.get("--perf").expect("--perf present");
    assert_eq!(perf.curated_title().as_deref(), Some("Performance Timings"));
    assert_eq!(perf.title(), "Performance Timings");

    let spec_threads = catalog
        .get("--spec-draft-threads")
        .expect("--spec-draft-threads present");
    assert_eq!(
        spec_threads.curated_title().as_deref(),
        Some("Draft Model CPU Threads")
    );

    for flag in [
        "--kv-offload",
        "--cont-batching",
        "--warmup",
        "--cache-prompt",
        "--reasoning-budget",
        "--no-host",
    ] {
        let spec = catalog
            .get(flag)
            .unwrap_or_else(|| panic!("missing {flag}"));
        assert!(
            spec.curated_title().is_some(),
            "expected curated title for {flag}"
        );
    }

    // Uncurated niche flag must NOT parrot via prettify_flag; it falls back to canonical flag + short_help
    let niche = catalog
        .get("--yarn-beta-slow")
        .expect("--yarn-beta-slow present");
    assert!(niche.curated_title().is_none());
    assert_eq!(niche.title(), "--yarn-beta-slow");
    let niche_help = niche.short_help().expect("short_help present");
    assert!(!niche_help.contains("(default:"));
    assert!(!niche_help.contains("(env:"));
    assert!(niche_help.contains("YaRN"));

    // Check Chinese curated titles & ensure no curated title embeds its own (--flag) suffix
    i18n::set_locale("zh-CN");
    assert_eq!(perf.curated_title().as_deref(), Some("性能耗时统计"));
    assert_eq!(
        spec_threads.curated_title().as_deref(),
        Some("草稿模型 CPU 线程数")
    );

    for locale in ["en", "zh-CN"] {
        i18n::set_locale(locale);
        for spec in &catalog.params {
            if let Some(title) = spec.curated_title() {
                let dup_suffix = format!("({})", spec.canonical_flag);
                assert!(
                    !title.contains(&dup_suffix),
                    "curated title '{title}' for {} in '{locale}' redundantly repeats {dup_suffix}",
                    spec.canonical_flag
                );
            }
        }
    }

    // Edge cases for short_help extraction
    let synthetic = "\
----- common params -----
--custom-link                           use full-size SWA cache (default: false)
                                        [(more
                                        info)](https://example.com/pr/1)
                                        (env: LLAMA_ARG_CUSTOM_LINK)
--custom-values                         set the verbosity threshold. Messages are filtered. Values:
                                        - 0: silent
                                        - 1: verbose
--custom-empty
--custom-utf8                           超长多字节说明：这是一个用于测试在超过九十六个字符时能否安全截断而不会发生字节边界切片崩溃的示例参数描述文本内容继续延伸以确保超过长度限制再补一段文字让总字符数稳稳超过一百个汉字验证截断逻辑与省略号追加行为完全正常
";
    let synth_cat = Catalog::from_help(synthetic);
    let link_spec = synth_cat.get("--custom-link").unwrap();
    assert_eq!(
        link_spec.short_help().as_deref(),
        Some("Use full-size SWA cache")
    );

    let values_spec = synth_cat.get("--custom-values").unwrap();
    assert_eq!(
        values_spec.short_help().as_deref(),
        Some("Set the verbosity threshold. Messages are filtered")
    );

    let empty_spec = synth_cat.get("--custom-empty").unwrap();
    assert_eq!(empty_spec.short_help(), None);

    let utf8_spec = synth_cat.get("--custom-utf8").unwrap();
    let utf8_help = utf8_spec.short_help().unwrap();
    assert!(utf8_help.ends_with('…'));
    assert!(utf8_help.chars().count() <= 96);

    // Restore default locale for cleanliness
    i18n::set_locale("en");
}
