//! Runtime `--help` parser for `llama.cpp` server binaries (`common_arg::to_string()`).

use serde::{Deserialize, Serialize};

/// Upstream section reported in `----- <name> -----`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpstreamSection {
    Common,
    Sampling,
    Speculative,
    ExampleSpecific,
    Custom(String),
}

impl UpstreamSection {
    fn from_header(header: &str) -> Self {
        let lower = header.trim().to_ascii_lowercase();
        match lower.as_str() {
            "common params" => Self::Common,
            "sampling params" => Self::Sampling,
            "speculative params" => Self::Speculative,
            "example-specific params" => Self::ExampleSpecific,
            _ => Self::Custom(header.trim().to_string()),
        }
    }
}

/// Inferred parameter value/widget kind directly from `--help`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "choices", rename_all = "snake_case")]
pub enum InferredKind {
    Switch,
    Tristate,
    Enum(Vec<String>),
    Int,
    Float,
    File,
    Directory,
    TwoValues,
    Text,
}

/// Raw parameter entry discovered from `--help`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntrospectedParam {
    pub section: UpstreamSection,
    pub canonical_flag: String,
    pub flags: Vec<String>,
    pub negative_flag: Option<String>,
    pub value_hints: Vec<String>,
    pub kind: InferredKind,
    pub default_value: Option<String>,
    pub env_var: Option<String>,
    pub help: String,
    pub deprecated_or_removed: bool,
}

/// Parse the complete text output of `llama-server --help` or `llama serve --help`.
pub fn parse_help(text: &str) -> Vec<IntrospectedParam> {
    let mut section = UpstreamSection::Common;
    let mut results = Vec::new();
    let mut current_header: Option<String> = None;
    let mut current_desc_lines: Vec<String> = Vec::new();

    let flush = |section: &UpstreamSection,
                 header_opt: &mut Option<String>,
                 desc_lines: &mut Vec<String>,
                 out: &mut Vec<IntrospectedParam>| {
        if let Some(header) = header_opt.take()
            && let Some(param) = parse_entry(section, &header, desc_lines)
        {
            out.push(param);
        }
        desc_lines.clear();
    };

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();

        if trimmed.starts_with("----- ") && trimmed.ends_with(" -----") {
            flush(
                &section,
                &mut current_header,
                &mut current_desc_lines,
                &mut results,
            );
            let title = trimmed
                .trim_start_matches("----- ")
                .trim_end_matches(" -----");
            section = UpstreamSection::from_header(title);
            continue;
        }

        if trimmed.is_empty() {
            if current_header.is_some() {
                current_desc_lines.push(String::new());
            }
            continue;
        }

        // Option definitions start with '-' at column 0..=2 (compatible with standard llama.cpp and indented forks).
        if looks_like_option_line(line) {
            flush(
                &section,
                &mut current_header,
                &mut current_desc_lines,
                &mut results,
            );
            let (spec_part, inline_desc) = split_spec_and_inline_desc(line.trim_start());
            current_header = Some(spec_part.to_string());
            if let Some(desc) = inline_desc
                && !desc.is_empty()
            {
                current_desc_lines.push(desc.to_string());
            }
        } else if line.starts_with(' ') || line.starts_with('\t') {
            if current_header.is_some() {
                current_desc_lines.push(trimmed.to_string());
            }
        } else {
            // Non-indented prose outside an option (e.g. version banner / Usage line).
            flush(
                &section,
                &mut current_header,
                &mut current_desc_lines,
                &mut results,
            );
        }
    }

    flush(
        &section,
        &mut current_header,
        &mut current_desc_lines,
        &mut results,
    );

    results
}

fn looks_like_option_line(line: &str) -> bool {
    let leading_spaces = line.bytes().take_while(|&b| b == b' ').count();
    if leading_spaces > 2 {
        return false;
    }
    let rem = &line.as_bytes()[leading_spaces..];
    if rem.starts_with(b"--") {
        rem.get(2).is_some_and(u8::is_ascii_alphanumeric)
    } else if rem.starts_with(b"-") {
        rem.get(1).is_some_and(u8::is_ascii_alphanumeric)
    } else {
        false
    }
}

/// Split an option header line into `(flag_and_hints, optional_inline_description)`.
///
/// In `llama.cpp/common/arg.cpp`, short aliases have padding like `-c,    --ctx-size N`,
/// followed by padding to column 40 before the description.
fn split_spec_and_inline_desc(line: &str) -> (&str, Option<&str>) {
    let bytes = line.as_bytes();
    let mut i = 0;

    // Scan tokens that belong to flags + value hints.
    // A run of >=2 spaces AFTER we are no longer immediately following a comma indicates the description column.
    let mut after_comma = false;
    while i < bytes.len() {
        if bytes[i] == b',' {
            after_comma = true;
            i += 1;
            continue;
        }
        if bytes[i] == b' ' {
            let start = i;
            while i < bytes.len() && bytes[i] == b' ' {
                i += 1;
            }
            let space_len = i - start;
            if after_comma {
                after_comma = false;
                continue;
            }
            if space_len >= 2 && i < bytes.len() {
                let left = line[..start].trim_end();
                let right = line[i..].trim();
                return (left, Some(right));
            }
        } else {
            after_comma = false;
            i += 1;
        }
    }

    (line.trim_end(), None)
}

fn parse_entry(
    section: &UpstreamSection,
    spec_line: &str,
    desc_lines: &[String],
) -> Option<IntrospectedParam> {
    let (flags, value_hints) = parse_flags_and_hints(spec_line);
    if flags.is_empty() {
        return None;
    }

    let (positive_flags, negative_flags) = partition_positive_negative(&flags);
    let canonical_flag = pick_canonical_flag(if positive_flags.is_empty() {
        &flags
    } else {
        &positive_flags
    });
    let negative_flag = if !positive_flags.is_empty() && !negative_flags.is_empty() {
        Some(pick_canonical_flag(&negative_flags))
    } else {
        None
    };

    // Trim trailing empty lines from description
    let mut cleaned_lines: Vec<&str> = desc_lines.iter().map(|s| s.as_str()).collect();
    while cleaned_lines.last().is_some_and(|l| l.is_empty()) {
        cleaned_lines.pop();
    }

    let help = cleaned_lines.join("\n");
    let help_lower = help.to_ascii_lowercase();
    let deprecated_or_removed = help_lower.contains("argument has been removed")
        || help_lower.contains("deprecated")
        || help_lower.contains("obsolete");

    let env_var = extract_env_var(&cleaned_lines);
    let default_value = extract_default_value(&cleaned_lines);
    let allowed_values = extract_allowed_values(&cleaned_lines, &value_hints);
    // FILE here is a repository-relative name, never a local path.
    let kind = if flags.iter().any(|f| f == "--hf-file" || f == "-hff") {
        InferredKind::Text
    } else {
        infer_kind(
            &value_hints,
            negative_flag.is_some(),
            allowed_values,
            default_value.as_deref(),
            &help_lower,
        )
    };

    Some(IntrospectedParam {
        section: section.clone(),
        canonical_flag,
        flags,
        negative_flag,
        value_hints,
        kind,
        default_value,
        env_var,
        help,
        deprecated_or_removed,
    })
}

fn parse_flags_and_hints(spec: &str) -> (Vec<String>, Vec<String>) {
    let mut flags = Vec::new();
    let mut hints = Vec::new();
    let mut parsing_flags = true;

    let mut chars = spec.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        // Keep bracketed expressions like `<tensor name pattern>=<buffer type>,...` together.
        let mut token = String::new();
        let mut angle_depth = 0usize;
        let mut brace_depth = 0usize;
        let mut bracket_depth = 0usize;
        while let Some(&ch) = chars.peek() {
            if ch.is_whitespace() && angle_depth == 0 && brace_depth == 0 && bracket_depth == 0 {
                break;
            }
            match ch {
                '<' => angle_depth += 1,
                '>' => angle_depth = angle_depth.saturating_sub(1),
                '{' => brace_depth += 1,
                '}' => brace_depth = brace_depth.saturating_sub(1),
                '[' => bracket_depth += 1,
                ']' => bracket_depth = bracket_depth.saturating_sub(1),
                _ => {}
            }
            token.push(ch);
            chars.next();
        }

        if token.is_empty() {
            continue;
        }

        if parsing_flags {
            let has_trailing_comma = token.ends_with(',');
            let stripped = token.trim_end_matches(',');
            if stripped.starts_with('-') {
                flags.push(stripped.to_string());
                if !has_trailing_comma {
                    parsing_flags = false;
                }
            } else {
                parsing_flags = false;
                hints.push(token);
            }
        } else {
            hints.push(token);
        }
    }

    (flags, hints)
}

fn partition_positive_negative(flags: &[String]) -> (Vec<String>, Vec<String>) {
    let mut pos = Vec::new();
    let mut neg = Vec::new();

    for f in flags {
        if is_negative_flag(f) {
            neg.push(f.clone());
        } else {
            pos.push(f.clone());
        }
    }
    (pos, neg)
}

fn is_negative_flag(flag: &str) -> bool {
    if flag.starts_with("--no-") || flag.starts_with("-no-") {
        return true;
    }
    // Short negative flags used in llama.cpp like -nkvo, -nr, -nocb
    matches!(flag, "-nkvo" | "-nr" | "-nocb")
}

fn pick_canonical_flag(flags: &[String]) -> String {
    // Prefer the first long `--` flag; if multiple `--` flags exist, prefer the longest descriptive one,
    // except when the first `--` flag is the modern canonical name in llama.cpp (e.g. `--spec-draft-model` before `--model-draft`).
    let long_flags: Vec<&String> = flags.iter().filter(|f| f.starts_with("--")).collect();
    if let Some(first_long) = long_flags.first() {
        // Handle `--gpu-layers, --n-gpu-layers` / `--predict, --n-predict` / `--temp, --temperature`:
        // Prefer `--n-gpu-layers` over `--gpu-layers`? Keep consistent with llama.cpp:
        // If there is a `--n-*` paired with `--*`, or longest when first is a short alias like `--temp`:
        if long_flags.len() == 2 && long_flags[1].ends_with(long_flags[0].trim_start_matches("--"))
        {
            return long_flags[1].clone();
        }
        return (*first_long).clone();
    }
    flags.first().cloned().unwrap_or_default()
}

fn extract_env_var(lines: &[&str]) -> Option<String> {
    for line in lines.iter().rev() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("(env:")
            && let Some(env) = rest.strip_suffix(')')
        {
            return Some(env.trim().to_string());
        }
    }
    None
}

fn extract_default_value(lines: &[&str]) -> Option<String> {
    let joined = lines.join(" ");
    let marker = "(default:";
    if let Some(idx) = joined.rfind(marker) {
        let after = &joined[idx + marker.len()..];
        if let Some(end) = after.find(')') {
            let val = after[..end].trim();
            // Strip explanatory suffix after comma if present, e.g. `0, 0 = loaded from model` -> `0`
            let concise = val.split(',').next().unwrap_or(val).trim();
            let concise = concise.split(';').next().unwrap_or(concise).trim();
            let concise = concise.trim_matches('\'').trim_matches('"');
            if !concise.is_empty() {
                return Some(concise.to_string());
            }
        }
    }
    // Also support `, default: 4096)` pattern (e.g., `--fit-ctx`)
    let alt_marker = "default:";
    if let Some(idx) = joined.rfind(alt_marker) {
        let after = &joined[idx + alt_marker.len()..];
        let val = after
            .split([')', ',', ';'])
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('\'')
            .trim_matches('"');
        if !val.is_empty() && val.len() <= 64 {
            return Some(val.to_string());
        }
    }
    None
}

fn extract_allowed_values(lines: &[&str], value_hints: &[String]) -> Option<Vec<String>> {
    // 1. Check explicit `allowed values: ...` or `available tools: ...` block (which may wrap onto following lines).
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        let (matched_prefix, is_available_tools) =
            if let Some(rest) = lower.strip_prefix("allowed values:") {
                (Some(&trimmed[trimmed.len() - rest.len()..]), false)
            } else if let Some(rest) = lower.strip_prefix("available tools:") {
                (Some(&trimmed[trimmed.len() - rest.len()..]), true)
            } else {
                (None, false)
            };

        if let Some(rest) = matched_prefix {
            let mut buf = rest.trim().to_string();
            for next_line in &lines[idx + 1..] {
                let nt = next_line.trim();
                if nt.is_empty()
                    || nt.starts_with('(')
                    || nt.starts_with('[')
                    || nt.contains(':')
                    || nt.starts_with('-')
                {
                    break;
                }
                // Continuation of comma-separated values
                if buf.ends_with(',') || nt.contains(',') || !nt.contains(' ') {
                    buf.push(' ');
                    buf.push_str(nt);
                } else {
                    break;
                }
            }
            let mut items: Vec<String> = buf
                .split(',')
                .map(|s| s.trim().trim_matches('\'').trim_matches('"').to_string())
                .filter(|s| !s.is_empty() && !s.contains(' '))
                .collect();
            if is_available_tools
                && !items.is_empty()
                && !items.iter().any(|it| it == "all")
                && lines
                    .iter()
                    .any(|l| l.to_ascii_lowercase().contains("specify \"all\""))
            {
                items.insert(0, "all".to_string());
            }
            if !items.is_empty() {
                return Some(items);
            }
        }
    }

    // 2. Check inline value hint syntax: `{a,b,c}`, `[a|b|c]`, `<0|1>`, or literal `a,b,c,d` (e.g. `--spec-type`).
    if let Some(hint) = value_hints.first() {
        if hint.starts_with('{') && hint.ends_with('}') {
            let inner = &hint[1..hint.len() - 1];
            let items: Vec<String> = inner
                .split([',', '|'])
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if items.len() >= 2 {
                return Some(items);
            }
        }
        if hint.starts_with('[') && hint.ends_with(']') && hint.contains('|') {
            let inner = &hint[1..hint.len() - 1];
            let items: Vec<String> = inner
                .split('|')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if items.len() >= 2 {
                return Some(items);
            }
        }
        if hint.starts_with('<') && hint.ends_with('>') && hint.contains('|') {
            let inner = &hint[1..hint.len() - 1];
            let items: Vec<String> = inner
                .split('|')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if items.len() >= 2 {
                return Some(items);
            }
        }
        // Literal comma-separated enum list in value hint, e.g. `--spec-type none,draft-simple,...`
        if !hint.contains('<')
            && !hint.contains('>')
            && !hint.contains('[')
            && !hint.contains("...")
            && !hint.contains("..")
            && hint.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ',' | '-' | '_')
            })
        {
            let items: Vec<String> = hint
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if items.len() >= 3 {
                return Some(items);
            }
        }
    }

    None
}

fn infer_kind(
    value_hints: &[String],
    has_negative: bool,
    allowed_values: Option<Vec<String>>,
    default_value: Option<&str>,
    help_lower: &str,
) -> InferredKind {
    if value_hints.is_empty() {
        return if has_negative {
            InferredKind::Tristate
        } else {
            InferredKind::Switch
        };
    }

    if let Some(choices) = allowed_values {
        return InferredKind::Enum(choices);
    }

    if value_hints.len() >= 2 {
        return InferredKind::TwoValues;
    }

    let hint = value_hints[0].as_str();
    let hint_upper = hint.to_ascii_uppercase();

    if matches!(
        hint_upper.as_str(),
        "FNAME" | "FILE" | "JINJA_TEMPLATE_FILE"
    ) {
        return InferredKind::File;
    }

    if hint_upper == "DIR" || (hint_upper == "PATH" && help_lower.contains("directory")) {
        return InferredKind::Directory;
    }

    if hint_upper == "PATH" {
        return InferredKind::File;
    }

    if matches!(hint_upper.as_str(), "F" | "P" | "SIMILARITY") {
        return InferredKind::Float;
    }

    if matches!(
        hint_upper.as_str(),
        "N" | "L" | "PORT" | "INDEX" | "SECONDS" | "TOKENS" | "SEED"
    ) || hint.starts_with("<0...")
    {
        if let Some(def) = default_value
            && is_decimal_float(def)
        {
            return InferredKind::Float;
        }
        return InferredKind::Int;
    }

    InferredKind::Text
}

fn is_decimal_float(s: &str) -> bool {
    s.contains('.') && s.parse::<f64>().is_ok()
}
