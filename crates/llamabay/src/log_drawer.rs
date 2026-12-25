//! Resizable bottom drawer with 3 tabs: Live Logs, Command Preview (redacted by default,
//! Bash/PowerShell), and Validation & Live API Endpoints (using active runtime snapshot).

use gpui_kit::assets::IconName;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::{ScrollableElement as _, ScrollbarAxis};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use llamabay_core::i18n;
use llamabay_core::runner::ServerState;

use crate::app::LlamaBayApp;
use crate::view_state::{DrawerTab, ShellKind};

/// Cap rendered log DOM lines until Milestone 1B replaces this list with `v_virtual_list`.
const MAX_VISIBLE_LOG_ROWS: usize = 600;

impl LlamaBayApp {
    pub(crate) fn render_log_drawer(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected_idx = match self.view.drawer_tab {
            DrawerTab::Logs => 0,
            DrawerTab::Command => 1,
            DrawerTab::StatusApi => 2,
        };

        let issue_count = self.editor.draft_plan.validation.errors.len()
            + self.editor.draft_plan.validation.warnings.len();
        let status_tab_label = if issue_count > 0 {
            format!("{} ({issue_count})", i18n::tr("drawer.tab_status"))
        } else {
            i18n::tr("drawer.tab_status")
        };

        let tab_bar = h_flex()
            .w_full()
            .px_3()
            .py_1()
            .justify_between()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                TabBar::new("drawer-tabs")
                    .underline()
                    .selected_index(selected_idx)
                    .child(Tab::new().label(i18n::tr("drawer.tab_logs")))
                    .child(Tab::new().label(i18n::tr("drawer.tab_command")))
                    .child(Tab::new().label(status_tab_label))
                    .on_click(cx.listener(|this, idx: &usize, _, cx| {
                        this.view.drawer_tab = match *idx {
                            0 => DrawerTab::Logs,
                            1 => DrawerTab::Command,
                            _ => DrawerTab::StatusApi,
                        };
                        cx.notify();
                    })),
            )
            .child(
                Button::new("btn-drawer-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::X)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.view.drawer_visible = false;
                        cx.notify();
                    })),
            );

        let content: gpui_kit::AnyElement = match self.view.drawer_tab {
            DrawerTab::Logs => self.render_logs_tab(cx).into_any_element(),
            DrawerTab::Command => self.render_command_tab(cx).into_any_element(),
            DrawerTab::StatusApi => self.render_status_api_tab(cx).into_any_element(),
        };

        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .border_t_1()
            .border_color(cx.theme().border)
            .child(tab_bar)
            .child(div().flex_1().min_h_0().w_full().child(content))
    }

    fn render_logs_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let filter_lower = self.view.log_filter_query.trim().to_ascii_lowercase();
        let filtered: Vec<&String> = self
            .runtime
            .logs
            .iter()
            .filter(|line| {
                filter_lower.is_empty() || line.to_ascii_lowercase().contains(&filter_lower)
            })
            .collect();

        let skip = filtered.len().saturating_sub(MAX_VISIBLE_LOG_ROWS);
        let visible_slice = &filtered[skip..];

        let mut list = v_flex().w_full().gap_0p5().p_2();
        for line in visible_slice {
            list = list.child(
                div()
                    .text_xs()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().foreground)
                    .child((*line).clone()),
            );
        }

        v_flex()
            .size_full()
            .child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_1p5()
                    .gap_2()
                    .items_center()
                    .border_b_1()
                    .border_color(cx.theme().border.opacity(0.6))
                    .child(
                        div()
                            .w(px(240.0))
                            .child(Input::new(&self.log_filter_input).cleanable(true)),
                    )
                    .child(
                        Switch::new("log-autoscroll")
                            .label(i18n::tr("drawer.auto_scroll"))
                            .checked(self.view.auto_scroll)
                            .on_change(cx.listener(|this, val, _, cx| {
                                this.view.auto_scroll = *val;
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("btn-copy-logs")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Copy)
                            .label(i18n::tr("drawer.copy_logs"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let all = this.runtime.logs.join("\n");
                                this.copy_to_clipboard(&all, window, cx);
                            })),
                    )
                    .child(
                        Button::new("btn-clear-logs")
                            .ghost()
                            .xsmall()
                            .icon(IconName::X)
                            .label(i18n::tr("drawer.clear_logs"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.runtime.clear_logs();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("log-scroll-body")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .scrollbar(&self.log_scroll, ScrollbarAxis::Vertical)
                    .track_scroll(&self.log_scroll)
                    .child(list),
            )
    }

    fn render_command_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cmd_text = self.current_command_preview().to_string();
        let is_bash = self.view.shell_kind == ShellKind::Bash;
        let has_secrets = self.editor.draft_plan.has_secrets;

        let mut actions_row = h_flex().gap_1p5().items_center().child(
            Button::new("cmd-copy-btn")
                .small()
                .icon(IconName::Copy)
                .label(i18n::tr("header.copy_cmd"))
                .on_click(cx.listener(|this, _, window, cx| {
                    let cmd = this.current_command_preview().to_string();
                    this.copy_to_clipboard(&cmd, window, cx);
                })),
        );

        if has_secrets {
            actions_row = actions_row.child(
                Button::new("cmd-copy-full-btn")
                    .ghost()
                    .small()
                    .icon(IconName::Lock)
                    .label(i18n::tr("header.copy_cmd_full"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let cmd = this.current_command_full().to_string();
                        this.copy_to_clipboard(&cmd, window, cx);
                    })),
            );
        }

        let mut col = v_flex().size_full().p_3().gap_2().child(
            h_flex()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap_2()
                .child(
                    h_flex()
                        .gap_1()
                        .child({
                            let b = Button::new("cmd-bash")
                                .xsmall()
                                .label(i18n::tr("drawer.shell_bash"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.view.shell_kind = ShellKind::Bash;
                                    cx.notify();
                                }));
                            if is_bash { b.primary() } else { b.ghost() }
                        })
                        .child({
                            let b = Button::new("cmd-ps")
                                .xsmall()
                                .label(i18n::tr("drawer.shell_powershell"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.view.shell_kind = ShellKind::PowerShell;
                                    cx.notify();
                                }));
                            if !is_bash { b.primary() } else { b.ghost() }
                        }),
                )
                .child(actions_row),
        );

        if has_secrets {
            col = col.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(i18n::tr("drawer.secrets_redacted_hint")),
            );
        }

        col.child(
            div()
                .flex_1()
                .w_full()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary.opacity(0.35))
                .text_xs()
                .font_family(cx.theme().mono_font_family.clone())
                .child(cmd_text),
        )
    }

    fn render_status_api_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_ready = matches!(self.runtime.server_state, ServerState::Ready);
        let is_unhealthy = matches!(self.runtime.server_state, ServerState::Unhealthy(_));
        let is_active = self.runtime.server_state.is_active();
        let endpoint = self.effective_endpoint();
        let endpoint_diverged = is_active
            && self
                .runtime
                .active_plan
                .as_ref()
                .is_some_and(|p| p.endpoint != self.editor.draft_plan.endpoint);

        let alias = {
            let a = self.get_param_text("--alias");
            if a.is_empty() { None } else { Some(a) }
        };
        let curl = endpoint.curl_snippet(alias.as_deref());
        let validation = &self.editor.draft_plan.validation;

        let mut left = v_flex().flex_1().min_w(px(280.0)).gap_2();
        if is_unhealthy {
            left = left.child(
                v_flex()
                    .gap_1p5()
                    .child(Alert::warning(
                        "unhealthy-alert",
                        i18n::tr("drawer.unhealthy_notice"),
                    ))
                    .child(
                        Button::new("btn-retry-health")
                            .small()
                            .icon(IconName::RefreshCw)
                            .label(i18n::tr("header.retry_health"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.retry_health_check(cx);
                            })),
                    ),
            );
        }

        if validation.errors.is_empty() && validation.warnings.is_empty() {
            left = left.child(
                h_flex().gap_2().items_center().child(
                    Tag::success()
                        .rounded_full()
                        .child(i18n::tr("drawer.no_issues")),
                ),
            );
        } else {
            if !validation.errors.is_empty() {
                let heading = i18n::tr_fmt(
                    "drawer.errors_heading",
                    &[("count", &validation.errors.len().to_string())],
                );
                left = left.child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(cx.theme().danger)
                        .child(heading),
                );
                for (i, err) in validation.errors.iter().enumerate() {
                    let focus_key = err.focus_key.clone();
                    left = left.child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().danger)
                                    .child(format!("• {}", err.message)),
                            )
                            .when_some(focus_key, |el, key| {
                                el.child(
                                    Button::new(("focus-err", i))
                                        .ghost()
                                        .xsmall()
                                        .label(key.clone())
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.syncing_inputs = true;
                                            this.search_input.update(cx, |s, cx| {
                                                s.set_value(key.clone(), window, cx);
                                            });
                                            this.syncing_inputs = false;
                                            this.update_search_query(key.clone());
                                            cx.notify();
                                        })),
                                )
                            }),
                    );
                }
            }
            if !validation.warnings.is_empty() {
                let heading = i18n::tr_fmt(
                    "drawer.warnings_heading",
                    &[("count", &validation.warnings.len().to_string())],
                );
                left = left.child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .text_color(cx.theme().warning)
                        .child(heading),
                );
                for warn in &validation.warnings {
                    left = left.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().warning)
                            .child(format!("• {}", warn.message)),
                    );
                }
            }
        }

        let openai_url = endpoint.openai_base_url.clone();
        let anthropic_url = endpoint.anthropic_base_url.clone();
        let curl_copy = curl.clone();

        let mut right = v_flex().flex_1().min_w(px(320.0)).gap_2().child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .child(i18n::tr("drawer.endpoints_heading")),
                )
                .child(if is_ready {
                    Tag::success()
                        .rounded_full()
                        .child(i18n::tr("status.running"))
                } else if is_unhealthy {
                    Tag::warning()
                        .rounded_full()
                        .child(i18n::tr("status.unhealthy"))
                } else {
                    Tag::secondary()
                        .rounded_full()
                        .child(i18n::tr("drawer.server_not_running"))
                }),
        );

        if endpoint_diverged {
            right = right.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(i18n::tr("drawer.active_endpoint_notice")),
            );
        }

        right = right
            .child(endpoint_row(
                "ep-openai",
                i18n::tr("drawer.openai_endpoint"),
                openai_url.clone(),
                cx.listener(move |this, _, window, cx| {
                    this.copy_to_clipboard(&openai_url, window, cx);
                }),
                cx,
            ))
            .child(endpoint_row(
                "ep-anthropic",
                i18n::tr("drawer.anthropic_endpoint"),
                anthropic_url.clone(),
                cx.listener(move |this, _, window, cx| {
                    this.copy_to_clipboard(&anthropic_url, window, cx);
                }),
                cx,
            ))
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(i18n::tr("drawer.curl_snippet")),
                            )
                            .child(
                                Button::new("btn-copy-curl")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Copy)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.copy_to_clipboard(&curl_copy, window, cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().secondary.opacity(0.35))
                            .text_xs()
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(curl),
                    ),
            );

        h_flex()
            .size_full()
            .p_3()
            .gap_4()
            .items_start()
            .flex_wrap()
            .child(left)
            .child(right)
    }
}

fn endpoint_row(
    id: &'static str,
    label: String,
    url: String,
    on_copy: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .gap_2()
        .px_2p5()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(cx.theme().border)
        .child(
            v_flex()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(label),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(url),
                ),
        )
        .child(
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(IconName::Copy)
                .on_click(on_copy),
        )
}
