//! UI presentation state: search/filter, accordion expansion, drawer tab, theme, locale,
//! and non-blocking loading indicators.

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
    pub search_query: String,
    pub filter_mode: ParamFilter,
    pub expanded_groups: HashSet<GroupId>,
    pub pre_search_expanded: Option<HashSet<GroupId>>,
    pub drawer_tab: DrawerTab,
    pub shell_kind: ShellKind,
    pub drawer_visible: bool,
    pub auto_scroll: bool,
    pub log_filter_query: String,

    pub is_probing_binary: bool,
    pub is_probing_devices: bool,
    pub is_inspecting_model: bool,
    pub is_starting_launch: bool,
    pub is_closing: bool,
}

impl ViewState {
    pub fn new(theme_raw: &str, locale: String) -> Self {
        let expanded_groups: HashSet<GroupId> = GroupId::ALL
            .iter()
            .copied()
            .filter(|g| g.default_expanded())
            .collect();

        Self {
            theme_mode: AppThemeMode::parse(theme_raw),
            locale,
            search_query: String::new(),
            filter_mode: ParamFilter::All,
            expanded_groups,
            pre_search_expanded: None,
            drawer_tab: DrawerTab::Logs,
            shell_kind: if cfg!(windows) {
                ShellKind::PowerShell
            } else {
                ShellKind::Bash
            },
            drawer_visible: true,
            auto_scroll: true,
            log_filter_query: String::new(),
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
            let q = self.search_query.trim().to_ascii_lowercase();
            let matching_groups: HashSet<GroupId> = catalog
                .params
                .iter()
                .filter(|p| p.matches_query(&q))
                .map(|p| p.group)
                .collect();
            self.expanded_groups = matching_groups;
        }
    }
}
