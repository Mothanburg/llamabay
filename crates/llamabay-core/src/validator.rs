//! Pre-launch parameter and environment validation.

use std::collections::HashSet;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use rust_i18n::t;

use crate::binary::resolve_executable;
use crate::catalog::{Catalog, ParamSpec, ParamValue, ParamValues};
use crate::command::{effective_values, split_extra_args};
use crate::overlay::WidgetKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub message: String,
    pub focus_key: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationReport {
    pub errors: Vec<ValidationIssue>,
    pub warnings: Vec<ValidationIssue>,
}

impl ValidationReport {
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn add_error(&mut self, message: impl Into<String>, focus_key: Option<String>) {
        self.errors.push(ValidationIssue {
            message: message.into(),
            focus_key,
        });
    }

    pub fn add_warning(&mut self, message: impl Into<String>, focus_key: Option<String>) {
        self.warnings.push(ValidationIssue {
            message: message.into(),
            focus_key,
        });
    }
}

/// Options controlling validation checks (useful for disabling port/path checks in offline dry-runs).
#[derive(Debug, Clone, Copy)]
pub struct ValidateOptions {
    pub check_port: bool,
    pub check_paths: bool,
}

impl Default for ValidateOptions {
    fn default() -> Self {
        Self {
            check_port: true,
            check_paths: true,
        }
    }
}

/// Validate the complete launch configuration before spawning `llama-server`.
pub fn validate_launch(
    executable: &str,
    working_dir: &str,
    catalog: &Catalog,
    values: &ParamValues,
    extra_args: &str,
    opts: ValidateOptions,
) -> ValidationReport {
    let mut report = ValidationReport::default();

    let exe_trimmed = executable.trim();
    if exe_trimmed.is_empty() {
        report.add_error(
            t!("validation.executable_missing").into_owned(),
            Some("launcher.executable".into()),
        );
    } else if opts.check_paths {
        let exe_expanded = expand_tilde(exe_trimmed);
        if resolve_executable(&exe_expanded.to_string_lossy()).is_none() {
            report.add_error(
                t!("validation.executable_not_found", path = exe_trimmed).into_owned(),
                Some("launcher.executable".into()),
            );
        }
    }

    let workdir_trimmed = working_dir.trim();
    let workdir = if workdir_trimmed.is_empty() {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    } else {
        let p = expand_tilde(workdir_trimmed);
        if opts.check_paths && !p.is_dir() {
            report.add_error(
                t!(
                    "validation.workdir_not_found",
                    path = p.display().to_string()
                )
                .into_owned(),
                Some("launcher.working_dir".into()),
            );
        }
        p
    };

    let structured = values;
    let (effective, overrides) = effective_values(catalog, values, extra_args);
    let values = &effective;
    let get_str = |flag: &str| -> String {
        let key = catalog.resolve_flag(flag).unwrap_or(flag);
        values
            .get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };

    let get_bool = |flag: &str| -> bool {
        let key = catalog.resolve_flag(flag).unwrap_or(flag);
        values.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
    };

    // Require a model file OR an alternative model source (HF, URL, Docker, Router dir/preset).
    let model_sources = [
        "--model",
        "--model-url",
        "--hf-repo",
        "--docker-repo",
        "--models-dir",
        "--models-preset",
    ];
    let has_model_source = model_sources.iter().any(|f| !get_str(f).is_empty());
    if !has_model_source {
        report.add_error(
            t!("validation.model_missing").into_owned(),
            Some("--model".into()),
        );
    }

    // Speculative draft validation
    let spec_types = catalog
        .resolve_flag("--spec-type")
        .and_then(|k| values.get(k))
        .map(ParamValue::as_list)
        .unwrap_or_default();
    let spec_default = get_bool("--spec-default");
    let needs_draft = spec_types.iter().any(|s| s.starts_with("draft-"));
    if needs_draft && !spec_default {
        let draft_model = get_str("--model-draft");
        let draft_hf = get_str("--hf-repo-draft");
        if draft_model.is_empty() && draft_hf.is_empty() {
            let focus = catalog
                .resolve_flag("--model-draft")
                .unwrap_or("--model-draft")
                .to_string();
            report.add_error(
                t!("validation.draft_model_missing").into_owned(),
                Some(focus),
            );
        }
    }
    if spec_default && !spec_types.is_empty() {
        report.add_warning(
            t!("validation.spec_default_and_type").into_owned(),
            Some("--spec-type".into()),
        );
    }

    // Per-parameter checks
    for spec in &catalog.params {
        if !overrides.contains(&spec.canonical_flag) && !spec.is_applicable(values, catalog) {
            continue;
        }
        let Some(value) = values.get(&spec.canonical_flag) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }

        if spec.canonical_flag == "--port" {
            continue;
        }
        match spec.widget {
            WidgetKind::Int | WidgetKind::Float | WidgetKind::SliderFloat => {
                validate_number(spec, value, &mut report);
            }
            WidgetKind::Json => {
                validate_json(spec, value, &mut report);
            }
            WidgetKind::TwoValues => {
                validate_two_values(spec, value, &mut report);
            }
            WidgetKind::File | WidgetKind::Directory if opts.check_paths => {
                validate_path(spec, value, &workdir, &mut report);
            }
            _ => {}
        }

        if spec.number_list {
            validate_number_list(spec, value, &mut report);
        }
    }

    // Port availability & security checks (accounting for overrides in extra_args)
    let port_str = get_str("--port");
    let host_str = get_str("--host");
    let host_str = if host_str.is_empty() {
        "127.0.0.1".to_string()
    } else {
        host_str
    };
    let reuse_port = get_bool("--reuse-port");
    if (catalog.contains_flag("--port") || overrides.contains("--port"))
        && !matches!(port_str.parse::<u16>(), Ok(1..))
    {
        report.add_error(
            t!("validation.port_range").into_owned(),
            Some("--port".into()),
        );
    }
    if opts.check_port
        && !reuse_port
        && let Ok(port) = port_str.parse::<u16>()
        && port > 0
        && !check_port_available(&host_str, port)
    {
        report.add_error(
            t!("validation.port_in_use", host = &host_str, port = port).into_owned(),
            Some("--port".into()),
        );
    }

    // Security warnings
    let public = host_str.split(',').map(str::trim).any(|h| {
        !h.eq_ignore_ascii_case("localhost")
            && !h.ends_with(".sock")
            && !h
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    });
    if public && get_str("--api-key").is_empty() && get_str("--api-key-file").is_empty() {
        report.add_warning(
            t!("validation.insecure_public_bind", host = &host_str).into_owned(),
            Some("--api-key".into()),
        );
    }

    let dangerous_active = catalog.params.iter().any(|spec| {
        spec.dangerous
            && values.get(&spec.canonical_flag).is_some_and(|v| match v {
                ParamValue::Bool(b) => *b,
                ParamValue::List(l) => !l.is_empty(),
                ParamValue::Text(s) => !s.trim().is_empty(),
            })
    });
    if dangerous_active
        || [
            "--agent",
            "--tools",
            "--ui-mcp-proxy",
            "--mcp-servers-config",
            "--mcp-servers-json",
            "--connect-code",
            "--connect",
        ]
        .iter()
        .any(|&flag| {
            overrides.contains(flag)
                && values
                    .get(flag)
                    .is_some_and(|v| !v.is_empty() && v.as_bool() != Some(false))
        })
    {
        report.add_warning(t!("validation.dangerous_features").into_owned(), None);
    }

    // Extra arguments syntax & duplicate check
    if !extra_args.trim().is_empty() {
        match split_extra_args(extra_args) {
            Err(err) => {
                report.add_error(
                    t!("validation.extra_args_parse", error = err.message).into_owned(),
                    Some("launcher.extra_args".into()),
                );
            }
            Ok(tokens) => {
                let mut duplicates = HashSet::new();
                for token in tokens {
                    let token = token.split('=').next().unwrap_or_default().to_string();
                    if token.starts_with('-')
                        && token[1..].parse::<f64>().is_err()
                        && let Some(spec) = catalog.get(&token)
                        && (spec.initial.is_some()
                            || structured
                                .get(&spec.canonical_flag)
                                .is_some_and(|v| !v.is_empty()))
                    {
                        duplicates.insert(token);
                    }
                }
                if !duplicates.is_empty() {
                    let mut list: Vec<String> = duplicates.into_iter().collect();
                    list.sort();
                    report.add_warning(
                        t!("validation.extra_args_duplicate", flags = list.join(", ")).into_owned(),
                        Some("launcher.extra_args".into()),
                    );
                }
            }
        }
    }

    for issue in report.errors.iter_mut().chain(&mut report.warnings) {
        if issue
            .focus_key
            .as_ref()
            .is_some_and(|key| overrides.contains(key))
        {
            issue.focus_key = Some("launcher.extra_args".into());
        }
    }
    report
}

fn validate_number(spec: &ParamSpec, value: &ParamValue, report: &mut ValidationReport) {
    let Some(text) = value.as_str() else {
        return;
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }

    let parsed: Option<f64> = if spec.widget == WidgetKind::Int {
        trimmed.parse::<i64>().ok().map(|v| v as f64)
    } else {
        trimmed.parse::<f64>().ok()
    };

    let title = spec.title();
    let Some(num) = parsed else {
        report.add_error(
            t!("validation.invalid_number", title = title).into_owned(),
            Some(spec.canonical_flag.clone()),
        );
        return;
    };

    if !num.is_finite() {
        report.add_error(
            t!("validation.non_finite_number", title = title).into_owned(),
            Some(spec.canonical_flag.clone()),
        );
        return;
    }

    if let Some(min) = spec.min
        && num < min
    {
        report.add_error(
            t!("validation.number_below_min", title = title, min = min).into_owned(),
            Some(spec.canonical_flag.clone()),
        );
    }
    if let Some(max) = spec.max
        && num > max
    {
        report.add_error(
            t!("validation.number_above_max", title = title, max = max).into_owned(),
            Some(spec.canonical_flag.clone()),
        );
    }
}

fn validate_json(spec: &ParamSpec, value: &ParamValue, report: &mut ValidationReport) {
    let Some(text) = value.as_str() else {
        return;
    };
    if text.trim().is_empty() {
        return;
    }
    if let Err(err) = serde_json::from_str::<serde_json::Value>(text) {
        report.add_error(
            t!(
                "validation.invalid_json",
                title = spec.title(),
                error = err.to_string()
            )
            .into_owned(),
            Some(spec.canonical_flag.clone()),
        );
    }
}

fn validate_number_list(spec: &ParamSpec, value: &ParamValue, report: &mut ValidationReport) {
    let Some(text) = value.as_str() else {
        return;
    };
    let parts: Vec<&str> = text
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return;
    }
    for p in parts {
        if p.parse::<f64>().is_err() {
            report.add_error(
                t!("validation.invalid_number_list", title = spec.title()).into_owned(),
                Some(spec.canonical_flag.clone()),
            );
            return;
        }
    }
}

fn validate_two_values(spec: &ParamSpec, value: &ParamValue, report: &mut ValidationReport) {
    let Some(text) = value.as_str() else {
        return;
    };
    let parts: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() != 2 || parts.iter().any(|p| p.parse::<i64>().is_err()) {
        report.add_error(
            t!("validation.invalid_two_values", title = spec.title()).into_owned(),
            Some(spec.canonical_flag.clone()),
        );
    }
}

fn validate_path(
    spec: &ParamSpec,
    value: &ParamValue,
    workdir: &Path,
    report: &mut ValidationReport,
) {
    let Some(text) = value.as_str() else {
        return;
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let resolved = resolve_relative(trimmed, workdir);
    let title = spec.title();

    if spec.widget == WidgetKind::Directory {
        if !resolved.is_dir() {
            let msg = t!(
                "validation.dir_not_found",
                title = title,
                path = resolved.display().to_string()
            )
            .into_owned();
            if spec.canonical_flag == "--models-dir" {
                report.add_error(msg, Some(spec.canonical_flag.clone()));
            } else {
                report.add_warning(msg, Some(spec.canonical_flag.clone()));
            }
        }
        return;
    }

    // Output files like `--log-file` do not need to exist yet; only warn if parent dir is missing.
    if spec.canonical_flag == "--log-file" || spec.canonical_flag == "--slot-save-path" {
        if let Some(parent) = resolved.parent()
            && !parent.as_os_str().is_empty()
            && !parent.is_dir()
        {
            report.add_warning(
                t!(
                    "validation.log_parent_missing",
                    title = title,
                    path = parent.display().to_string()
                )
                .into_owned(),
                Some(spec.canonical_flag.clone()),
            );
        }
        return;
    }

    let is_multi_file = matches!(spec.canonical_flag.as_str(), "--lora" | "--control-vector")
        || spec.help.to_ascii_lowercase().contains("comma-separated");
    if is_multi_file {
        for part in trimmed.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let resolved_part = resolve_relative(part, workdir);
            if !resolved_part.is_file() {
                report.add_error(
                    t!(
                        "validation.file_not_found",
                        title = title,
                        path = resolved_part.display().to_string()
                    )
                    .into_owned(),
                    Some(spec.canonical_flag.clone()),
                );
            }
        }
        return;
    }

    if spec.canonical_flag == "--model" && resolved.is_file() {
        if let Err(err) = crate::gguf::read_gguf_summary(&resolved) {
            if err.kind() == std::io::ErrorKind::InvalidInput {
                report.add_error(
                    t!("validation.bad_model").into_owned(),
                    Some("--model".into()),
                );
            } else {
                report.add_warning(
                    t!("validation.gguf_warning", error = err.to_string()).into_owned(),
                    Some("--model".into()),
                );
            }
        }
    } else if !resolved.is_file() {
        report.add_error(
            t!(
                "validation.file_not_found",
                title = title,
                path = resolved.display().to_string()
            )
            .into_owned(),
            Some(spec.canonical_flag.clone()),
        );
    }
}

pub fn resolve_relative(raw: &str, workdir: &Path) -> PathBuf {
    let p = expand_tilde(raw);
    if p.is_absolute() { p } else { workdir.join(p) }
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

fn check_port_available(host: &str, port: u16) -> bool {
    let first = host.split(',').next().unwrap_or("127.0.0.1").trim();
    if first.is_empty() || first.ends_with(".sock") {
        return true;
    }
    let bind_host = if first.eq_ignore_ascii_case("localhost") {
        "127.0.0.1"
    } else {
        first
    };
    let addr = if bind_host.contains(':') && !bind_host.starts_with('[') {
        format!("[{bind_host}]:{port}")
    } else {
        format!("{bind_host}:{port}")
    };
    match TcpListener::bind(&addr) {
        Ok(_) => true,
        // Older llama.cpp builds use SO_REUSEPORT on Linux. They can restart
        // while a normal bind still fails on their closed HTTP connections.
        #[cfg(target_os = "linux")]
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && bind_host == "127.0.0.1" => {
            let Ok(tcp) = std::fs::read_to_string("/proc/net/tcp") else {
                return false;
            };
            let tcp6 = match std::fs::read_to_string("/proc/net/tcp6") {
                Ok(table) => table,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(_) => return false,
            };
            only_closed_loopback_connections(&tcp, &tcp6, port)
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "linux")]
fn only_closed_loopback_connections(tcp: &str, tcp6: &str, port: u16) -> bool {
    let suffix = format!(":{port:04X}");
    let loopback = format!("{:08X}{suffix}", u32::from_ne_bytes([127, 0, 0, 1]));
    let mut closed = false;
    for line in tcp.lines().chain(tcp6.lines()) {
        let mut fields = line.split_whitespace();
        let Some(local) = fields.nth(1) else { continue };
        if local.ends_with(&suffix) {
            // Fail closed for any other state or potential wildcard listener.
            if local != loopback || fields.nth(1) != Some("06") {
                return false;
            }
            closed = true;
        }
    }
    closed
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn restart_only_ignores_loopback_time_wait() {
    let closed = "0: 0100007F:1234 0100007F:ABCD 06";
    let listener = "1: 00000000:1234 00000000:0000 0A";
    let v6 = "2: 00000000000000000000000000000000:1234 remote 0A";
    assert!(only_closed_loopback_connections(closed, "", 0x1234));
    assert!(!only_closed_loopback_connections(closed, v6, 0x1234));
    assert!(!only_closed_loopback_connections(
        &format!("{closed}\n{listener}"),
        "",
        0x1234
    ));
    assert!(!only_closed_loopback_connections(closed, "", 0x1235));
}
