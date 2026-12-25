//! Theme mode helpers and semantic status badge styling built on `gpui-kit`.

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{App, Hsla, Window};
use llamabay_core::i18n;
use llamabay_core::runner::ServerState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl AppThemeMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::System => i18n::tr("header.theme_system"),
            Self::Light => i18n::tr("header.theme_light"),
            Self::Dark => i18n::tr("header.theme_dark"),
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Light => IconName::Sun,
            Self::Dark => IconName::Moon,
            Self::System => IconName::SlidersHorizontal,
        }
    }

    pub fn apply(self, window: &mut Window, cx: &mut App) {
        match self {
            Self::System => Theme::sync_system_appearance(Some(window), cx),
            Self::Light => Theme::change(ThemeMode::Light, Some(window), cx),
            Self::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
        }
    }
}

/// Build a colored status pill tag for the current `ServerState`.
pub fn status_tag(state: &ServerState) -> (Tag, String) {
    match state {
        ServerState::Stopped => (Tag::secondary().rounded_full(), i18n::tr("status.stopped")),
        ServerState::Starting => (Tag::warning().rounded_full(), i18n::tr("status.starting")),
        ServerState::Loading => (Tag::info().rounded_full(), i18n::tr("status.loading")),
        ServerState::Ready => (Tag::success().rounded_full(), i18n::tr("status.running")),
        ServerState::Unhealthy(_) => (Tag::warning().rounded_full(), i18n::tr("status.unhealthy")),
        ServerState::Stopping => (Tag::warning().rounded_full(), i18n::tr("status.stopping")),
        ServerState::Failed(_) => (Tag::danger().rounded_full(), i18n::tr("status.failed")),
    }
}

/// Subtle surface background for cards that stands out cleanly in both light and dark themes.
pub fn card_bg(cx: &App) -> Hsla {
    if cx.theme().is_dark() {
        cx.theme().secondary.opacity(0.45)
    } else {
        cx.theme().background
    }
}

/// Subtle page canvas tint so cards read as crisp modern desktop surfaces rather than flat frames.
pub fn canvas_bg(cx: &App) -> Hsla {
    if cx.theme().is_dark() {
        cx.theme().background
    } else {
        cx.theme().secondary.opacity(0.55)
    }
}
