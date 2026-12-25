//! Responsive, uncluttered top application header bar with core labelled actions and
//! a `DropdownMenu` overflow menu for secondary utilities.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex,
};
use gpui_kit::{Anchor, Context, IntoElement, ParentElement as _, Styled as _, Window, div};
use llamabay_core::i18n;
use llamabay_core::runner::ServerState;

use crate::app::LlamaBayApp;
use crate::theme::status_tag;

impl LlamaBayApp {
    pub(crate) fn render_header(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_active = self.runtime.server_state.is_active();
        let is_stopping = matches!(self.runtime.server_state, ServerState::Stopping);
        let can_open_webui = self.runtime.server_state.can_open_webui();
        let (pill, pill_label) = status_tag(&self.runtime.server_state);

        let version_badge = if self.view.is_probing_binary {
            Some(
                Tag::info()
                    .outline()
                    .rounded_full()
                    .child(i18n::tr("header.probing")),
            )
        } else {
            self.editor.binary_info.as_ref().map(|bin| {
                let text = if bin.version_short.is_empty() {
                    bin.mode.display_badge()
                } else {
                    format!("{} · {}", bin.mode.display_badge(), bin.version_short)
                };
                Tag::info().outline().rounded_full().child(text)
            })
        };

        let locale_label = if self.view.locale == "zh-CN" {
            "中文"
        } else {
            "EN"
        };

        let app_weak = cx.entity().downgrade();
        let has_secrets = self.editor.draft_plan.has_secrets;
        let theme_icon = self.view.theme_mode.icon();
        let theme_label = self.view.theme_mode.label();

        let mut left = h_flex()
            .gap_2p5()
            .items_center()
            .child(
                h_flex()
                    .gap_1p5()
                    .items_center()
                    .child(IconName::Sparkles)
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .child(i18n::tr("app.title")),
                    ),
            )
            .child(pill.child(pill_label));

        if let Some(badge) = version_badge {
            left = left.child(badge);
        }

        let more_menu = Button::new("hdr-more")
            .ghost()
            .small()
            .icon(IconName::Ellipsis)
            .label(i18n::tr("header.more"))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                let w_api = app_weak.clone();
                let w_cmd = app_weak.clone();
                let w_cmd_full = app_weak.clone();
                let w_save = app_weak.clone();
                let w_load = app_weak.clone();
                let w_dev = app_weak.clone();
                let w_drawer = app_weak.clone();
                let w_theme = app_weak.clone();
                let w_reset = app_weak.clone();

                menu = menu
                    .item(
                        PopupMenuItem::new(i18n::tr("header.copy_api"))
                            .icon(IconName::Globe)
                            .on_click(move |_, window, cx| {
                                if let Some(app) = w_api.upgrade() {
                                    app.update(cx, |a, cx| {
                                        let url = a.effective_endpoint().openai_base_url.clone();
                                        a.copy_to_clipboard(&url, window, cx);
                                    });
                                }
                            }),
                    )
                    .item(
                        PopupMenuItem::new(i18n::tr("header.copy_cmd"))
                            .icon(IconName::Copy)
                            .on_click(move |_, window, cx| {
                                if let Some(app) = w_cmd.upgrade() {
                                    app.update(cx, |a, cx| {
                                        let cmd = a.current_command_preview().to_string();
                                        a.copy_to_clipboard(&cmd, window, cx);
                                    });
                                }
                            }),
                    );

                if has_secrets {
                    menu = menu.item(
                        PopupMenuItem::new(i18n::tr("header.copy_cmd_full"))
                            .icon(IconName::Lock)
                            .on_click(move |_, window, cx| {
                                if let Some(app) = w_cmd_full.upgrade() {
                                    app.update(cx, |a, cx| {
                                        let cmd = a.current_command_full().to_string();
                                        a.copy_to_clipboard(&cmd, window, cx);
                                    });
                                }
                            }),
                    );
                }

                menu.separator()
                    .item(
                        PopupMenuItem::new(i18n::tr("header.save_preset"))
                            .icon(IconName::Save)
                            .on_click(move |_, window, cx| {
                                if let Some(app) = w_save.upgrade() {
                                    app.update(cx, |a, cx| a.open_save_preset_dialog(window, cx));
                                }
                            }),
                    )
                    .item(
                        PopupMenuItem::new(i18n::tr("header.load_preset"))
                            .icon(IconName::FolderOpen)
                            .on_click(move |_, window, cx| {
                                if let Some(app) = w_load.upgrade() {
                                    app.update(cx, |a, cx| a.open_load_preset_dialog(window, cx));
                                }
                            }),
                    )
                    .item(
                        PopupMenuItem::new(i18n::tr("header.devices"))
                            .icon(IconName::Cpu)
                            .on_click(move |_, window, cx| {
                                if let Some(app) = w_dev.upgrade() {
                                    app.update(cx, |a, cx| a.open_devices_dialog(window, cx));
                                }
                            }),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new(i18n::tr("header.toggle_drawer"))
                            .icon(IconName::PanelBottom)
                            .on_click(move |_, _, cx| {
                                if let Some(app) = w_drawer.upgrade() {
                                    app.update(cx, |a, cx| {
                                        a.view.drawer_visible = !a.view.drawer_visible;
                                        cx.notify();
                                    });
                                }
                            }),
                    )
                    .item(
                        PopupMenuItem::new(theme_label.clone())
                            .icon(theme_icon)
                            .on_click(move |_, window, cx| {
                                if let Some(app) = w_theme.upgrade() {
                                    app.update(cx, |a, cx| a.cycle_theme(window, cx));
                                }
                            }),
                    )
                    .item(
                        PopupMenuItem::new(i18n::tr("header.reset_all"))
                            .icon(IconName::RotateCcw)
                            .on_click(move |_, window, cx| {
                                if let Some(app) = w_reset.upgrade() {
                                    app.update(cx, |a, cx| a.reset_all(window, cx));
                                }
                            }),
                    )
            });

        h_flex()
            .w_full()
            .px_4()
            .py_2p5()
            .gap_3()
            .items_center()
            .justify_between()
            .bg(cx.theme().background)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(left)
            .child(
                h_flex()
                    .gap_1p5()
                    .items_center()
                    .child(if !is_active {
                        let start_disabled = self.editor.binary_info.is_none()
                            || self.view.is_probing_binary
                            || self.view.is_starting_launch;
                        Button::new("hdr-start")
                            .primary()
                            .small()
                            .icon(IconName::Play)
                            .label(i18n::tr("header.start"))
                            .disabled(start_disabled)
                            .tooltip(if self.view.is_probing_binary {
                                i18n::tr("header.probing")
                            } else if self.editor.binary_info.is_none() {
                                i18n::tr("header.no_binary")
                            } else {
                                "F5".to_string()
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_server(window, cx);
                            }))
                    } else {
                        Button::new("hdr-stop")
                            .danger()
                            .small()
                            .icon(IconName::Square)
                            .label(i18n::tr("header.stop"))
                            .disabled(is_stopping)
                            .tooltip("Shift+F5")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.stop_server(window, cx);
                            }))
                    })
                    .child(
                        Button::new("hdr-webui")
                            .small()
                            .icon(IconName::ExternalLink)
                            .label(i18n::tr("header.open_webui"))
                            .disabled(!can_open_webui)
                            .on_click(cx.listener(|this, _, _, _| {
                                let url = this.effective_endpoint().web_url.clone();
                                let _ = open::that(&url);
                            })),
                    )
                    .child(
                        Button::new("hdr-locale")
                            .ghost()
                            .small()
                            .icon(IconName::Languages)
                            .label(locale_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_locale(window, cx);
                            })),
                    )
                    .child(more_menu),
            )
    }
}
