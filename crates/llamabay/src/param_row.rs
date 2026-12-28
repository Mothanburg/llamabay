//! Typed parameter row renderer mapping each `ParamSpec` to crisp `gpui-kit` controls.

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div, px,
};
use llamabay_core::catalog::{ParamSpec, ParamValue};
use llamabay_core::i18n;
use llamabay_core::overlay::WidgetKind;

use crate::app::LlamaBayApp;

impl LlamaBayApp {
    pub(crate) fn render_param_row(
        &mut self,
        spec: &ParamSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let flag = spec.canonical_flag.clone();
        let modified = self.is_param_modified(spec);
        let current_val = self.active_values().get(&flag).cloned();

        let has_error = self
            .editor
            .draft_plan
            .validation
            .errors
            .iter()
            .any(|i| i.focus_key.as_deref() == Some(flag.as_str()));
        let show_error = has_error
            && (self.view.has_attempted_launch || self.view.touched_flags.contains(&flag));

        let mut tooltip_parts = vec![spec.display_flags()];
        if let Some(def) = &spec.default_display {
            tooltip_parts.push(i18n::tr_fmt("browser.default_prefix", &[("value", def)]));
        }
        if let Some(env) = &spec.env_var {
            tooltip_parts.push(format!("env: {env}"));
        }
        if !spec.help.is_empty() {
            tooltip_parts.push(spec.help.clone());
        }
        let tooltip_text = tooltip_parts.join("\n");

        let curated_title = spec.curated_title();
        let short_help = if curated_title.is_none() {
            spec.short_help()
        } else {
            None
        };

        let title_color = if show_error {
            cx.theme().danger
        } else {
            cx.theme().foreground
        };

        let mut left_labels = h_flex().gap_1p5().items_center().min_w_0();
        if let Some(title) = curated_title {
            left_labels = left_labels
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_color(title_color)
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground.opacity(0.8))
                        .child(flag.clone()),
                );
        } else {
            left_labels = left_labels.child(
                div()
                    .text_xs()
                    .font_medium()
                    .text_color(title_color)
                    .child(flag.clone()),
            );
        }

        let mut label_row = h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .gap_1p5()
            .child(left_labels);

        let mut right_badges = h_flex().gap_1().items_center();
        if spec.secret {
            right_badges = right_badges.child(
                Button::new(SharedString::from(format!("secret-hint-{flag}")))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Lock)
                    .tooltip(i18n::tr("browser.secret_hint")),
            );
        }
        if !spec.help.is_empty() {
            right_badges = right_badges.child(
                Button::new(SharedString::from(format!("info-tip-{flag}")))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Info)
                    .tooltip(tooltip_text),
            );
        }
        if modified {
            let flag_reset = flag.clone();
            right_badges = right_badges.child(
                Button::new(SharedString::from(format!("reset-row-{flag}")))
                    .ghost()
                    .xsmall()
                    .icon(IconName::RotateCcw)
                    .tooltip(i18n::tr("browser.reset_param"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.reset_param(&flag_reset, window, cx);
                    })),
            );
        }
        label_row = label_row.child(right_badges);

        let control: gpui_kit::AnyElement = match spec.widget {
            WidgetKind::Switch => {
                let checked = current_val
                    .as_ref()
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let flag_cb = flag.clone();
                Switch::new(SharedString::from(format!("sw-{flag}")))
                    .checked(checked)
                    .on_change(cx.listener(move |this, val, window, cx| {
                        let next = if *val {
                            Some(ParamValue::Bool(true))
                        } else {
                            None
                        };
                        this.set_param_value(&flag_cb, next, window, cx);
                    }))
                    .into_any_element()
            }

            WidgetKind::Tristate => {
                let current_tri = current_val.as_ref().and_then(|v| v.as_bool());
                let f0 = flag.clone();
                let f1 = flag.clone();
                let f2 = flag.clone();
                h_flex()
                    .gap_1()
                    .child(tri_btn(
                        format!("tri-def-{flag}"),
                        i18n::tr("browser.tristate_default"),
                        current_tri.is_none(),
                        cx.listener(move |this, _, window, cx| {
                            this.set_param_value(&f0, None, window, cx);
                        }),
                    ))
                    .child(tri_btn(
                        format!("tri-on-{flag}"),
                        i18n::tr("browser.tristate_enable"),
                        current_tri == Some(true),
                        cx.listener(move |this, _, window, cx| {
                            this.set_param_value(&f1, Some(ParamValue::Bool(true)), window, cx);
                        }),
                    ))
                    .child(tri_btn(
                        format!("tri-off-{flag}"),
                        i18n::tr("browser.tristate_disable"),
                        current_tri == Some(false),
                        cx.listener(move |this, _, window, cx| {
                            this.set_param_value(&f2, Some(ParamValue::Bool(false)), window, cx);
                        }),
                    ))
                    .into_any_element()
            }

            WidgetKind::SliderFloat => {
                let slider_state = self.ensure_param_slider(spec, window, cx);
                let display_val = current_val
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| spec.default_display.clone())
                    .unwrap_or_else(|| "-".to_string());
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Slider::new(&slider_state)))
                    .child(Tag::secondary().rounded_full().child(display_val))
                    .into_any_element()
            }

            WidgetKind::Enum if !spec.choices.is_empty() && spec.choices.len() <= 12 => {
                let selected = current_val
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let mut row = h_flex().gap_1().flex_wrap();
                if !self.is_always_emitted(spec) {
                    let f_def = flag.clone();
                    let def_lbl = spec
                        .default_display
                        .as_deref()
                        .map(|d| format!("{} ({d})", i18n::tr("browser.tristate_default")))
                        .unwrap_or_else(|| i18n::tr("browser.tristate_default"));
                    let def_lbl = if flag == "--flash-attn" {
                        i18n::tr("browser.tristate_default")
                    } else {
                        def_lbl
                    };
                    row = row.child(tri_btn(
                        format!("enum-def-{flag}"),
                        def_lbl,
                        selected.is_none(),
                        cx.listener(move |this, _, window, cx| {
                            this.set_param_value(&f_def, None, window, cx);
                        }),
                    ));
                }
                for (i, choice) in spec.choices.iter().enumerate() {
                    let is_sel = selected.as_deref() == Some(choice.as_str());
                    let f_c = flag.clone();
                    let c_val = choice.clone();
                    row = row.child(tri_btn(
                        format!("enum-opt-{flag}-{i}"),
                        choice_label(&flag, choice),
                        is_sel,
                        cx.listener(move |this, _, window, cx| {
                            this.set_param_value(
                                &f_c,
                                Some(ParamValue::Text(c_val.clone())),
                                window,
                                cx,
                            );
                        }),
                    ));
                }
                row.into_any_element()
            }

            WidgetKind::EditableCombo => {
                let input_state = self.ensure_param_input(spec, window, cx);
                let mut col = v_flex().w_full().gap_1().child(Input::new(&input_state));
                if !spec.choices.is_empty() {
                    let mut chips = h_flex().gap_1().flex_wrap();
                    for (i, choice) in spec.choices.iter().take(6).enumerate() {
                        if flag == "--n-gpu-layers" && choice == "99" {
                            continue;
                        }
                        let f_c = flag.clone();
                        let c_val = choice.clone();
                        let inp_ref = input_state.clone();
                        let is_sel =
                            current_val.as_ref().and_then(|v| v.as_str()) == Some(choice.as_str());
                        chips = chips.child(tri_btn(
                            format!("combo-chip-{flag}-{i}"),
                            choice_label(&flag, choice),
                            is_sel,
                            cx.listener(move |this, _, window, cx| {
                                this.syncing_inputs = true;
                                inp_ref.update(cx, |s, cx| {
                                    s.set_value(c_val.clone(), window, cx);
                                });
                                this.syncing_inputs = false;
                                this.set_param_value(
                                    &f_c,
                                    Some(ParamValue::Text(c_val.clone())),
                                    window,
                                    cx,
                                );
                            }),
                        ));
                    }
                    col = col.child(chips);
                }
                col.into_any_element()
            }

            WidgetKind::File | WidgetKind::Directory => {
                let input_state = self.ensure_param_input(spec, window, cx);
                let is_dir = spec.widget == WidgetKind::Directory;
                let f_browse = flag.clone();
                let title_browse = spec.title();
                let inp_ref = input_state.clone();
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&input_state)))
                    .child(
                        Button::new(SharedString::from(format!("browse-param-{flag}")))
                            .small()
                            .icon(IconName::FolderOpen)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let flag_inner = f_browse.clone();
                                let inp_inner = inp_ref.clone();
                                this.browse_path(
                                    is_dir,
                                    title_browse.clone(),
                                    window,
                                    cx,
                                    move |app, path, window, cx| {
                                        let text = path.display().to_string();
                                        app.syncing_inputs = true;
                                        inp_inner.update(cx, |s, cx| {
                                            s.set_value(text.clone(), window, cx);
                                        });
                                        app.syncing_inputs = false;
                                        app.set_param_value(
                                            &flag_inner,
                                            Some(ParamValue::Text(text)),
                                            window,
                                            cx,
                                        );
                                    },
                                );
                            })),
                    )
                    .into_any_element()
            }

            WidgetKind::Password => {
                let input_state = self.ensure_param_input(spec, window, cx);
                Input::new(&input_state).mask_toggle().into_any_element()
            }

            WidgetKind::Json | WidgetKind::Multiline => {
                let preview = current_val
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .map(|s| {
                        let single = s.replace('\n', " ");
                        if single.chars().count() > 48 {
                            format!("{}…", single.chars().take(48).collect::<String>())
                        } else {
                            single
                        }
                    })
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        spec.default_display
                            .as_deref()
                            .map(|d| i18n::tr_fmt("browser.default_prefix", &[("value", d)]))
                            .unwrap_or_else(|| "-".into())
                    });
                let spec_clone = spec.clone();
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(preview),
                    )
                    .child(
                        Button::new(SharedString::from(format!("edit-modal-{flag}")))
                            .small()
                            .icon(IconName::Pencil)
                            .label(i18n::tr("browser.edit"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_text_editor_dialog(spec_clone.clone(), window, cx);
                            })),
                    )
                    .into_any_element()
            }

            WidgetKind::MultiSelect if !spec.choices.is_empty() => {
                let selected = current_val
                    .as_ref()
                    .map(ParamValue::as_list)
                    .unwrap_or_default();
                let summary = if selected.is_empty() {
                    spec.default_display
                        .as_deref()
                        .map(|d| i18n::tr_fmt("browser.default_prefix", &[("value", d)]))
                        .unwrap_or_else(|| "-".into())
                } else {
                    selected.join(", ")
                };
                let spec_clone = spec.clone();
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(if selected.is_empty() {
                                cx.theme().muted_foreground
                            } else {
                                cx.theme().foreground
                            })
                            .child(summary),
                    )
                    .child(
                        Button::new(SharedString::from(format!("multi-modal-{flag}")))
                            .small()
                            .icon(IconName::SlidersHorizontal)
                            .label(i18n::tr("browser.edit"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_multiselect_dialog(spec_clone.clone(), window, cx);
                            })),
                    )
                    .into_any_element()
            }

            // Int, Float, Text, TwoValues, or large Enum fallback
            _ => {
                let input_state = self.ensure_param_input(spec, window, cx);
                Input::new(&input_state).into_any_element()
            }
        };

        let highlight = self.view.target == flag;
        let mut row_card = v_flex()
            .id(SharedString::from(format!("param-{flag}")))
            .anchor_scroll(highlight.then(|| self.target_anchor.clone()))
            .w_full()
            .gap_1()
            .p_2()
            .rounded_md()
            .border(if self.is_quick(spec) && !show_error && !highlight {
                px(0.)
            } else {
                px(1.)
            })
            .border_color(if show_error {
                cx.theme().danger
            } else if highlight {
                cx.theme().primary
            } else if modified {
                cx.theme().primary.opacity(0.35)
            } else {
                cx.theme().border.opacity(0.6)
            })
            .min_w(px(220.0))
            .child(label_row);

        if let Some(summary) = short_help {
            row_card = row_card.child(
                div()
                    .w_full()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(summary),
            );
        }

        row_card = row_card.child(control);
        let validation = &self.editor.draft_plan.validation;
        if let Some(err) = validation
            .errors
            .iter()
            .find(|err| err.focus_key.as_deref() == Some(&flag))
        {
            row_card = row_card.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(err.message.clone()),
            );
        }
        if flag == "--host"
            && let Some(warning) = validation
                .warnings
                .iter()
                .find(|w| w.focus_key.as_deref() == Some("--api-key"))
        {
            row_card = row_card
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().warning)
                        .child(warning.message.clone()),
                )
                .child(
                    Button::new("set-api-key")
                        .small()
                        .label(i18n::tr("release.set_key"))
                        .on_click(cx.listener(|a, _, w, cx| a.locate("--api-key", w, cx))),
                );
        }
        row_card
    }
}

fn tri_btn(
    id: String,
    label: String,
    active: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Button {
    let b = Button::new(SharedString::from(id))
        .xsmall()
        .label(label)
        .on_click(on_click);
    if active { b.primary() } else { b.ghost() }
}

fn choice_label(flag: &str, value: &str) -> String {
    i18n::tr(match (flag, value) {
        ("--flash-attn", "on") => "browser.tristate_enable",
        ("--flash-attn", "off") => "browser.tristate_disable",
        ("--flash-attn" | "--n-gpu-layers", "auto") => "release.auto",
        ("--n-gpu-layers", "all") => "release.all",
        ("--n-gpu-layers", "0") => "release.cpu",
        ("--host", "0.0.0.0") => "release.ipv4",
        ("--host", "::") => "release.ipv6",
        _ => return value.to_string(),
    })
}
