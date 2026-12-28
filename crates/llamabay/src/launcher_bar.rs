//! First-screen Model Card (single `--model` entry with GGUF metadata & sibling `mmproj` pairing),
//! Onboarding Card when no `llama.cpp` server binary is detected, and compact collapsible
//! Launcher Settings bar.

use gpui_kit::InteractiveElement as _;
use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, Window, div, px};
use llamabay_core::i18n;

use crate::app::LlamaBayApp;
use crate::theme::card_bg;

impl LlamaBayApp {
    pub(crate) fn render_launcher_bar(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.editor.catalog.params.is_empty() {
            return v_flex()
                .w_full()
                .child(self.render_onboarding_card(cx))
                .into_any_element();
        }

        v_flex()
            .w_full()
            .gap_3()
            .child(self.render_model_card(cx))
            .into_any_element()
    }

    fn mode_label(&self) -> String {
        match self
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
        }
    }

    fn render_onboarding_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut card = v_flex()
            .w_full()
            .p_5()
            .gap_3()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(card_bg(cx))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(IconName::Wrench)
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .child(i18n::tr("launcher.onboarding_title")),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(i18n::tr("launcher.onboarding_desc")),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.0))
                            .child(Input::new(&self.exec_input)),
                    )
                    .child(
                        Button::new("btn-onboard-browse-exe")
                            .primary()
                            .small()
                            .icon(IconName::FolderOpen)
                            .label(i18n::tr("launcher.browse"))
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
                        Button::new("btn-onboard-autodetect")
                            .small()
                            .icon(IconName::RefreshCw)
                            .label(i18n::tr("launcher.auto_detect"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.editor.app_state.launcher.executable.clear();
                                this.editor.app_state.launcher.subcommand_override = None;
                                this.editor.binary_info = None;
                                this.sync_launcher_inputs(window, cx);
                                this.start_binary_probe(None, true, window, cx);
                            })),
                    )
                    .child(self.mode_dropdown(cx)),
            );

        if let Some(err) = &self.editor.probe_error {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(err.clone()),
            );
        }

        card.child(self.probe_actions(cx))
            .child(
                Button::new("install")
                    .small()
                    .label(i18n::tr("release.install"))
                    .on_click(cx.listener(|a, _, w, cx| {
                        a.open_url(
                            "https://github.com/ggml-org/llama.cpp/releases".into(),
                            w,
                            cx,
                        )
                    })),
            )
            .id("onboarding")
            .anchor_scroll(
                (self.view.target == "launcher.executable").then(|| self.target_anchor.clone()),
            )
    }

    fn render_model_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let model_empty = self.get_param_text("--model").trim().is_empty();
        let mmproj_empty = self.get_param_text("--mmproj").trim().is_empty();
        let suggested_mmproj = if mmproj_empty {
            self.editor.sibling_mmproj.first().cloned()
        } else {
            None
        };
        let recent_models = self.editor.app_state.recent_models.clone();

        let model_has_error = self
            .editor
            .draft_plan
            .validation
            .errors
            .iter()
            .any(|i| i.focus_key.as_deref() == Some("--model"));
        let show_model_error = model_has_error
            && (self.view.has_attempted_launch || self.view.touched_flags.contains("--model"));

        let mut card = v_flex()
            .w_full()
            .p_3p5()
            .gap_2p5()
            .rounded_lg()
            .border_1()
            .border_color(if show_model_error {
                cx.theme().danger
            } else {
                cx.theme().border
            })
            .bg(card_bg(cx))
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(if show_model_error {
                        cx.theme().danger
                    } else {
                        cx.theme().muted_foreground
                    })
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
            );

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
                let remove = target_path.clone();
                recent_row = recent_row
                    .child(
                        Button::new(("recent-model", idx))
                            .ghost()
                            .xsmall()
                            .label(fname)
                            .tooltip(path_str.clone())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.syncing_inputs = true;
                                this.model_input.update(cx, |s, cx| {
                                    s.set_value(target_path.clone(), window, cx);
                                });
                                this.syncing_inputs = false;
                                this.set_model_path(target_path.clone(), window, cx);
                            })),
                    )
                    .child(
                        Button::new(("remove-model", idx))
                            .ghost()
                            .xsmall()
                            .icon(IconName::X)
                            .tooltip(i18n::tr("release.remove"))
                            .on_click(cx.listener(move |a, _, w, cx| {
                                a.editor.app_state.recent_models.retain(|p| p != &remove);
                                a.schedule_save(w, cx);
                                cx.notify();
                            })),
                    );
            }
            card = card.child(recent_row);
        }

        if self.view.is_inspecting_model {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(i18n::tr("launcher.inspecting_model")),
            );
        } else if self.editor.gguf_summary.is_some() || suggested_mmproj.is_some() {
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
        } else if model_empty && !self.view.has_attempted_launch {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(i18n::tr("launcher.neutral_hint")),
            );
        }

        let report = &self.editor.draft_plan.validation;
        for issue in report
            .errors
            .iter()
            .filter(|_| show_model_error || !model_empty)
            .chain(&report.warnings)
            .filter(|i| i.focus_key.as_deref() == Some("--model"))
        {
            card = card.child(
                div()
                    .text_sm()
                    .text_color(if model_has_error {
                        cx.theme().danger
                    } else {
                        cx.theme().warning
                    })
                    .child(issue.message.clone()),
            );
        }
        card.id("model-card")
            .anchor_scroll((self.view.target == "--model").then(|| self.target_anchor.clone()))
            .on_drop(cx.listener(|app, paths: &gpui_kit::ExternalPaths, w, cx| {
                if let Some(p) = paths.0.iter().find(|p| {
                    p.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"))
                }) {
                    let text = p.display().to_string();
                    app.model_input
                        .update(cx, |s, cx| s.set_value(text.clone(), w, cx));
                    app.set_model_path(text, w, cx);
                }
            }))
    }

    pub(crate) fn render_collapsible_launcher_settings(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let expanded = self.view.launcher_settings_expanded
            || self.editor.probe_error.is_some()
            || self.view.is_probing_binary;
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };

        let workdir_set = !self.editor.app_state.launcher.working_dir.trim().is_empty();

        let mut container = v_flex()
            .id("settings-card")
            .anchor_scroll(
                matches!(
                    self.view.target.as_str(),
                    "launcher.executable" | "launcher.working_dir"
                )
                .then(|| self.target_anchor.clone()),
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
                    .gap_2()
                    .child(
                        Button::new("btn-toggle-launcher-settings")
                            .ghost()
                            .small()
                            .icon(chevron)
                            .label(i18n::tr("launcher.settings_title"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.view.launcher_settings_expanded =
                                    !this.view.launcher_settings_expanded;
                                cx.notify();
                            })),
                    )
                    .child(h_flex().gap_1p5().items_center().child(if workdir_set {
                        Tag::secondary()
                            .rounded_full()
                            .child(self.editor.app_state.launcher.working_dir.clone())
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    })),
            );

        if expanded {
            let mut body = v_flex()
                .w_full()
                .px_3p5()
                .pb_3p5()
                .pt_1()
                .gap_3()
                .border_t_1()
                .border_color(cx.theme().border.opacity(0.6))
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
                                                            app.editor
                                                                .app_state
                                                                .launcher
                                                                .executable =
                                                                path.display().to_string();
                                                            app.editor.binary_info = None;
                                                            app.sync_launcher_inputs(window, cx);
                                                            app.reprobe_binary(window, cx);
                                                        },
                                                    );
                                                })),
                                        )
                                        .child(self.mode_dropdown(cx))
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
                                        .child(
                                            div().flex_1().child(Input::new(&self.workdir_input)),
                                        )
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
                                                            app.editor
                                                                .app_state
                                                                .launcher
                                                                .working_dir =
                                                                path.display().to_string();
                                                            app.sync_launcher_inputs(window, cx);
                                                            app.on_config_edited(window, cx);
                                                            app.schedule_model_inspection(
                                                                window, cx,
                                                            );
                                                        },
                                                    );
                                                })),
                                        ),
                                ),
                        ),
                );

            if let Some(err) = &self.editor.probe_error {
                body = body.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child(err.clone()),
                );
            }

            container = container.child(body.child(self.probe_actions(cx)));
        }

        container
    }

    fn mode_dropdown(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.entity().downgrade();
        let mode = self.editor.app_state.launcher.subcommand_override.clone();
        Button::new("mode-menu")
            .small()
            .label(format!(
                "{} · {}",
                i18n::tr("launcher.mode"),
                self.mode_label()
            ))
            .icon(IconName::ChevronDown)
            .dropdown_menu_with_anchor(gpui_kit::Anchor::TopRight, move |mut menu, _, _| {
                for (sub, key) in [
                    (None, "launcher.mode_auto"),
                    (Some("serve"), "launcher.mode_serve"),
                    (Some("server"), "launcher.mode_server"),
                    (Some("none"), "launcher.mode_standalone"),
                ] {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(i18n::tr(key))
                            .checked(mode.as_deref() == sub)
                            .on_click(move |_, w, cx| {
                                if let Some(app) = weak.upgrade() {
                                    app.update(cx, |a, cx| {
                                        a.editor.app_state.launcher.subcommand_override =
                                            sub.map(String::from);
                                        a.editor.binary_info = None;
                                        a.reprobe_binary(w, cx);
                                    });
                                }
                            }),
                    );
                }
                menu
            })
    }

    fn probe_actions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut row = h_flex().gap_2();
        if self.view.is_probing_binary {
            row = row.child(i18n::tr("header.probing")).child(
                Button::new("cancel-probe")
                    .small()
                    .label(i18n::tr("dialog.cancel"))
                    .on_click(cx.listener(|a, _, _, cx| {
                        a.editor.cancel_active_probe();
                        a.editor.probe_gen += 1;
                        a.view.is_probing_binary = false;
                        cx.notify();
                    })),
            );
        } else if self.editor.probe_error.is_some() {
            row = row.child(
                Button::new("restore-auto")
                    .small()
                    .label(i18n::tr("release.restore"))
                    .on_click(cx.listener(|a, _, w, cx| {
                        a.editor.app_state.launcher.subcommand_override = None;
                        a.start_binary_probe(None, true, w, cx);
                    })),
            );
        }
        row
    }
}
