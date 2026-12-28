//! Modal dialogs for Presets (with foreign executable confirmation), JSON/Multiline editing,
//! MultiSelect flags, Flag Diff inspection, and async `--list-devices` selection.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::{AppContext as _, Context, ParentElement as _, Styled as _, Window, div, px};
use llamabay_core::binary::{DEFAULT_PROBE_TIMEOUT, DeviceInfo, probe_devices_with_options};
use llamabay_core::catalog::{ParamSpec, ParamValue};
use llamabay_core::i18n;
use llamabay_core::overlay::WidgetKind;
use llamabay_core::state::PresetFile;

use crate::app::LlamaBayApp;
use crate::async_ops::spawn_blocking_thread;

struct DevicesDialogState {
    loading: bool,
    devices: Vec<DeviceInfo>,
    error: Option<String>,
}

impl LlamaBayApp {
    pub(crate) fn open_save_preset_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.editor.state_dir.clone();
        let rx = cx.prompt_for_new_path(&dir, Some("preset.json"));
        let state = self.editor.app_state.clone();
        let catalog = self.editor.catalog.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = match rx.await {
                Ok(Ok(Some(path))) => spawn_blocking_thread(cx.background_executor(), move || {
                    let name = path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    let preset = PresetFile::new(name, state.launcher, &state.params, &catalog);
                    preset
                        .save(&path, &catalog)
                        .map(|_| path)
                        .map_err(|e| e.to_string())
                })
                .await
                .and_then(|r| r),
                Ok(Ok(None)) => return,
                Ok(Err(err)) => Err(err.to_string()),
                Err(err) => Err(err.to_string()),
            };
            let _ = this.update_in(cx, |_, window, cx| {
                let notice = match result {
                    Ok(path) => Notification::success(i18n::tr_fmt(
                        "dialog.preset_saved",
                        &[("path", &path.display().to_string())],
                    )),
                    Err(e) => {
                        Notification::error(i18n::tr_fmt("dialog.preset_error", &[("error", &e)]))
                    }
                };
                window.push_notification(notice, cx);
            });
        })
        .detach();
    }

    pub(crate) fn open_load_preset_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browse_path(
            false,
            i18n::tr("header.load_preset"),
            window,
            cx,
            |_, path, window, cx| {
                cx.spawn_in(window, async move |this, cx| {
                    let file = path.clone();
                    let result = spawn_blocking_thread(cx.background_executor(), move || {
                        PresetFile::load(&file).map_err(|e| e.to_string())
                    })
                    .await
                    .and_then(|r| r);
                    let _ = this.update_in(cx, |app, window, cx| match result {
                        Ok(preset) if app.preset_has_foreign_executable(&preset) => {
                            app.open_foreign_binary_confirm_dialog(path, preset, window, cx)
                        }
                        Ok(preset) => {
                            app.apply_preset(preset, true, window, cx);
                            window.push_notification(
                                Notification::success(i18n::tr_fmt(
                                    "dialog.preset_loaded",
                                    &[("path", &path.display().to_string())],
                                )),
                                cx,
                            );
                        }
                        Err(e) => {
                            window.push_notification(
                                Notification::error(i18n::tr_fmt(
                                    "dialog.preset_error",
                                    &[("error", &e)],
                                )),
                                cx,
                            );
                        }
                    });
                })
                .detach();
            },
        );
    }

    pub(crate) fn confirm_reset(&self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            dialog
                .title(i18n::tr("header.reset_all"))
                .child(i18n::tr("release.confirm_reset"))
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new("reset-cancel")
                                .label(i18n::tr("dialog.cancel"))
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            Button::new("reset-confirm")
                                .danger()
                                .label(i18n::tr("header.reset_all"))
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    if let Some(app) = weak.upgrade() {
                                        app.update(cx, |a, cx| a.reset_all(w, cx));
                                    }
                                }),
                        ),
                )
        });
    }

    pub(crate) fn confirm_close(&self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let remember = Rc::new(std::cell::Cell::new(false));
        window.open_dialog(cx, move |dialog, _, _| {
            let weak = weak.clone();
            let choice = remember.clone();
            let save = remember.clone();
            dialog
                .title(i18n::tr("release.stop_exit"))
                .child(i18n::tr("release.close_notice"))
                .child(
                    Checkbox::new("remember")
                        .label(i18n::tr("release.remember"))
                        .checked(remember.get())
                        .on_change(move |v, _, _| choice.set(*v)),
                )
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new("exit-cancel")
                                .label(i18n::tr("dialog.cancel"))
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            Button::new("exit-confirm")
                                .danger()
                                .label(i18n::tr("release.stop_exit"))
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    if let Some(app) = weak.upgrade() {
                                        app.update(cx, |a, cx| {
                                            a.editor.app_state.skip_close_confirmation = save.get();
                                            a.editor.dirty_save = true;
                                            a.finish_close(w, cx);
                                        });
                                    }
                                }),
                        ),
                )
        });
    }

    pub(crate) fn open_foreign_binary_confirm_dialog(
        &mut self,
        path: PathBuf,
        preset: PresetFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let exe_display = preset.launcher.executable.trim().to_string();
        let body_text = i18n::tr_fmt("dialog.foreign_binary_body", &[("path", &exe_display)]);
        let app_weak = cx.entity().downgrade();

        window.open_dialog(cx, move |dialog, _window, cx| {
            let preset_switch = preset.clone();
            let preset_keep = preset.clone();
            let path_switch = path.display().to_string();
            let path_keep = path.display().to_string();
            let weak_switch = app_weak.clone();
            let weak_keep = app_weak.clone();

            let body = v_flex().w_full().gap_2().child(
                div()
                    .text_sm()
                    .text_color(cx.theme().foreground)
                    .child(body_text.clone()),
            );

            let footer = h_flex()
                .w_full()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("dlg-fb-cancel")
                        .ghost()
                        .small()
                        .label(i18n::tr("dialog.cancel"))
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new("dlg-fb-keep")
                        .small()
                        .label(i18n::tr("dialog.foreign_binary_keep_current"))
                        .on_click(move |_, window, cx| {
                            if let Some(app) = weak_keep.upgrade() {
                                app.update(cx, |a, cx| {
                                    a.apply_preset(preset_keep.clone(), false, window, cx);
                                });
                            }
                            window.push_notification(
                                Notification::success(i18n::tr_fmt(
                                    "dialog.preset_loaded",
                                    &[("path", &path_keep)],
                                )),
                                cx,
                            );
                            window.close_dialog(cx);
                        }),
                )
                .child(
                    Button::new("dlg-fb-switch")
                        .primary()
                        .small()
                        .label(i18n::tr("dialog.foreign_binary_switch"))
                        .on_click(move |_, window, cx| {
                            if let Some(app) = weak_switch.upgrade() {
                                app.update(cx, |a, cx| {
                                    a.apply_preset(preset_switch.clone(), true, window, cx);
                                });
                            }
                            window.push_notification(
                                Notification::success(i18n::tr_fmt(
                                    "dialog.preset_loaded",
                                    &[("path", &path_switch)],
                                )),
                                cx,
                            );
                            window.close_dialog(cx);
                        }),
                );

            dialog
                .title(i18n::tr("dialog.foreign_binary_title"))
                .child(body)
                .footer(footer)
        });
    }

    pub(crate) fn open_text_editor_dialog(
        &mut self,
        spec: ParamSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let flag = spec.canonical_flag.clone();
        let is_json = spec.widget == WidgetKind::Json;
        let title = match spec.curated_title() {
            Some(t) => format!("{t} ({flag})"),
            None => flag.clone(),
        };
        let initial = self.get_param_text(&flag);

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
        let title = match spec.curated_title() {
            Some(t) => format!("{t} ({flag})"),
            None => flag.clone(),
        };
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
        let items = self.editor.flag_diff.unsupported.clone();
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
                                app.update(cx, |a, cx| a.clear_unsupported_flags(window, cx));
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
        let Some(binary) = self.editor.binary_info.clone() else {
            window.push_notification(Notification::warning(i18n::tr("header.no_binary")), cx);
            return;
        };

        self.editor.devices_gen = self.editor.devices_gen.wrapping_add(1);
        let my_gen = self.editor.devices_gen;
        self.view.is_probing_devices = true;

        let dialog_state = cx.new(|_| DevicesDialogState {
            loading: true,
            devices: self.editor.cached_devices.clone(),
            error: None,
        });

        let current_devs: HashSet<String> = self
            .get_param_text("--device")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let selected = Rc::new(RefCell::new(current_devs));
        let app_weak = cx.entity().downgrade();

        let dialog_state_bg = dialog_state.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = spawn_blocking_thread(cx.background_executor(), move || {
                probe_devices_with_options(&binary, DEFAULT_PROBE_TIMEOUT, None)
                    .map_err(|e| e.message)
            })
            .await
            .and_then(|r| r);

            let _ = this.update_in(cx, |app, window, cx| {
                if app.editor.devices_gen != my_gen {
                    return;
                }
                app.view.is_probing_devices = false;
                match res {
                    Ok(devs) => {
                        app.editor.cached_devices = devs.clone();
                        dialog_state_bg.update(cx, |st, cx| {
                            st.loading = false;
                            st.devices = devs;
                            st.error = None;
                            cx.notify();
                        });
                    }
                    Err(err) => {
                        dialog_state_bg.update(cx, |st, cx| {
                            st.loading = false;
                            st.error = Some(err.clone());
                            cx.notify();
                        });
                        window.push_notification(Notification::error(err), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();

        window.open_dialog(cx, move |dialog, _window, cx| {
            let state = dialog_state.read(cx);
            let loading = state.loading;
            let devices = state.devices.clone();
            let error = state.error.clone();

            let mut body = v_flex().w_full().gap_2().max_h(px(320.0));
            if loading {
                body = body.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(i18n::tr("dialog.devices_loading")),
                );
            } else if let Some(err_msg) = error {
                body = body.child(div().text_sm().text_color(cx.theme().danger).child(err_msg));
            } else if devices.is_empty() {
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
                        .disabled(loading || devices.is_empty())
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
                                        .editor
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
