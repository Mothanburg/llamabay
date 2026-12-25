//! Command-line `argv` builder, cross-platform extra-args tokenizer, shell preview formatters,
//! and local API endpoint derivation.

use crate::binary::BinaryInfo;
use crate::catalog::{Catalog, ParamSpec, ParamValue, ParamValues};
use crate::overlay::{EmitPolicy, WidgetKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandBuildError {
    pub message: String,
}

impl std::fmt::Display for CommandBuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for CommandBuildError {}

impl CommandBuildError {
    fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
        }
    }
}

/// Derived local HTTP endpoints for a configured server instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointInfo {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub web_url: String,
    pub health_url: String,
    pub openai_base_url: String,
    pub anthropic_base_url: String,
}

impl EndpointInfo {
    /// Generate a ready-to-run `curl` test command targeting `/v1/chat/completions`.
    pub fn curl_snippet(&self, model_alias: Option<&str>) -> String {
        let model = model_alias.unwrap_or("local-model");
        format!(
            "curl {}/chat/completions \\\n  -H \"Content-Type: application/json\" \\\n  -d '{{\"model\":\"{}\",\"messages\":[{{\"role\":\"user\",\"content\":\"Hello!\"}}]}}'",
            self.openai_base_url, model
        )
    }
}

/// Build the full `argv` (`[executable, optional subcommand, ...flags]`) ready for direct execution.
pub fn build_argv(
    binary: &BinaryInfo,
    catalog: &Catalog,
    values: &ParamValues,
    extra_args: &str,
) -> Result<Vec<String>, CommandBuildError> {
    let exe = binary.executable.to_string_lossy().trim().to_string();
    if exe.is_empty() {
        return Err(CommandBuildError::new("executable path is empty"));
    }

    let mut argv = vec![exe];
    if let Some(sub) = binary.mode.subcommand() {
        let sub_trimmed = sub.trim();
        if !sub_trimmed.is_empty() {
            argv.push(sub_trimmed.to_string());
        }
    }

    for spec in &catalog.params {
        if !spec.is_applicable(values, catalog) {
            continue;
        }
        let val = values.get(&spec.canonical_flag).or_else(|| {
            if spec.emit == EmitPolicy::Always {
                spec.initial.as_ref()
            } else {
                None
            }
        });

        if let Some(v) = val {
            append_param(&mut argv, spec, v)?;
        }
    }

    if !extra_args.trim().is_empty() {
        let tokens = split_extra_args(extra_args)?;
        argv.extend(tokens);
    }

    Ok(argv)
}

fn append_param(
    argv: &mut Vec<String>,
    spec: &ParamSpec,
    value: &ParamValue,
) -> Result<(), CommandBuildError> {
    match spec.widget {
        WidgetKind::Switch => {
            if value.as_bool() == Some(true) {
                argv.push(spec.canonical_flag.clone());
            }
            Ok(())
        }
        WidgetKind::Tristate => {
            match value.as_bool() {
                Some(true) => argv.push(spec.canonical_flag.clone()),
                Some(false) => {
                    if let Some(neg) = &spec.negative_flag {
                        argv.push(neg.clone());
                    }
                }
                None => {}
            }
            Ok(())
        }
        WidgetKind::MultiSelect => {
            let items = value.as_list();
            if !items.is_empty() {
                argv.push(spec.canonical_flag.clone());
                argv.push(items.join(","));
            }
            Ok(())
        }
        WidgetKind::TwoValues => {
            let Some(text) = value.as_str() else {
                return Ok(());
            };
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Ok(());
            }
            let parts: Vec<&str> = trimmed
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|s| !s.is_empty())
                .collect();
            if parts.len() != 2 {
                return Err(CommandBuildError::new(format!(
                    "{} requires exactly two values",
                    spec.canonical_flag
                )));
            }
            argv.push(spec.canonical_flag.clone());
            argv.push(parts[0].to_string());
            argv.push(parts[1].to_string());
            Ok(())
        }
        _ => {
            if value.is_empty() {
                return Ok(());
            }
            let rendered = match value {
                ParamValue::Text(s) => {
                    let trimmed = s.trim();
                    if matches!(spec.widget, WidgetKind::File | WidgetKind::Directory) {
                        expand_param_path_value(spec, trimmed)
                    } else {
                        trimmed.to_string()
                    }
                }
                ParamValue::Bool(b) => b.to_string(),
                ParamValue::List(v) => v.join(","),
            };
            if !rendered.is_empty() {
                argv.push(spec.canonical_flag.clone());
                argv.push(rendered);
            }
            Ok(())
        }
    }
}

fn expand_param_path_value(spec: &ParamSpec, trimmed: &str) -> String {
    let is_multi_file = matches!(spec.canonical_flag.as_str(), "--lora" | "--control-vector")
        || spec.help.to_ascii_lowercase().contains("comma-separated");
    if is_multi_file && trimmed.contains(',') {
        trimmed
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|p| crate::validator::expand_tilde(p).display().to_string())
            .collect::<Vec<_>>()
            .join(",")
    } else {
        crate::validator::expand_tilde(trimmed)
            .display()
            .to_string()
    }
}

/// Tokenize user-provided extra CLI arguments without destroying Windows backslashes (`C:\models\a.gguf`).
///
/// Rules:
/// - Supports double-quoted `"..."` strings (where `\"` escapes a literal quote; other `\` stay literal).
/// - Supports single-quoted `'...'` strings (verbatim content).
/// - Outside quotes, splits on ASCII whitespace while keeping literal backslashes intact.
pub fn split_extra_args(input: &str) -> Result<Vec<String>, CommandBuildError> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;

    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match quote {
            Some('"') => {
                if ch == '\\' {
                    if let Some(&next) = chars.peek()
                        && next == '"'
                    {
                        chars.next();
                        current.push('"');
                    } else {
                        current.push('\\');
                    }
                } else if ch == '"' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some(_) => unreachable!(),
            None => {
                if ch.is_whitespace() {
                    if in_token {
                        tokens.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                } else if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                    in_token = true;
                } else {
                    current.push(ch);
                    in_token = true;
                }
            }
        }
    }

    if let Some(q) = quote {
        return Err(CommandBuildError::new(format!(
            "unclosed quote ({q}) in extra arguments"
        )));
    }

    if in_token {
        tokens.push(current);
    }

    Ok(tokens)
}

/// Format an `argv` slice as a copy-pasteable Bash / POSIX shell command.
pub fn format_command_bash(argv: &[String]) -> String {
    argv.iter()
        .map(|arg| {
            shlex::try_quote(arg)
                .map(|cow| cow.into_owned())
                .unwrap_or_else(|_| format!("'{}'", arg.replace('\'', "'\\''")))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Format an `argv` slice as a copy-pasteable PowerShell command.
pub fn format_command_powershell(argv: &[String]) -> String {
    if argv.is_empty() {
        return String::new();
    }
    let mut parts = Vec::with_capacity(argv.len());
    for (idx, arg) in argv.iter().enumerate() {
        let needs_quote = arg.is_empty()
            || arg.chars().any(|c| {
                c.is_whitespace()
                    || matches!(
                        c,
                        '"' | '\'' | '$' | '`' | '&' | '|' | ';' | '(' | ')' | '{' | '}' | ','
                    )
            });
        let formatted = if needs_quote {
            format!("'{}'", arg.replace('\'', "''"))
        } else {
            arg.clone()
        };
        if idx == 0 && needs_quote {
            parts.push(format!("& {formatted}"));
        } else {
            parts.push(formatted);
        }
    }
    parts.join(" ")
}

/// Extract the last value assigned to any of `flag_names` in tokenized extra arguments
/// (supporting both `--flag value` and `--flag=value`).
pub fn extract_extra_flag_value(tokens: &[String], flag_names: &[&str]) -> Option<String> {
    let mut found = None;
    let mut i = 0;
    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.starts_with('-')
            && let Some((flag_part, val_part)) = tok.split_once('=')
            && flag_names.contains(&flag_part)
        {
            let trimmed = val_part.trim();
            if !trimmed.is_empty() {
                found = Some(trimmed.to_string());
            }
            i += 1;
            continue;
        }
        if flag_names.contains(&tok.as_str()) {
            if let Some(next) = tokens.get(i + 1) {
                let trimmed = next.trim();
                if !trimmed.is_empty() {
                    found = Some(trimmed.to_string());
                }
            }
            i = (i + 2).min(tokens.len());
            continue;
        }
        i += 1;
    }
    found
}

/// Returns `true` if any of `flag_names` appears as a standalone switch in `tokens`.
pub fn extra_has_flag(tokens: &[String], flag_names: &[&str]) -> bool {
    tokens.iter().any(|t| flag_names.contains(&t.as_str()))
}

/// Derive `web_url`, `health_url`, OpenAI `/v1`, and Anthropic base URLs from current parameters.
pub fn extract_endpoint_urls(values: &ParamValues, catalog: &Catalog) -> EndpointInfo {
    extract_endpoint_urls_with_extra(values, catalog, "")
}

/// Derive local HTTP endpoints considering both structured parameters and overrides in `extra_args`.
pub fn extract_endpoint_urls_with_extra(
    values: &ParamValues,
    catalog: &Catalog,
    extra_args: &str,
) -> EndpointInfo {
    let extra_tokens = split_extra_args(extra_args).unwrap_or_default();

    let get_str = |flag: &str, aliases: &[&str]| -> Option<String> {
        if let Some(overridden) = extract_extra_flag_value(&extra_tokens, aliases) {
            return Some(overridden);
        }
        let key = catalog.resolve_flag(flag).unwrap_or(flag);
        values
            .get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };

    let raw_host = get_str("--host", &["--host"]).unwrap_or_else(|| "127.0.0.1".to_string());
    let first_host = raw_host
        .split(',')
        .next()
        .unwrap_or("127.0.0.1")
        .trim()
        .to_string();

    let connect_host = match first_host.as_str() {
        "" | "0.0.0.0" => "127.0.0.1".to_string(),
        "::" => "[::1]".to_string(),
        h if h.contains(':') && !h.starts_with('[') => format!("[{h}]"),
        h => h.to_string(),
    };

    let port = get_str("--port", &["--port"])
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(9931);

    let has_ssl = get_str("--ssl-key-file", &["--ssl-key-file"]).is_some()
        && get_str("--ssl-cert-file", &["--ssl-cert-file"]).is_some();
    let scheme = if has_ssl { "https" } else { "http" }.to_string();

    let prefix = get_str("--api-prefix", &["--api-prefix"])
        .map(|p| {
            let trimmed = p.trim_end_matches('/');
            if trimmed.is_empty() {
                String::new()
            } else if trimmed.starts_with('/') {
                trimmed.to_string()
            } else {
                format!("/{trimmed}")
            }
        })
        .unwrap_or_default();

    let origin = format!("{scheme}://{connect_host}:{port}{prefix}");
    EndpointInfo {
        scheme,
        host: connect_host,
        port,
        web_url: origin.clone(),
        health_url: format!("{origin}/health"),
        openai_base_url: format!("{origin}/v1"),
        anthropic_base_url: origin,
    }
}
