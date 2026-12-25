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
        let is_active = self.runtime.server_state.is_active();
        let is_stopping = matches!(self.runtime.server_state, ServerState::Stopping);
        let can_open_webui = self.runtime.server_state.can_open_webui();
        let (pill, pill_label) = status_tag(&self.runtime.server_state);

        let version_badge = if self.view.is_probing_binary {
            Tag::info()
                .outline()
                .rounded_full()
                .child(i18n::tr("header.probing"))
        } else if let Some(bin) = &self.editor.binary_info {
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

        let locale_label = if self.view.locale == "zh-CN" {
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
                        Button::new("hdr-copy-api")
                            .ghost()
                            .small()
                            .icon(IconName::Globe)
                            .tooltip(i18n::tr("header.copy_api"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let url = this.effective_endpoint().openai_base_url.clone();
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
                                this.view.drawer_visible = !this.view.drawer_visible;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("hdr-theme")
                            .ghost()
                            .small()
                            .icon(self.view.theme_mode.icon())
                            .tooltip(self.view.theme_mode.label())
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
