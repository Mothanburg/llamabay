//! Clean two-tier parameter experience:
//! 1. Common Settings card (6–7 high-frequency parameters, zero duplicate `--model` entry)
//! 2. Collapsible Advanced Parameters section with instant search, filters, Upgrade Flag Diff,
//!    and frequency-ordered Accordion groups
//! 3. Collapsible Extra CLI Arguments card

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::accordion::Accordion;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, Window, div, px,
};
use llamabay_core::catalog::ParamSpec;
use llamabay_core::i18n;
use llamabay_core::overlay::GroupId;

use crate::app::LlamaBayApp;
use crate::theme::card_bg;
use crate::view_state::ParamFilter;

const QUICK_PARAM_FLAGS: &[&str] = &[
    "--ctx-size",
    "--n-gpu-layers",
    "--flash-attn",
    "--parallel",
    "--host",
    "--port",
];

impl LlamaBayApp {
    pub(crate) fn render_param_browser(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.editor.catalog.params.is_empty() {
            return v_flex().w_full();
        }

        let mut container = v_flex().w_full().gap_3();

        // 1. Upgrade Flag Diff Banner (always surfaced near top if incompatible flags exist)
        if !self.editor.flag_diff.unsupported.is_empty() {
            let count = self.editor.flag_diff.unsupported.len().to_string();
            let msg = i18n::tr_fmt("browser.flag_diff_title", &[("count", &count)]);
            container = container.child(
                v_flex()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().warning)
                    .bg(cx.theme().warning.opacity(0.08))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(IconName::TriangleAlert)
                                    .child(div().text_sm().font_medium().child(msg)),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .child(
                                        Button::new("btn-diff-inspect")
                                            .small()
                                            .label(i18n::tr("browser.flag_diff_inspect"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.open_flag_diff_dialog(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("btn-diff-move")
                                            .small()
                                            .label(i18n::tr("browser.flag_diff_move_extra"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.move_unsupported_to_extra(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("btn-diff-clear")
                                            .ghost()
                                            .small()
                                            .label(i18n::tr("browser.flag_diff_remove"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.clear_unsupported_flags(window, cx);
                                            })),
                                    ),
                            ),
                    ),
            );
        } else if !self.editor.flag_diff.newly_added.is_empty() {
            let count = self.editor.flag_diff.newly_added.len().to_string();
            let msg = i18n::tr_fmt("browser.flag_diff_added", &[("count", &count)]);
            container = container.child(Alert::info("flag-diff-added", msg));
        }

        // 2. Common Settings Card (6-7 high-frequency parameters)
        let quick_specs = self.collect_quick_specs();
        if !quick_specs.is_empty() {
            let mut quick_card = v_flex()
                .w_full()
                .p_3p5()
                .gap_2p5()
                .rounded_lg()
                .border_1()
                .border_color(cx.theme().border)
                .bg(card_bg(cx))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .child(i18n::tr("browser.quick_settings")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(i18n::tr("browser.quick_settings_desc")),
                        ),
                );
            quick_card = self.append_spec_grid(quick_card, &quick_specs, window, cx);
            container = container.child(quick_card);
        }

        // 3. Collapsible Advanced Parameters Section
        container = container.child(self.render_advanced_section(window, cx));

        // 4. Collapsible Extra CLI Arguments Card
        container = container.child(self.render_collapsible_launcher_settings(cx));
        container = container.child(self.render_extra_args_section(cx));

        container
    }

    pub(crate) fn is_quick(&self, spec: &ParamSpec) -> bool {
        QUICK_PARAM_FLAGS
            .iter()
            .any(|f| spec.flags.iter().any(|s| s == f))
            || (spec.canonical_flag == "--mmproj"
                && (!self.get_param_text("--mmproj").is_empty()
                    || !self.editor.sibling_mmproj.is_empty()))
    }

    fn collect_quick_specs(&self) -> Vec<ParamSpec> {
        let mut specs = Vec::new();
        let show_mmproj = !self.get_param_text("--mmproj").trim().is_empty()
            || !self.editor.sibling_mmproj.is_empty();
        if show_mmproj && let Some(s) = self.editor.catalog.get("--mmproj") {
            specs.push(s.clone());
        }
        for &flag in QUICK_PARAM_FLAGS {
            if let Some(spec) = self.editor.catalog.get(flag) {
                specs.push(spec.clone());
            }
        }
        specs
    }

    fn append_spec_grid(
        &mut self,
        mut parent: gpui_kit::Div,
        specs: &[ParamSpec],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let mut idx = 0;
        while idx < specs.len() {
            let first = &specs[idx];
            if first.full_width || window.viewport_size().width < px(760.) {
                let row = self.render_param_row(first, window, cx);
                parent = parent.child(row);
                idx += 1;
            } else if idx + 1 < specs.len() && !specs[idx + 1].full_width {
                let second = &specs[idx + 1];
                let left = self.render_param_row(first, window, cx);
                let right = self.render_param_row(second, window, cx);
                parent = parent.child(
                    h_flex()
                        .w_full()
                        .gap_3()
                        .items_start()
                        .child(div().flex_1().min_w_0().child(left))
                        .child(div().flex_1().min_w_0().child(right)),
                );
                idx += 2;
            } else {
                let row = self.render_param_row(first, window, cx);
                parent = parent.child(
                    h_flex()
                        .w_full()
                        .gap_3()
                        .child(div().flex_1().min_w_0().child(row))
                        .child(div().flex_1().min_w_0()),
                );
                idx += 1;
            }
        }
        parent
    }

    fn render_advanced_section(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let total_params = self
            .editor
            .catalog
            .params
            .iter()
            .filter(|p| p.canonical_flag != "--model")
            .count();
        let total_modified = self
            .editor
            .catalog
            .params
            .iter()
            .filter(|p| p.canonical_flag != "--model" && self.is_param_modified(p))
            .count();

        let expanded = self.view.advanced_params_expanded;
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };

        let summary_label = i18n::tr_fmt(
            "browser.advanced_summary",
            &[
                ("count", &total_params.to_string()),
                ("modified", &total_modified.to_string()),
            ],
        );

        let mut section = v_flex()
            .id("advanced")
            .anchor_scroll(Some(self.search_anchor.clone()))
            .w_full()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(card_bg(cx))
            .child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .gap_2p5()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                Button::new("btn-toggle-advanced")
                                    .ghost()
                                    .small()
                                    .icon(chevron)
                                    .label(i18n::tr("browser.advanced_params"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.view.advanced_params_expanded =
                                            !this.view.advanced_params_expanded;
                                        cx.notify();
                                    })),
                            )
                            .child(Tag::secondary().rounded_full().child(summary_label)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(240.0))
                            .max_w(px(420.0))
                            .child(Input::new(&self.search_input).cleanable(true)),
                    ),
            );

        if !expanded {
            return section;
        }

        let query_lower = self.view.search_query.trim().to_ascii_lowercase();
        let match_count = self.visible_param_count();

        let mut body = v_flex()
            .w_full()
            .p_3()
            .gap_3()
            .border_t_1()
            .border_color(cx.theme().border.opacity(0.6))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(filter_btn(
                                "flt-all",
                                i18n::tr("browser.filter_all"),
                                self.view.filter_mode == ParamFilter::All,
                                cx.listener(|this, _, _, cx| {
                                    this.view.filter_mode = ParamFilter::All;
                                    cx.notify();
                                }),
                            ))
                            .child(filter_btn(
                                "flt-mod",
                                i18n::tr("browser.filter_modified"),
                                self.view.filter_mode == ParamFilter::Modified,
                                cx.listener(|this, _, _, cx| {
                                    this.view.filter_mode = ParamFilter::Modified;
                                    cx.notify();
                                }),
                            ))
                            .child(filter_btn(
                                "flt-warn",
                                i18n::tr("browser.filter_warnings"),
                                self.view.filter_mode == ParamFilter::Warnings,
                                cx.listener(|this, _, _, cx| {
                                    this.view.filter_mode = ParamFilter::Warnings;
                                    cx.notify();
                                }),
                            ))
                            .child(Tag::secondary().rounded_full().child(i18n::tr_fmt(
                                "browser.matches",
                                &[("count", &match_count.to_string())],
                            ))),
                    )
                    .child(
                        Button::new("btn-reset-all")
                            .ghost()
                            .small()
                            .icon(IconName::RotateCcw)
                            .label(i18n::tr("header.reset_all"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm_reset(window, cx);
                            })),
                    ),
            );

        let mut active_groups: Vec<GroupId> = self
            .editor
            .catalog
            .active_groups()
            .into_iter()
            .filter(|&g| {
                self.editor
                    .catalog
                    .params_in_group(g)
                    .iter()
                    .any(|p| self.param_passes_filter(p, &query_lower))
            })
            .collect();

        let exact_flag = self
            .editor
            .catalog
            .resolve_flag(&query_lower)
            .map(str::to_owned);
        let exact = exact_flag.as_deref();
        active_groups.sort_by_key(|g| {
            !exact.is_some_and(|flag| self.editor.catalog.get(flag).is_some_and(|s| s.group == *g))
        });
        if active_groups.is_empty() {
            body = body.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(i18n::tr("release.no_matches"))
                    .child(
                        Button::new("clear-filters")
                            .small()
                            .label(i18n::tr("release.clear"))
                            .on_click(cx.listener(|this, _, w, cx| this.clear_filters(w, cx))),
                    ),
            );
        } else {
            let groups_for_toggle = active_groups.clone();
            let mut accordion = Accordion::new("param-accordion").multiple(true);

            for &group in &active_groups {
                let is_open = self.view.expanded_groups.contains(&group);
                let mut specs: Vec<_> = self
                    .editor
                    .catalog
                    .params_in_group(group)
                    .into_iter()
                    .filter(|p| self.param_passes_filter(p, &query_lower))
                    .cloned()
                    .collect();

                let modified_in_group = specs.iter().filter(|s| self.is_param_modified(s)).count();

                let group_title = i18n::tr(group.i18n_title_key());
                let group_desc = i18n::tr(group.i18n_desc_key());
                let count_badge = format!("{}", specs.len());

                let mut group_body = v_flex().w_full().gap_2p5().pt_1();

                if group.has_security_warning() {
                    group_body = group_body.child(Alert::warning(
                        "exp-security-warning",
                        i18n::tr("browser.experimental_warning"),
                    ));
                }

                if is_open {
                    specs.sort_by_key(|s| Some(s.canonical_flag.as_str()) != exact);
                    let mut editable = Vec::new();
                    for spec in specs {
                        if self.is_quick(&spec) {
                            let flag = spec.canonical_flag.clone();
                            group_body = group_body.child(
                                Button::new(gpui_kit::SharedString::from(format!("locate-{flag}")))
                                    .small()
                                    .ghost()
                                    .label(format!(
                                        "{} · {}  ↑ {}",
                                        spec.title(),
                                        flag,
                                        i18n::tr("browser.quick_settings")
                                    ))
                                    .on_click(
                                        cx.listener(move |this, _, w, cx| {
                                            this.locate(&flag, w, cx)
                                        }),
                                    ),
                            );
                        } else if !spec.is_applicable(self.active_values(), &self.editor.catalog) {
                            let deps = spec
                                .depends_on
                                .iter()
                                .map(|d| d.flag)
                                .collect::<Vec<_>>()
                                .join(", ");
                            group_body = group_body.child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!(
                                        "{} · {} {deps}",
                                        spec.canonical_flag,
                                        i18n::tr("release.requires")
                                    )),
                            );
                        } else {
                            editable.push(spec);
                        }
                    }
                    group_body = self.append_spec_grid(group_body, &editable, window, cx);
                    group_body = group_body.child(
                        h_flex().justify_end().pt_1().child(
                            Button::new(("reset-group", group as usize))
                                .ghost()
                                .xsmall()
                                .icon(IconName::RotateCcw)
                                .label(i18n::tr(
                                    if query_lower.is_empty()
                                        && self.view.filter_mode == ParamFilter::All
                                    {
                                        "browser.reset_group"
                                    } else {
                                        "release.reset_results"
                                    },
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.reset_group(group, window, cx);
                                })),
                        ),
                    );
                }

                let mut title_el = h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(div().font_semibold().text_sm().child(group_title))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(group_desc),
                    )
                    .child(Tag::secondary().rounded_full().child(count_badge));

                if modified_in_group > 0 {
                    title_el = title_el.child(
                        Tag::primary()
                            .outline()
                            .rounded_full()
                            .child(format!("*{modified_in_group}")),
                    );
                }

                accordion = accordion.item(move |item| {
                    item.open(is_open)
                        .icon(group_icon(group))
                        .title(title_el)
                        .child(group_body)
                });
            }

            accordion = accordion.on_toggle_click(cx.listener(
                move |this, open_indices: &[usize], _, cx| {
                    let mut next_open = std::collections::HashSet::new();
                    for &idx in open_indices {
                        if let Some(&g) = groups_for_toggle.get(idx) {
                            next_open.insert(g);
                        }
                    }
                    this.view.expanded_groups = next_open;
                    cx.notify();
                },
            ));

            body = body.child(accordion);
        }

        section = section.child(body);
        section
    }

    fn render_extra_args_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let has_extra = !self.editor.app_state.launcher.extra_args.trim().is_empty();
        let expanded = self.view.extra_args_expanded;
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };

        let mut card = v_flex()
            .id("extra-card")
            .anchor_scroll(
                (self.view.target == "launcher.extra_args").then(|| self.target_anchor.clone()),
            )
            .w_full()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(card_bg(cx))
            .child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .justify_between()
                    .items_center()
                    .child(
                        Button::new("btn-toggle-extra-args")
                            .ghost()
                            .small()
                            .icon(chevron)
                            .label(i18n::tr(
                                if !expanded && has_extra && self.editor.draft_plan.has_secrets {
                                    "release.show_extra"
                                } else {
                                    "browser.extra_args"
                                },
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.view.extra_args_expanded = !this.view.extra_args_expanded;
                                cx.notify();
                            })),
                    )
                    .child(if has_extra {
                        Tag::primary()
                            .outline()
                            .rounded_full()
                            .child("*1")
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    }),
            );

        if expanded {
            card = card.child(
                div()
                    .w_full()
                    .px_3()
                    .pb_3()
                    .pt_1()
                    .border_t_1()
                    .border_color(cx.theme().border.opacity(0.6))
                    .child(Input::new(&self.extra_args_input).mask_toggle()),
            );
        }

        card
    }
}

fn filter_btn(
    id: &'static str,
    label: String,
    active: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Button {
    let btn = Button::new(id).small().label(label).on_click(on_click);
    if active { btn.primary() } else { btn.ghost() }
}

fn group_icon(group: GroupId) -> IconName {
    match group {
        GroupId::Core => IconName::SlidersHorizontal,
        GroupId::Speculative | GroupId::SpecAdvanced => IconName::Sparkles,
        GroupId::Sampling | GroupId::SamplingAdvanced => IconName::Settings,
        GroupId::Performance | GroupId::OffloadCpu => IconName::Cpu,
        GroupId::Multimodal => IconName::FolderOpen,
        GroupId::Api => IconName::Globe,
        GroupId::ModelLoading => IconName::FolderOpen,
        GroupId::ContextRope => IconName::RefreshCw,
        GroupId::ChatReasoning => IconName::Info,
        GroupId::Logging => IconName::Terminal,
        GroupId::Experimental => IconName::TriangleAlert,
        GroupId::Other => IconName::Settings,
    }
}
