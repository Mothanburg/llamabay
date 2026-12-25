//! Modal dialogs for Presets, JSON/Multiline editing, MultiSelect flags, Flag Diff inspection,
//! and `--list-devices` selection.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::{AppContext as _, Context, ParentElement as _, Styled as _, Window, div, px};
use llamabay_core::binary::probe_devices;
use llamabay_core::catalog::{ParamSpec, ParamValue};
use llamabay_core::i18n;
use llamabay_core::overlay::WidgetKind;
use llamabay_core::state::PresetFile;

use crate::app::LlamaBayApp;

impl LlamaBayApp {
    pub(crate) fn open_save_preset_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let presets_dir = self.state_dir.join("presets");
        let _ = std::fs::create_dir_all(&presets_dir);
        let rx = cx.prompt_for_new_path(&presets_dir, Some("preset.json"));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update_in(cx, |app, window, cx| {
                    let name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Preset")
                        .to_string();
                    let preset = PresetFile::new(
                        name,
                        app.app_state.launcher.clone(),
                        &app.app_state.params,
                        &app.catalog,
                    );
                    match preset.save(&path, &app.catalog) {
                        Ok(()) => {
                            let p = path.display().to_string();
                            window.push_notification(
                                Notification::success(i18n::tr_fmt(
                                    "dialog.preset_saved",
                                    &[("path", &p)],
                                )),
                                cx,
                            );
                        }
                        Err(err) => {
                            let e = err.to_string();
                            window.push_notification(
                                Notification::error(i18n::tr_fmt(
                                    "dialog.preset_error",
                                    &[("error", &e)],
                                )),
                                cx,
                            );
                        }
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn open_load_preset_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browse_path(
            false,
            i18n::tr("header.load_preset"),
            window,
            cx,
            |app, path, window, cx| match app.apply_preset_from_path(&path, window, cx) {
                Ok(()) => {
                    let p = path.display().to_string();
                    window.push_notification(
                        Notification::success(i18n::tr_fmt(
                            "dialog.preset_loaded",
                            &[("path", &p)],
                        )),
                        cx,
                    );
                }
                Err(err) => {
                    window.push_notification(
                        Notification::error(i18n::tr_fmt(
                            "dialog.preset_error",
                            &[("error", &err)],
                        )),
                        cx,
                    );
                }
            },
        );
    }

    pub(crate) fn open_text_editor_dialog(
        &mut self,
        spec: ParamSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let flag = spec.canonical_flag.clone();
        let is_json = spec.widget == WidgetKind::Json;
        let title = format!("{} ({})", spec.title(), flag);
        let initial = self.get_param_text(&flag);

        // Create persistent TextareaState BEFORE opening dialog (per gpui-kit WindowExt contract).
        let textarea_state = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx);
            if !initial.is_empty() {
                s.set_value(initial, window, cx);
            }
            s
        });
        let app_weak = cx.entity().downgrade();

        window.open_dialog(cx, move |dialog, _window, cx| {
            let current_text = textarea_state.read(cx).value().to_string();
            let json_status: Option<Result<(), String>> =
                if is_json && !current_text.trim().is_empty() {
                    Some(
                        serde_json::from_str::<serde_json::Value>(&current_text)
                            .map(|_| ())
                            .map_err(|e| e.to_string()),
                    )
                } else {
                    None
                };

            let mut body = v_flex()
                .w_full()
                .gap_2p5()
                .child(Textarea::new(&textarea_state).h(px(240.0)));

            if let Some(status) = json_status {
                let badge = match status {
                    Ok(()) => Tag::success()
                        .rounded_full()
                        .child(i18n::tr("dialog.json_valid")),
                    Err(err) => Tag::danger()
                        .rounded_full()
                        .child(i18n::tr_fmt("dialog.json_invalid", &[("error", &err)])),
                };
                body = body.child(badge);
            }

            let ta_fmt = textarea_state.clone();
            let ta_apply = textarea_state.clone();
            let flag_apply = flag.clone();
            let weak_apply = app_weak.clone();

            let mut footer = h_flex().w_full().justify_between().items_center().gap_2();
            if is_json {
                footer = footer.child(
                    Button::new("dlg-json-fmt")
                        .small()
                        .label(i18n::tr("dialog.format_json"))
                        .on_click(move |_, window, cx| {
                            let raw = ta_fmt.read(cx).value().to_string();
                            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw)
                                && let Ok(pretty) = serde_json::to_string_pretty(&parsed)
                            {
                                ta_fmt.update(cx, |s, cx| s.set_value(pretty, window, cx));
                            }
                        }),
                );
            } else {
                footer = footer.child(div());
            }

            footer = footer.child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("dlg-text-cancel")
                            .small()
                            .label(i18n::tr("dialog.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("dlg-text-apply")
                            .primary()
                            .small()
                            .label(i18n::tr("dialog.apply"))
                            .on_click(move |_, window, cx| {
                                let text = ta_apply.read(cx).value().to_string();
                                let val = if text.trim().is_empty() {
                                    None
                                } else {
                                    Some(ParamValue::Text(text))
                                };
                                if let Some(app) = weak_apply.upgrade() {
                                    app.update(cx, |a, cx| {
                                        a.set_param_value(&flag_apply, val, window, cx);
                                    });
                                }
                                window.close_dialog(cx);
                            }),
                    ),
            );

            dialog.title(title.clone()).child(body).footer(footer)
        });
    }

    pub(crate) fn open_multiselect_dialog(
        &mut self,
        spec: ParamSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let flag = spec.canonical_flag.clone();
        let title = format!("{} ({})", spec.title(), flag);
        let choices = spec.choices.clone();
        let current: HashSet<String> = self
            .active_values()
            .get(&flag)
            .map(ParamValue::as_list)
            .unwrap_or_default()
            .into_iter()
            .collect();

        let selected = Rc::new(RefCell::new(current));
        let app_weak = cx.entity().downgrade();

        window.open_dialog(cx, move |dialog, _window, cx| {
            let mut list = v_flex().w_full().gap_1p5().max_h(px(320.0));
            if choices.is_empty() {
                list = list.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(i18n::tr("dialog.devices_empty")),
                );
            }
            for (idx, choice) in choices.iter().enumerate() {
                let checked = selected.borrow().contains(choice);
                let sel_ref = selected.clone();
                let c_name = choice.clone();
                list = list.child(
                    Checkbox::new(("ms-opt", idx))
                        .label(choice.clone())
                        .checked(checked)
                        .on_change(move |val, _, _| {
                            let mut set = sel_ref.borrow_mut();
                            if *val {
                                set.insert(c_name.clone());
                            } else {
                                set.remove(&c_name);
                            }
                        }),
                );
            }

            let sel_apply = selected.clone();
            let choices_order = choices.clone();
            let flag_apply = flag.clone();
            let weak_apply = app_weak.clone();

            let footer = h_flex()
                .w_full()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("dlg-ms-cancel")
                        .small()
                        .label(i18n::tr("dialog.cancel"))
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new("dlg-ms-apply")
                        .primary()
                        .small()
                        .label(i18n::tr("dialog.apply"))
                        .on_click(move |_, window, cx| {
                            let set = sel_apply.borrow();
                            let ordered: Vec<String> = choices_order
                                .iter()
                                .filter(|c| set.contains(*c))
                                .cloned()
                                .collect();
                            let val = if ordered.is_empty() {
                                None
                            } else {
                                Some(ParamValue::List(ordered))
                            };
                            if let Some(app) = weak_apply.upgrade() {
                                app.update(cx, |a, cx| {
                                    a.set_param_value(&flag_apply, val, window, cx);
                                });
                            }
                            window.close_dialog(cx);
                        }),
                );

            dialog.title(title.clone()).child(list).footer(footer)
        });
    }

    pub(crate) fn open_flag_diff_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.flag_diff.unsupported.clone();
        let app_weak = cx.entity().downgrade();

        window.open_dialog(cx, move |dialog, _window, cx| {
            let mut list = v_flex().w_full().gap_2().max_h(px(320.0));
            for (flag, val) in &items {
                let val_str = match val {
                    ParamValue::Bool(b) => b.to_string(),
                    ParamValue::List(l) => l.join(", "),
                    ParamValue::Text(s) => s.clone(),
                };
                list = list.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(div().text_xs().font_semibold().child(flag.clone()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(val_str),
                        ),
                );
            }

            let weak_move = app_weak.clone();
            let weak_clear = app_weak.clone();
            let footer = h_flex()
                .w_full()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("dlg-diff-move")
                        .small()
                        .label(i18n::tr("browser.flag_diff_move_extra"))
                        .on_click(move |_, window, cx| {
                            if let Some(app) = weak_move.upgrade() {
                                app.update(cx, |a, cx| a.move_unsupported_to_extra(window, cx));
                            }
                            window.close_dialog(cx);
                        }),
                )
                .child(
                    Button::new("dlg-diff-clear")
                        .danger()
                        .small()
                        .label(i18n::tr("browser.flag_diff_remove"))
                        .on_click(move |_, window, cx| {
                            if let Some(app) = weak_clear.upgrade() {
                                app.update(cx, |a, cx| a.clear_unsupported_flags(cx));
                            }
                            window.close_dialog(cx);
                        }),
                )
                .child(
                    Button::new("dlg-diff-close")
                        .ghost()
                        .small()
                        .label(i18n::tr("dialog.close"))
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                );

            dialog
                .title(i18n::tr("dialog.flag_diff_dialog_title"))
                .child(list)
                .footer(footer)
        });
    }

    pub(crate) fn open_devices_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(binary) = self.binary_info.clone() else {
            window.push_notification(Notification::warning(i18n::tr("header.no_binary")), cx);
            return;
        };

        let devices = match probe_devices(&binary) {
            Ok(d) => {
                self.cached_devices = d.clone();
                d
            }
            Err(err) => {
                window.push_notification(Notification::error(err.message), cx);
                return;
            }
        };

        let current_devs: HashSet<String> = self
            .get_param_text("--device")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let selected = Rc::new(RefCell::new(current_devs));
        let app_weak = cx.entity().downgrade();

        window.open_dialog(cx, move |dialog, _window, cx| {
            let mut body = v_flex().w_full().gap_2().max_h(px(320.0));
            if devices.is_empty() {
                body = body.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(i18n::tr("dialog.devices_empty")),
                );
            } else {
                for (idx, dev) in devices.iter().enumerate() {
                    let checked = selected.borrow().contains(&dev.id);
                    let sel_ref = selected.clone();
                    let dev_id = dev.id.clone();
                    body = body.child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .items_center()
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(
                                Checkbox::new(("dev-chk", idx))
                                    .label(format!("{}: {}", dev.id, dev.description))
                                    .checked(checked)
                                    .on_change(move |val, _, _| {
                                        let mut set = sel_ref.borrow_mut();
                                        if *val {
                                            set.insert(dev_id.clone());
                                        } else {
                                            set.remove(&dev_id);
                                        }
                                    }),
                            ),
                    );
                }
            }

            let sel_apply = selected.clone();
            let dev_order: Vec<String> = devices.iter().map(|d| d.id.clone()).collect();
            let weak_apply = app_weak.clone();

            let footer = h_flex()
                .w_full()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("dlg-dev-close")
                        .small()
                        .label(i18n::tr("dialog.close"))
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new("dlg-dev-apply")
                        .primary()
                        .small()
                        .label(i18n::tr("dialog.devices_apply"))
                        .on_click(move |_, window, cx| {
                            let set = sel_apply.borrow();
                            let picked: Vec<String> = dev_order
                                .iter()
                                .filter(|id| set.contains(*id))
                                .cloned()
                                .collect();
                            let val = if picked.is_empty() {
                                None
                            } else {
                                Some(ParamValue::Text(picked.join(",")))
                            };
                            if let Some(app) = weak_apply.upgrade() {
                                app.update(cx, |a, cx| {
                                    let flag = a
                                        .catalog
                                        .resolve_flag("--device")
                                        .unwrap_or("--device")
                                        .to_string();
                                    a.set_param_value(&flag, val.clone(), window, cx);
                                    if let Some(inp) = a.param_inputs.get(&flag).cloned() {
                                        let txt = val
                                            .as_ref()
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("")
                                            .to_string();
                                        a.syncing_inputs = true;
                                        inp.update(cx, |s, cx| s.set_value(txt, window, cx));
                                        a.syncing_inputs = false;
                                    }
                                });
                            }
                            window.close_dialog(cx);
                        }),
                );

            dialog
                .title(i18n::tr("dialog.devices_title"))
                .child(body)
                .footer(footer)
        });
    }
}
