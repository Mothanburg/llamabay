//! UI presentation state: search/filter, accordion expansion, collapsible sections,
//! neutral first-launch error gating, drawer tab, theme, locale, and loading indicators.

use std::collections::HashSet;

use llamabay_core::catalog::Catalog;
use llamabay_core::overlay::GroupId;

use crate::theme::AppThemeMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamFilter {
    All,
    Modified,
    Warnings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerTab {
    Logs,
    Command,
    StatusApi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Bash,
    PowerShell,
}

pub struct ViewState {
    pub theme_mode: AppThemeMode,
    pub locale: String,
    pub target: String,
    pub logs_cleared: bool,
    pub inspection_in_flight: bool,
    pub validation_in_flight: bool,
    pub cancel_start: bool,
    pub close_after_start: bool,
    pub search_query: String,
    pub filter_mode: ParamFilter,
    pub expanded_groups: HashSet<GroupId>,
    pub pre_search_expanded: Option<HashSet<GroupId>>,
    pub drawer_tab: DrawerTab,
    pub shell_kind: ShellKind,
    pub drawer_visible: bool,
    pub auto_scroll: bool,
    pub log_filter_query: String,

    pub launcher_settings_expanded: bool,
    pub advanced_params_expanded: bool,
    pub extra_args_expanded: bool,
    pub has_attempted_launch: bool,
    pub touched_flags: HashSet<String>,

    pub is_probing_binary: bool,
    pub is_probing_devices: bool,
    pub is_inspecting_model: bool,
    pub is_starting_launch: bool,
    pub is_closing: bool,
}

impl ViewState {
    pub fn new(theme_raw: &str, locale: String) -> Self {
        Self {
            theme_mode: AppThemeMode::parse(theme_raw),
            locale,
            target: String::new(),
            logs_cleared: false,
            inspection_in_flight: false,
            validation_in_flight: false,
            cancel_start: false,
            close_after_start: false,
            search_query: String::new(),
            filter_mode: ParamFilter::All,
            expanded_groups: HashSet::new(),
            pre_search_expanded: None,
            drawer_tab: DrawerTab::Logs,
            shell_kind: if cfg!(windows) {
                ShellKind::PowerShell
            } else {
                ShellKind::Bash
            },
            drawer_visible: false,
            auto_scroll: true,
            log_filter_query: String::new(),
            launcher_settings_expanded: false,
            advanced_params_expanded: false,
            extra_args_expanded: false,
            has_attempted_launch: false,
            touched_flags: HashSet::new(),
            is_probing_binary: false,
            is_probing_devices: false,
            is_inspecting_model: false,
            is_starting_launch: false,
            is_closing: false,
        }
    }

    pub fn update_search_query(&mut self, query: String, catalog: &Catalog) {
        let was_empty = self.search_query.trim().is_empty();
        let now_empty = query.trim().is_empty();
        self.search_query = query;

        if was_empty && !now_empty {
            self.pre_search_expanded = Some(self.expanded_groups.clone());
        }

        if now_empty {
            if let Some(prev) = self.pre_search_expanded.take() {
                self.expanded_groups = prev;
            }
        } else {
            self.advanced_params_expanded = true;
            let q = self.search_query.trim().to_ascii_lowercase();
            let matching_groups: HashSet<GroupId> = catalog
                .params
                .iter()
                .filter(|p| p.canonical_flag != "--model" && p.matches_query(&q))
                .map(|p| p.group)
                .collect();
            self.expanded_groups = matching_groups;
        }
    }
}
