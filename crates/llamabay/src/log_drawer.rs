//! Resizable bottom drawer with 3 tabs: Virtualized 5,000-line Live Logs (`v_virtual_list`),
//! Redacted Command Preview (Bash/PowerShell), and Validation & Live API Endpoints,
//! plus a 1-row bottom status bar for 1-click access even when the drawer is collapsed.

use std::rc::Rc;

use gpui_kit::InteractiveElement as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::{ScrollableElement as _, Scrollbar};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex, v_virtual_list,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, IntoElement, ParentElement as _, Pixels, Size, Styled as _, Window, div, px, size,
};
use llamabay_core::i18n;
use llamabay_core::runner::ServerState;

use crate::app::LlamaBayApp;
use crate::view_state::{DrawerTab, ShellKind};

const LOG_ROW_HEIGHT_PX: f32 = 20.0;

impl LlamaBayApp {
    /// Compact 1-row bottom bar offering instant 1-click access to Logs / Command / API tabs
    /// even when the bottom drawer starts collapsed.
    pub(crate) fn render_bottom_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let log_count = self.runtime.logs.len();
        let issue_count = if self.view.has_attempted_launch {
            self.editor.draft_plan.validation.errors.len()
                + self.editor.draft_plan.validation.warnings.len()
        } else {
            self.editor.draft_plan.validation.warnings.len()
        };

        let logs_label = if log_count > 0 {
            format!("{} ({log_count})", i18n::tr("drawer.tab_logs"))
        } else {
            i18n::tr("drawer.tab_logs")
        };

        let status_label = if issue_count > 0 {
            format!("{} ({issue_count})", i18n::tr("drawer.tab_status"))
        } else {
            i18n::tr("drawer.tab_status")
        };

        let endpoint_hint = if self.runtime.server_state.is_active() {
            Some(self.effective_endpoint().openai_base_url.clone())
        } else {
            None
        };

        let tab_btn = |id: &'static str,
                       tab: DrawerTab,
                       icon: IconName,
                       label: String,
                       cx: &mut Context<Self>| {
            let active = self.view.drawer_visible && self.view.drawer_tab == tab;
            let btn = Button::new(id)
                .xsmall()
                .icon(icon)
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.view.drawer_visible && this.view.drawer_tab == tab {
                        this.view.drawer_visible = false;
                    } else {
                        this.view.drawer_visible = true;
                        this.view.drawer_tab = tab;
                    }
                    cx.notify();
                }));
            if active { btn.primary() } else { btn.ghost() }
        };

        let mut bar = h_flex()
            .w_full()
            .px_3()
            .py_1()
            .gap_1p5()
            .items_center()
            .justify_between()
            .bg(cx.theme().background)
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(tab_btn(
                        "bbar-logs",
                        DrawerTab::Logs,
                        IconName::Terminal,
                        logs_label,
                        cx,
                    ))
                    .child(tab_btn(
                        "bbar-cmd",
                        DrawerTab::Command,
                        IconName::Copy,
                        i18n::tr("drawer.tab_command"),
                        cx,
                    ))
                    .child(tab_btn(
                        "bbar-status",
                        DrawerTab::StatusApi,
                        IconName::Globe,
                        status_label,
                        cx,
                    )),
            );

        if let Some(url) = endpoint_hint {
            bar = bar.child(
                div()
                    .text_size(px(13.))
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .child(url),
            );
        }

        bar
    }

    pub(crate) fn render_log_drawer(
        &mut self,
        window: &mut Window,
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
            DrawerTab::StatusApi => self
                .render_status_api_tab(window.viewport_size().width < px(760.), cx)
                .into_any_element(),
        };

        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .w(px(56.))
                    .h(px(4.))
                    .rounded_full()
                    .bg(cx.theme().muted_foreground.opacity(0.55))
                    .mx_auto(),
            )
            .child(tab_bar)
            .child(div().flex_1().min_h_0().w_full().child(content))
    }

    fn render_logs_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = if self.view.log_filter_query.trim().is_empty() {
            self.runtime.logs.len()
        } else {
            self.filtered_logs.len()
        };
        let filtering = !self.view.log_filter_query.trim().is_empty();
        let count_tag = if filtering {
            i18n::tr_fmt(
                "release.matches",
                &[
                    ("matches", &count.to_string()),
                    ("total", &self.runtime.logs.len().to_string()),
                ],
            )
        } else {
            i18n::tr_fmt("drawer.logs_count", &[("count", &count.to_string())])
        };

        let body: gpui_kit::AnyElement = if count == 0 {
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .p_4()
                .text_size(px(13.))
                .text_color(cx.theme().muted_foreground)
                .child(i18n::tr(if filtering && !self.runtime.logs.is_empty() {
                    "release.no_logs"
                } else if self.view.logs_cleared {
                    "release.cleared"
                } else if self.runtime.server_state.is_active() {
                    "release.waiting"
                } else {
                    "drawer.logs_empty"
                }))
                .children(filtering.then(|| {
                    Button::new("clear-log-filter")
                        .small()
                        .label(i18n::tr("release.clear"))
                        .on_click(cx.listener(|a, _, w, cx| {
                            a.log_filter_input
                                .update(cx, |s, cx| s.set_value("", w, cx))
                        }))
                }))
                .into_any_element()
        } else {
            // GPUI measures the width of the first rendered row. Give every
            // virtual row enough room for the longest line in this snapshot.
            let width = px(24.
                + self
                    .runtime
                    .logs
                    .iter()
                    .map(String::len)
                    .max()
                    .unwrap_or_default() as f32
                    * 8.);
            let item_sizes: Rc<Vec<Size<Pixels>>> =
                Rc::new(vec![size(width, px(LOG_ROW_HEIGHT_PX)); count]);
            let entity = cx.entity().clone();
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    v_virtual_list(
                        entity,
                        "log-virtual-list",
                        item_sizes,
                        move |app, visible_range, _window, cx| {
                            let mono = cx.theme().mono_font_family.clone();
                            let fg = cx.theme().foreground;
                            visible_range
                                .filter_map(|ix| app.log_line(ix))
                                .map(|line| {
                                    div()
                                        .h(px(LOG_ROW_HEIGHT_PX))
                                        .w(width)
                                        .px_2()
                                        .text_size(px(13.))
                                        .font_family(mono.clone())
                                        .text_color(fg)
                                        .whitespace_nowrap()
                                        .child(line.clone())
                                })
                                .collect()
                        },
                    )
                    .size_full()
                    .track_scroll(&self.log_scroll),
                )
                .child(Scrollbar::vertical(&self.log_scroll))
                .child(Scrollbar::horizontal(&self.log_scroll))
                .into_any_element()
        };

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
                            .flex_1()
                            .min_w(px(100.))
                            .max_w(px(240.))
                            .child(Input::new(&self.log_filter_input).cleanable(true)),
                    )
                    .child(Tag::secondary().rounded_full().child(count_tag))
                    .child(
                        Switch::new("log-autoscroll")
                            .label(i18n::tr("drawer.auto_scroll"))
                            .checked(self.view.auto_scroll)
                            .on_change(cx.listener(|this, val, _, cx| {
                                this.view.auto_scroll = *val;
                                cx.notify();
                            })),
                    )
                    .flex_wrap()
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
                                this.clear_all_logs(cx);
                            })),
                    ),
            )
            .child(body)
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

        let mut col = v_flex()
            .w_full()
            .p_3()
            .gap_2()
            .child(i18n::tr("release.next_command"))
            .child(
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
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child(i18n::tr("drawer.secrets_redacted_hint")),
            );
        }

        div()
            .id("command-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .child(
                col.child(
                    div()
                        .w_full()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary.opacity(0.35))
                        .text_size(px(13.))
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(wrap_command(&cmd_text, 80)),
                ),
            )
    }

    fn render_status_api_tab(&self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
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

        let curl = endpoint.curl_snippet(None);
        let validation = &self.editor.draft_plan.validation;

        let mut left = v_flex().w_full().gap_2();
        if let ServerState::Unhealthy(reason) = &self.runtime.server_state {
            left = left.child(
                v_flex()
                    .gap_1p5()
                    .child(Alert::warning("unhealthy-alert", reason.clone()))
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
                        .text_size(px(13.))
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
                            .flex_wrap()
                            .child(
                                div()
                                    .w_full()
                                    .text_size(px(13.))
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
                                            this.locate(&key, window, cx);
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
                        .text_size(px(13.))
                        .font_semibold()
                        .text_color(cx.theme().warning)
                        .child(heading),
                );
                for warn in &validation.warnings {
                    left = left.child(
                        div()
                            .text_size(px(13.))
                            .text_color(cx.theme().warning)
                            .child(format!("• {}", warn.message)),
                    );
                }
            }
        }

        left = left
            .child(
                div()
                    .text_sm()
                    .font_semibold()
                    .child(i18n::tr("release.next_command")),
            )
            .child(
                div()
                    .w_full()
                    .p_2()
                    .rounded_md()
                    .bg(cx.theme().secondary.opacity(0.35))
                    .text_size(px(13.))
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(wrap_command(
                        self.current_command_preview(),
                        if narrow { 62 } else { 44 },
                    )),
            );
        let openai_url = endpoint.openai_base_url.clone();
        let anthropic_url = endpoint.anthropic_base_url.clone();
        let curl_copy = curl.clone();

        let mut right = v_flex().w_full().gap_2().child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .text_size(px(13.))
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

        if endpoint.authenticated {
            right = right.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(i18n::tr("release.auth_hint")),
            );
        }
        if endpoint_diverged {
            right = right.child(
                div()
                    .text_size(px(13.))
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
                                    .text_size(px(13.))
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
                            .text_size(px(13.))
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(wrap_command(&curl, if narrow { 62 } else { 44 })),
                    ),
            );

        if narrow {
            div()
                .id("api-stack")
                .size_full()
                .overflow_y_scrollbar()
                .child(v_flex().w_full().p_3().gap_4().child(left).child(right))
                .into_any_element()
        } else {
            h_flex()
                .size_full()
                .gap_3()
                .child(
                    div()
                        .id("validation-scroll")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .p_3()
                        .overflow_y_scrollbar()
                        .child(left),
                )
                .child(
                    div()
                        .id("api-scroll")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .p_3()
                        .overflow_y_scrollbar()
                        .child(right),
                )
                .into_any_element()
        }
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
                        .text_size(px(13.))
                        .text_color(cx.theme().muted_foreground)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(13.))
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

// Break long paths as well as words in the display only. Clipboard contents
// always come directly from the launch plan.
fn wrap_command(text: &str, width: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut col = 0;
    for part in text.split_inclusive(' ') {
        if col > 0 && col + part.chars().count() > width {
            out.push('\n');
            col = 0;
        }
        for ch in part.chars() {
            if col == width {
                out.push('\n');
                col = 0;
            }
            out.push(ch);
            col += 1;
        }
    }
    out
}
