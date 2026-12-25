//! Localization utilities powered by `rust-i18n` and `sys-locale`.

pub const SUPPORTED_LOCALES: &[(&str, &str)] = &[("en", "English"), ("zh-CN", "简体中文")];

/// Detect the preferred application locale from the host OS.
pub fn detect_system_locale() -> &'static str {
    if let Some(loc) = sys_locale::get_locale() {
        let lower = loc.to_ascii_lowercase();
        if lower.starts_with("zh") {
            return "zh-CN";
        }
    }
    "en"
}

/// Normalize an arbitrary locale string into one of [`SUPPORTED_LOCALES`].
pub fn normalize_locale(raw: &str) -> &'static str {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.starts_with("zh") {
        "zh-CN"
    } else {
        "en"
    }
}

/// Strictly parse a user-supplied CLI locale code, rejecting unknown values.
pub fn parse_strict_locale(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "en" | "en-us" | "en_us" | "en-gb" | "en_gb" => Some("en"),
        "zh" | "zh-cn" | "zh_cn" | "zh-hans" | "zh_hans" => Some("zh-CN"),
        _ => None,
    }
}

/// Set the active application locale.
pub fn set_locale(locale: &str) {
    rust_i18n::set_locale(normalize_locale(locale));
}

/// Get the currently active locale code.
pub fn current_locale() -> String {
    rust_i18n::locale().to_string()
}

/// Translate a key using the active locale.
pub fn tr(key: &str) -> String {
    rust_i18n::t!(key).into_owned()
}

/// Translate a key and substitute `%{placeholder}` variables.
pub fn tr_fmt(key: &str, vars: &[(&str, &str)]) -> String {
    let mut text = tr(key);
    for (name, val) in vars {
        text = text.replace(&format!("%{{{name}}}"), val);
    }
    text
}
