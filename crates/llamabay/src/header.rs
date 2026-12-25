//! Top application header bar with version badge, status pill, lifecycle actions, and global toggles.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, Window, div};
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
        let is_running_or_starting = matches!(
            self.server_state,
            ServerState::Starting | ServerState::Running | ServerState::Stopping
        );
        let is_ready = matches!(self.server_state, ServerState::Running);
        let (pill, pill_label) = status_tag(&self.server_state);

        let version_badge = if let Some(bin) = &self.binary_info {
            let text = if bin.version_short.is_empty() {
                bin.mode.display_badge()
            } else {
                format!("{} · {}", bin.mode.display_badge(), bin.version_short)
            };
            Tag::info().outline().rounded_full().child(text)
        } else {
            Tag::warning()
                .outline()
                .rounded_full()
                .child(i18n::tr("header.no_binary"))
        };

        let locale_label = if self.locale == "zh-CN" {
            "中文"
        } else {
            "EN"
        };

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
            .child(
                h_flex()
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
                    .child(version_badge)
                    .child(pill.child(pill_label)),
            )
            .child(
                h_flex()
                    .gap_1p5()
                    .items_center()
                    .flex_wrap()
                    .child(if !is_running_or_starting {
                        let start_disabled = self.binary_info.is_none();
                        Button::new("hdr-start")
                            .primary()
                            .small()
                            .icon(IconName::Play)
                            .label(i18n::tr("header.start"))
                            .disabled(start_disabled)
                            .tooltip(if start_disabled {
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
                            .tooltip("Shift+F5")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.stop_server(cx);
                            }))
                    })
                    .child(
                        Button::new("hdr-webui")
                            .small()
                            .icon(IconName::ExternalLink)
                            .label(i18n::tr("header.open_webui"))
                            .disabled(!is_ready)
                            .on_click(cx.listener(|this, _, _, _| {
                                let _ = open::that(&this.endpoint.web_url);
                            })),
                    )
                    .child(
                        Button::new("hdr-copy-api")
                            .ghost()
                            .small()
                            .icon(IconName::Globe)
                            .tooltip(i18n::tr("header.copy_api"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let url = this.endpoint.openai_base_url.clone();
                                this.copy_to_clipboard(&url, window, cx);
                            })),
                    )
                    .child(
                        Button::new("hdr-copy-cmd")
                            .ghost()
                            .small()
                            .icon(IconName::Copy)
                            .tooltip(i18n::tr("header.copy_cmd"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let cmd = this.current_command_preview().to_string();
                                this.copy_to_clipboard(&cmd, window, cx);
                            })),
                    )
                    .child(
                        Button::new("hdr-save-preset")
                            .ghost()
                            .small()
                            .icon(IconName::Save)
                            .tooltip(i18n::tr("header.save_preset"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_save_preset_dialog(window, cx);
                            })),
                    )
                    .child(
                        Button::new("hdr-load-preset")
                            .ghost()
                            .small()
                            .icon(IconName::FolderOpen)
                            .tooltip(i18n::tr("header.load_preset"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_load_preset_dialog(window, cx);
                            })),
                    )
                    .child(
                        Button::new("hdr-devices")
                            .ghost()
                            .small()
                            .icon(IconName::Cpu)
                            .tooltip(i18n::tr("header.devices"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_devices_dialog(window, cx);
                            })),
                    )
                    .child(
                        Button::new("hdr-drawer")
                            .ghost()
                            .small()
                            .icon(IconName::Terminal)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.drawer_visible = !this.drawer_visible;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("hdr-theme")
                            .ghost()
                            .small()
                            .icon(self.theme_mode.icon())
                            .tooltip(self.theme_mode.label())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cycle_theme(window, cx);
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
                    ),
            )
    }
}
