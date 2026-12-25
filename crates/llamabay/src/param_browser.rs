//! Search bar, filter chips, Upgrade Flag Diff alert banner, frequency-ordered Accordion sections,
//! and Extra CLI Arguments card.

use gpui_kit::assets::IconName;
use gpui_kit::component::accordion::Accordion;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, Window, div, px};
use llamabay_core::i18n;
use llamabay_core::overlay::GroupId;

use crate::app::LlamaBayApp;
use crate::theme::card_bg;
use crate::view_state::ParamFilter;

impl LlamaBayApp {
    pub(crate) fn render_param_browser(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let query_lower = self.view.search_query.trim().to_ascii_lowercase();
        let match_count = self.visible_param_count();

        let mut container = v_flex().w_full().gap_3();

        // 1. Search & filter toolbar
        let toolbar = h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                div()
                    .flex_1()
                    .min_w(px(260.0))
                    .child(Input::new(&self.search_input).cleanable(true)),
            )
            .child(Tag::secondary().rounded_full().child(i18n::tr_fmt(
                "browser.matches",
                &[("count", &match_count.to_string())],
            )))
            .child(
                h_flex()
                    .gap_1()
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
                    )),
            )
            .child(
                Button::new("btn-reset-all")
                    .ghost()
                    .small()
                    .icon(IconName::RotateCcw)
                    .label(i18n::tr("header.reset_all"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.reset_all(window, cx);
                    })),
            );
        container = container.child(toolbar);

        // 2. Upgrade Flag Diff Banner (unsupported flags + newly added hint)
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

        // 3. Frequency-ordered collapsible Accordion groups
        let active_groups: Vec<GroupId> = self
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

        if !active_groups.is_empty() {
            let groups_for_toggle = active_groups.clone();
            let mut accordion = Accordion::new("param-accordion").multiple(true);

            for &group in &active_groups {
                let is_open = self.view.expanded_groups.contains(&group);
                let specs: Vec<_> = self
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

                let mut body = v_flex().w_full().gap_2p5().pt_1();

                if group.has_security_warning() {
                    body = body.child(Alert::warning(
                        "exp-security-warning",
                        i18n::tr("browser.experimental_warning"),
                    ));
                }

                // Only render children when section is expanded (keeps 200+ params snappy & lazy!).
                if is_open {
                    let mut idx = 0;
                    while idx < specs.len() {
                        let first = &specs[idx];
                        if first.full_width {
                            let row = self.render_param_row(first, window, cx);
                            body = body.child(row);
                            idx += 1;
                        } else if idx + 1 < specs.len() && !specs[idx + 1].full_width {
                            let second = &specs[idx + 1];
                            let left = self.render_param_row(first, window, cx);
                            let right = self.render_param_row(second, window, cx);
                            body = body.child(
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
                            body = body.child(
                                h_flex()
                                    .w_full()
                                    .gap_3()
                                    .child(div().flex_1().min_w_0().child(row))
                                    .child(div().flex_1().min_w_0()),
                            );
                            idx += 1;
                        }
                    }

                    body = body.child(
                        h_flex().justify_end().pt_1().child(
                            Button::new(("reset-group", group as usize))
                                .ghost()
                                .xsmall()
                                .icon(IconName::RotateCcw)
                                .label(i18n::tr("browser.reset_group"))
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
                        .child(body)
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

            container =
                container.child(div().w_full().rounded_lg().bg(card_bg(cx)).child(accordion));
        }

        // 4. Extra CLI Arguments card
        container = container.child(
            v_flex()
                .w_full()
                .p_3()
                .gap_1p5()
                .rounded_lg()
                .border_1()
                .border_color(cx.theme().border)
                .bg(card_bg(cx))
                .child(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .child(IconName::Terminal)
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(cx.theme().muted_foreground)
                                .child(i18n::tr("browser.extra_args")),
                        ),
                )
                .child(Input::new(&self.extra_args_input)),
        );

        container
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
