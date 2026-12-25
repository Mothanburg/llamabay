//! Compact top Launcher & Model card with binary mode controls, GGUF metadata pills,
//! and one-click sibling `mmproj` pairing.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, Window, div, px};
use llamabay_core::i18n;
use llamabay_core::state::AppState;

use crate::app::LlamaBayApp;
use crate::theme::card_bg;

impl LlamaBayApp {
    pub(crate) fn render_launcher_bar(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mode_label = match self
            .editor
            .app_state
            .launcher
            .subcommand_override
            .as_deref()
        {
            None => i18n::tr("launcher.mode_auto"),
            Some("none") | Some("") => i18n::tr("launcher.mode_standalone"),
            Some("serve") => i18n::tr("launcher.mode_serve"),
            Some("server") => i18n::tr("launcher.mode_server"),
            Some(other) => other.to_string(),
        };

        let mmproj_empty = self.get_param_text("--mmproj").trim().is_empty();
        let suggested_mmproj = if mmproj_empty {
            self.editor.sibling_mmproj.first().cloned()
        } else {
            None
        };

        let recent_models = self.editor.app_state.recent_models.clone();

        let mut card = v_flex()
            .w_full()
            .p_3p5()
            .gap_3()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(card_bg(cx))
            // Row 1: Executable + Mode + Re-probe + Working Dir
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .items_end()
                    .flex_wrap()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(260.0))
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(i18n::tr("launcher.executable")),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .items_center()
                                    .child(div().flex_1().child(Input::new(&self.exec_input)))
                                    .child(
                                        Button::new("btn-browse-exe")
                                            .small()
                                            .icon(IconName::FolderOpen)
                                            .tooltip(i18n::tr("launcher.browse"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.browse_path(
                                                    false,
                                                    i18n::tr("launcher.executable"),
                                                    window,
                                                    cx,
                                                    |app, path, window, cx| {
                                                        app.editor.app_state.launcher.executable =
                                                            path.display().to_string();
                                                        app.editor.binary_info = None;
                                                        app.sync_launcher_inputs(window, cx);
                                                        app.reprobe_binary(window, cx);
                                                    },
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("btn-mode-cycle")
                                            .small()
                                            .label(mode_label)
                                            .tooltip(i18n::tr("launcher.mode"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                let next = match this
                                                    .editor
                                                    .app_state
                                                    .launcher
                                                    .subcommand_override
                                                    .as_deref()
                                                {
                                                    None => Some("serve".to_string()),
                                                    Some("serve") => Some("server".to_string()),
                                                    Some("server") => Some("none".to_string()),
                                                    _ => None,
                                                };
                                                this.editor
                                                    .app_state
                                                    .launcher
                                                    .subcommand_override = next;
                                                this.editor.binary_info = None;
                                                this.reprobe_binary(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("btn-reprobe")
                                            .small()
                                            .icon(IconName::RefreshCw)
                                            .tooltip(i18n::tr("header.reprobe"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.reprobe_binary(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .w(px(260.0))
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(i18n::tr("launcher.working_dir")),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .items_center()
                                    .child(div().flex_1().child(Input::new(&self.workdir_input)))
                                    .child(
                                        Button::new("btn-browse-wd")
                                            .small()
                                            .icon(IconName::FolderOpen)
                                            .tooltip(i18n::tr("launcher.browse"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.browse_path(
                                                    true,
                                                    i18n::tr("launcher.working_dir"),
                                                    window,
                                                    cx,
                                                    |app, path, window, cx| {
                                                        app.editor.app_state.launcher.working_dir =
                                                            path.display().to_string();
                                                        app.sync_launcher_inputs(window, cx);
                                                        app.on_config_edited(window, cx);
                                                        app.schedule_model_inspection(window, cx);
                                                    },
                                                );
                                            })),
                                    ),
                            ),
                    ),
            )
            // Row 2: Model file picker + recent quick pills
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_medium()
                            .text_color(cx.theme().muted_foreground)
                            .child(i18n::tr("launcher.model")),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .child(div().flex_1().child(Input::new(&self.model_input)))
                            .child(
                                Button::new("btn-browse-model")
                                    .small()
                                    .icon(IconName::FolderOpen)
                                    .label(i18n::tr("launcher.browse"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.browse_path(
                                            false,
                                            i18n::tr("launcher.model"),
                                            window,
                                            cx,
                                            |app, path, window, cx| {
                                                let p = path.display().to_string();
                                                AppState::record_recent(
                                                    &mut app.editor.app_state.recent_models,
                                                    &p,
                                                );
                                                app.syncing_inputs = true;
                                                app.model_input.update(cx, |s, cx| {
                                                    s.set_value(p.clone(), window, cx);
                                                });
                                                app.syncing_inputs = false;
                                                app.set_model_path(p, window, cx);
                                            },
                                        );
                                    })),
                            ),
                    ),
            );

        // Optional recent models quick chips (up to 4)
        if !recent_models.is_empty() {
            let mut recent_row = h_flex().gap_1p5().items_center().flex_wrap().child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{}:", i18n::tr("launcher.recent"))),
            );
            for (idx, path_str) in recent_models.iter().take(4).enumerate() {
                let fname = std::path::Path::new(path_str)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(path_str)
                    .to_string();
                let target_path = path_str.clone();
                recent_row = recent_row.child(
                    Button::new(("recent-model", idx))
                        .ghost()
                        .xsmall()
                        .label(fname)
                        .tooltip(path_str.clone())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            AppState::record_recent(
                                &mut this.editor.app_state.recent_models,
                                &target_path,
                            );
                            this.syncing_inputs = true;
                            this.model_input.update(cx, |s, cx| {
                                s.set_value(target_path.clone(), window, cx);
                            });
                            this.syncing_inputs = false;
                            this.set_model_path(target_path.clone(), window, cx);
                        })),
                );
            }
            card = card.child(recent_row);
        }

        // Row 3: GGUF Metadata Strip + sibling mmproj one-click pairing
        if self.editor.gguf_summary.is_some() || suggested_mmproj.is_some() {
            let mut meta_row = h_flex().gap_1p5().items_center().flex_wrap();
            if let Some(summary) = &self.editor.gguf_summary {
                if let Some(arch) = &summary.architecture {
                    meta_row =
                        meta_row.child(Tag::primary().outline().rounded_full().child(arch.clone()));
                }
                if let Some(ft) = &summary.file_type_label {
                    meta_row = meta_row.child(Tag::secondary().rounded_full().child(ft.clone()));
                }
                if let Some(layers) = summary.block_count {
                    meta_row = meta_row.child(Tag::secondary().rounded_full().child(i18n::tr_fmt(
                        "launcher.gguf_layers",
                        &[("count", &layers.to_string())],
                    )));
                }
                if let Some(ctx) = summary.formatted_context() {
                    meta_row = meta_row.child(
                        Tag::secondary()
                            .rounded_full()
                            .child(i18n::tr_fmt("launcher.gguf_ctx", &[("ctx", &ctx)])),
                    );
                }
                if let Some(experts) = summary.expert_count {
                    meta_row = meta_row.child(Tag::info().outline().rounded_full().child(
                        i18n::tr_fmt("launcher.gguf_experts", &[("count", &experts.to_string())]),
                    ));
                }
                if summary.is_mmproj {
                    meta_row = meta_row.child(
                        Tag::info()
                            .rounded_full()
                            .child(i18n::tr("launcher.gguf_vision_proj")),
                    );
                }
                meta_row = meta_row.child(
                    Tag::secondary()
                        .outline()
                        .rounded_full()
                        .child(summary.formatted_size()),
                );
            }

            if let Some(mmproj_path) = suggested_mmproj {
                let mmproj_name = mmproj_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("mmproj.gguf")
                    .to_string();
                let label = i18n::tr_fmt("launcher.detected_mmproj", &[("name", &mmproj_name)]);
                meta_row = meta_row.child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(Tag::success().outline().rounded_full().child(label))
                        .child(
                            Button::new("btn-apply-mmproj")
                                .primary()
                                .xsmall()
                                .label(i18n::tr("launcher.apply_mmproj"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.apply_mmproj_path(&mmproj_path, window, cx);
                                })),
                        ),
                );
            }

            card = card.child(meta_row);
        }

        if let Some(err) = &self.editor.probe_error {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(err.clone()),
            );
        }

        card
    }
}
