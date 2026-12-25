//! Unified parameter catalog combining runtime `--help` introspection with the curated overlay.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::i18n;
use crate::introspect::{InferredKind, IntrospectedParam, parse_help};
use crate::overlay::{
    DependsOn, EmitPolicy, GroupId, WidgetKind, find_overlay, infer_group, is_excluded_flag,
};

/// Typed parameter value stored in app state and presets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Bool(bool),
    List(Vec<String>),
    Text(String),
}

impl ParamValue {
    pub fn is_empty(&self) -> bool {
        match self {
            ParamValue::Bool(_) => false,
            ParamValue::List(v) => v.is_empty(),
            ParamValue::Text(s) => s.trim().is_empty(),
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            ParamValue::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            ParamValue::Bool(b) => Some(*b),
            ParamValue::Text(s) => match s.trim().to_ascii_lowercase().as_str() {
                "true" | "1" | "on" => Some(true),
                "false" | "0" | "off" => Some(false),
                _ => None,
            },
            ParamValue::List(_) => None,
        }
    }

    pub fn as_list(&self) -> Vec<String> {
        match self {
            ParamValue::List(v) => v.clone(),
            ParamValue::Text(s) => s
                .split(',')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect(),
            ParamValue::Bool(b) => vec![b.to_string()],
        }
    }
}

/// Map from canonical flag (e.g. `"--ctx-size"`) to user value.
pub type ParamValues = BTreeMap<String, ParamValue>;

/// Resolved parameter specification rendered by the UI and consumed by command builder/validator.
#[derive(Debug, Clone)]
pub struct ParamSpec {
    pub canonical_flag: String,
    pub flags: Vec<String>,
    pub negative_flag: Option<String>,
    pub group: GroupId,
    pub order: u16,
    pub i18n_key: Option<&'static str>,
    pub widget: WidgetKind,
    pub choices: Vec<String>,
    pub default_display: Option<String>,
    pub initial: Option<ParamValue>,
    pub emit: EmitPolicy,
    pub env_var: Option<String>,
    pub help: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub decimals: u8,
    pub full_width: bool,
    pub secret: bool,
    pub dangerous: bool,
    pub number_list: bool,
    pub depends_on: &'static [DependsOn],
}

impl ParamSpec {
    /// Localized curated display title if an explicit overlay key or convention
    /// `param.<flag_snake>` translation exists in the active locale.
    pub fn curated_title(&self) -> Option<String> {
        if let Some(key) = self.i18n_key {
            let translated = i18n::tr(key);
            if translated != key && !translated.trim().is_empty() {
                return Some(translated);
            }
        }
        if let Some(translated) = lookup_flag_i18n(&self.canonical_flag) {
            return Some(translated);
        }
        for alias in &self.flags {
            if alias != &self.canonical_flag
                && alias.starts_with("--")
                && !alias.starts_with("--no-")
                && let Some(translated) = lookup_flag_i18n(alias)
            {
                return Some(translated);
            }
        }
        None
    }

    /// Best display title for logs, dialogs, and validation messages:
    /// prefers the curated localized title and falls back to the canonical flag itself.
    pub fn title(&self) -> String {
        self.curated_title()
            .unwrap_or_else(|| self.canonical_flag.clone())
    }

    /// Clean single-line summary extracted from upstream `--help` text for uncurated flags.
    pub fn short_help(&self) -> Option<String> {
        extract_short_help(&self.help)
    }

    pub fn display_flags(&self) -> String {
        self.flags.join(", ")
    }

    /// Check whether this parameter matches a user search query (case-insensitive).
    pub fn matches_query(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        self.canonical_flag
            .to_ascii_lowercase()
            .contains(query_lower)
            || self
                .flags
                .iter()
                .any(|f| f.to_ascii_lowercase().contains(query_lower))
            || self
                .curated_title()
                .is_some_and(|t| t.to_ascii_lowercase().contains(query_lower))
            || self.help.to_ascii_lowercase().contains(query_lower)
            || self
                .env_var
                .as_ref()
                .is_some_and(|e| e.to_ascii_lowercase().contains(query_lower))
            || i18n::tr(self.group.i18n_title_key())
                .to_ascii_lowercase()
                .contains(query_lower)
    }

    /// Check whether this parameter is currently applicable given `depends_on` rules.
    pub fn is_applicable(&self, values: &ParamValues, catalog: &Catalog) -> bool {
        for dep in self.depends_on {
            let Some(target_canonical) = catalog.resolve_flag(dep.flag) else {
                continue;
            };
            let Some(val) = values.get(target_canonical) else {
                return false;
            };
            let matched = match val {
                ParamValue::List(items) => items
                    .iter()
                    .any(|it| dep.any_of.iter().any(|allowed| allowed == it)),
                ParamValue::Text(s) => s
                    .split(',')
                    .map(|p| p.trim())
                    .any(|it| dep.any_of.iter().any(|allowed| allowed == &it)),
                ParamValue::Bool(b) => {
                    let bs = b.to_string();
                    dep.any_of.iter().any(|a| a.eq_ignore_ascii_case(&bs))
                }
            };
            if !matched {
                return false;
            }
        }
        true
    }
}

/// Resolved parameter catalog built from a probed binary's `--help` output.
#[derive(Debug, Clone)]
pub struct Catalog {
    pub params: Vec<ParamSpec>,
    flag_index: HashMap<String, usize>,
}

impl Catalog {
    /// Parse `--help` text and merge with the curated overlay.
    pub fn from_help(help_text: &str) -> Self {
        let introspected = parse_help(help_text);
        Self::from_introspected(introspected)
    }

    /// Build a catalog from already-parsed introspected parameters.
    pub fn from_introspected(items: Vec<IntrospectedParam>) -> Self {
        let mut params = Vec::new();
        let mut seen_canonical = std::collections::HashSet::new();

        for (raw_idx, item) in items.into_iter().enumerate() {
            if item.deprecated_or_removed || is_excluded_flag(&item.flags) {
                continue;
            }
            if !seen_canonical.insert(item.canonical_flag.clone()) {
                continue;
            }

            let overlay = find_overlay(&item.flags);
            let group = overlay
                .map(|o| o.group)
                .unwrap_or_else(|| infer_group(&item.canonical_flag, &item.section));
            let order = overlay
                .map(|o| o.order)
                .unwrap_or(1000u16.saturating_add(raw_idx as u16));

            let (default_widget, mut choices) = match &item.kind {
                InferredKind::Switch => (WidgetKind::Switch, Vec::new()),
                InferredKind::Tristate => (WidgetKind::Tristate, Vec::new()),
                InferredKind::Enum(c) => (WidgetKind::Enum, c.clone()),
                InferredKind::Int => (WidgetKind::Int, Vec::new()),
                InferredKind::Float => (WidgetKind::Float, Vec::new()),
                InferredKind::File => (WidgetKind::File, Vec::new()),
                InferredKind::Directory => (WidgetKind::Directory, Vec::new()),
                InferredKind::TwoValues => (WidgetKind::TwoValues, Vec::new()),
                InferredKind::Text => (WidgetKind::Text, Vec::new()),
            };

            let widget = overlay.and_then(|o| o.widget).unwrap_or(default_widget);

            if let Some(ov) = overlay {
                for extra in ov.extra_choices {
                    if !choices.iter().any(|c| c == extra) {
                        choices.push((*extra).to_string());
                    }
                }
            }

            let initial = overlay.and_then(|o| o.initial).map(|s| match widget {
                WidgetKind::Switch => ParamValue::Bool(s == "true" || s == "1"),
                _ => ParamValue::Text(s.to_string()),
            });

            let is_secret = overlay.is_some_and(|o| o.secret)
                || matches!(
                    item.canonical_flag.as_str(),
                    "--api-key" | "--hf-token" | "--connect-code"
                );

            params.push(ParamSpec {
                canonical_flag: item.canonical_flag,
                flags: item.flags,
                negative_flag: item.negative_flag,
                group,
                order,
                i18n_key: overlay.and_then(|o| o.i18n_key),
                widget,
                choices,
                default_display: item.default_value,
                initial,
                emit: overlay.map(|o| o.emit).unwrap_or(EmitPolicy::WhenSet),
                env_var: item.env_var,
                help: item.help,
                min: overlay.and_then(|o| o.min),
                max: overlay.and_then(|o| o.max),
                step: overlay.and_then(|o| o.step),
                decimals: overlay.map(|o| o.decimals).unwrap_or(2),
                full_width: overlay.is_some_and(|o| o.full_width)
                    || matches!(
                        widget,
                        WidgetKind::File
                            | WidgetKind::Directory
                            | WidgetKind::Multiline
                            | WidgetKind::Json
                    ),
                secret: is_secret,
                dangerous: overlay.is_some_and(|o| o.dangerous),
                number_list: overlay.is_some_and(|o| o.number_list),
                depends_on: overlay.map(|o| o.depends_on).unwrap_or(&[]),
            });
        }

        params.sort_by(|a, b| a.group.cmp(&b.group).then_with(|| a.order.cmp(&b.order)));

        let mut flag_index = HashMap::new();
        for (idx, spec) in params.iter().enumerate() {
            flag_index.insert(spec.canonical_flag.clone(), idx);
            for alias in &spec.flags {
                flag_index.entry(alias.clone()).or_insert(idx);
            }
        }

        Self { params, flag_index }
    }

    /// Empty catalog used only before any binary has been probed.
    pub fn empty() -> Self {
        Self {
            params: Vec::new(),
            flag_index: HashMap::new(),
        }
    }

    pub fn get(&self, flag: &str) -> Option<&ParamSpec> {
        self.flag_index.get(flag).map(|&idx| &self.params[idx])
    }

    /// Resolve any alias (e.g. `-c` or `--model-draft`) to the active binary's canonical flag.
    pub fn resolve_flag(&self, flag: &str) -> Option<&str> {
        self.get(flag).map(|spec| spec.canonical_flag.as_str())
    }

    pub fn contains_flag(&self, flag: &str) -> bool {
        self.flag_index.contains_key(flag)
    }

    /// All canonical flags known by this catalog.
    pub fn canonical_flags(&self) -> Vec<String> {
        self.params
            .iter()
            .map(|p| p.canonical_flag.clone())
            .collect()
    }

    /// Build initial parameter map with core `Always`-emitted defaults filled in.
    pub fn default_values(&self) -> ParamValues {
        let mut map = BTreeMap::new();
        for spec in &self.params {
            if let Some(init) = &spec.initial {
                map.insert(spec.canonical_flag.clone(), init.clone());
            }
        }
        map
    }

    /// Groups that currently contain at least one parameter, in display order.
    pub fn active_groups(&self) -> Vec<GroupId> {
        GroupId::ALL
            .iter()
            .copied()
            .filter(|g| self.params.iter().any(|p| p.group == *g))
            .collect()
    }

    /// Iterate parameters belonging to a given group.
    pub fn params_in_group(&self, group: GroupId) -> Vec<&ParamSpec> {
        self.params.iter().filter(|p| p.group == group).collect()
    }
}

fn lookup_flag_i18n(flag: &str) -> Option<String> {
    let trimmed = flag.trim_start_matches('-');
    if trimmed.is_empty() {
        return None;
    }
    let slug = trimmed.replace('-', "_");
    let key = format!("param.{slug}");
    let translated = i18n::tr(&key);
    if translated != key && !translated.trim().is_empty() {
        Some(translated)
    } else {
        None
    }
}

fn extract_short_help(help: &str) -> Option<String> {
    let mut kept = Vec::new();
    for line in help.lines() {
        let t = line.trim();
        if t.is_empty() {
            if !kept.is_empty() {
                break;
            }
            continue;
        }
        let lower = t.to_ascii_lowercase();
        if lower.starts_with("(env:")
            || lower.starts_with("allowed values:")
            || lower.starts_with("available tools:")
            || lower.starts_with("- ")
            || lower.starts_with("* ")
            || lower.starts_with("note:")
            || lower.starts_with("see ")
        {
            break;
        }
        kept.push(t);
    }

    if kept.is_empty() {
        return None;
    }

    let joined = kept.join(" ");
    let without_links = strip_markdown_links(&joined);
    let without_meta = strip_metadata_parens(&without_links);

    let mut collapsed = String::with_capacity(without_meta.len());
    let mut prev_ws = false;
    for ch in without_meta.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                collapsed.push(' ');
                prev_ws = true;
            }
        } else {
            collapsed.push(ch);
            prev_ws = false;
        }
    }

    let mut trimmed = collapsed
        .trim()
        .trim_end_matches(['.', ',', ':', ';', '-'])
        .trim();

    if let Some(before) = trimmed
        .strip_suffix(" Values")
        .or_else(|| trimmed.strip_suffix(" values"))
    {
        trimmed = before.trim_end_matches(['.', ',', ':', ';', '-']).trim();
    }

    if trimmed.is_empty() {
        return None;
    }

    let mut chars = trimmed.chars();
    let first = chars.next()?;
    let mut result = String::with_capacity(trimmed.len());
    if first.is_ascii_lowercase() {
        result.push(first.to_ascii_uppercase());
    } else {
        result.push(first);
    }
    result.push_str(chars.as_str());

    if result.chars().count() > 96 {
        let mut truncated: String = result.chars().take(95).collect();
        while truncated.ends_with(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':')) {
            truncated.pop();
        }
        truncated.push('…');
        Some(truncated)
    } else {
        Some(result)
    }
}

fn strip_markdown_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open_br) = rest.find('[') {
        out.push_str(&rest[..open_br]);
        let after_br = &rest[open_br + 1..];
        if let Some(close_br) = after_br.find("](") {
            let after_paren = &after_br[close_br + 2..];
            if let Some(close_paren) = after_paren.find(')') {
                rest = &after_paren[close_paren + 1..];
                continue;
            }
        }
        out.push('[');
        rest = after_br;
    }
    out.push_str(rest);
    out
}

fn strip_metadata_parens(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find('(') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find(')') {
            let inner = &after_open[..close];
            let lower = inner.trim().to_ascii_lowercase();
            if lower.starts_with("env:") || lower.contains("default:") {
                rest = &after_open[close + 1..];
                continue;
            }
            out.push('(');
            out.push_str(inner);
            out.push(')');
            rest = &after_open[close + 1..];
        } else {
            out.push('(');
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}
