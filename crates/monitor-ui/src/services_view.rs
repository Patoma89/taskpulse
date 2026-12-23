use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::ServiceStartMode;

use crate::palette::{UiPalette, card_shadow, tabular_nums};
use crate::{
    MonitorView, ResizableCol, ServiceContextMenu, ServiceSortColumn, render_sortable_col_header,
};

impl MonitorView {
    pub(crate) fn render_services(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.filtered_services.len();
        let running_count = self.services.iter().filter(|s| s.is_running).count();
        let total_count = self.services.len();
        let w_display = px(self.col_widths.svc_display);
        let w_name = px(self.col_widths.svc_name);
        let w_pid = px(self.col_widths.svc_pid);
        let w_state = px(self.col_widths.svc_state);
        let w_start = px(self.col_widths.svc_start);

        v_flex()
            .size_full()
            .when_some(self.editing_service_note.as_ref(), |this, svc_name| {
                this.child(
                    h_flex()
                        .w_full()
                        .px_3p5()
                        .py_2()
                        .bg(p.surface_elevated)
                        .border_b_1()
                        .border_color(p.accent.alpha(0.45))
                        .items_center()
                        .gap_2p5()
                        .child(Icon::new(IconName::StickyNote).size(px(14.)).text_color(p.accent))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(format!("Nota para '{svc_name}':")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.service_note_input)),
                        )
                        .child(
                            Button::new("svc-note-save")
                                .xsmall()
                                .primary()
                                .label("Guardar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_service_note(cx);
                                })),
                        )
                        .child(
                            Button::new("svc-note-clear")
                                .xsmall()
                                .ghost()
                                .label("Borrar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clear_service_note(cx);
                                })),
                        )
                        .child(
                            Button::new("svc-note-cancel")
                                .xsmall()
                                .ghost()
                                .icon(Icon::new(IconName::X))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cancel_service_note(cx);
                                })),
                        ),
                )
            })
            .when_some(self.service_feedback.as_ref(), |this, (ok, msg)| {
                let tone = if *ok { p.success } else { p.danger };
                this.child(
                    h_flex()
                        .w_full()
                        .px_3p5()
                        .py_1p5()
                        .bg(tone.alpha(0.10))
                        .border_b_1()
                        .border_color(tone.alpha(0.35))
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .text_color(tone)
                        .child(msg.clone())
                        .child(
                            Button::new("btn-dismiss-svc-fb")
                                .xsmall()
                                .ghost()
                                .icon(Icon::new(IconName::X))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.service_feedback = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .h(px(36.))
                    .pl_3p5()
                    .pr_4()
                    .gap_3()
                    .flex_shrink_0()
                    .bg(p.card_bg)
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_secondary)
                    .child(
                        div()
                            .relative()
                            .w(w_display)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "svc-sort-display",
                                    "Servicio",
                                    self.service_sort_by == ServiceSortColumn::DisplayName,
                                    self.service_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_service_sort(ServiceSortColumn::DisplayName, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "svc-rsz-display",
                                ResizableCol::SvcDisplay,
                                false,
                                p,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .w(w_name)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "svc-sort-name",
                                    "Nombre",
                                    self.service_sort_by == ServiceSortColumn::Name,
                                    self.service_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_service_sort(ServiceSortColumn::Name, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "svc-rsz-name",
                                ResizableCol::SvcName,
                                false,
                                p,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .w(w_pid)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "svc-sort-pid",
                                    "PID",
                                    self.service_sort_by == ServiceSortColumn::Pid,
                                    self.service_sort_order,
                                    true,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_service_sort(ServiceSortColumn::Pid, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "svc-rsz-pid",
                                ResizableCol::SvcPid,
                                false,
                                p,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .w(w_state)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "svc-sort-state",
                                    "Estado",
                                    self.service_sort_by == ServiceSortColumn::State,
                                    self.service_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .pl_2()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_service_sort(ServiceSortColumn::State, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "svc-rsz-state",
                                ResizableCol::SvcState,
                                false,
                                p,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .w(w_start)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "svc-sort-start",
                                    "Tipo de inicio",
                                    self.service_sort_by == ServiceSortColumn::StartType,
                                    self.service_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_service_sort(ServiceSortColumn::StartType, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "svc-rsz-start",
                                ResizableCol::SvcStart,
                                false,
                                p,
                                cx,
                            )),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .items_center()
                            .justify_between()
                            .child(
                                render_sortable_col_header(
                                    "svc-sort-desc",
                                    "Descripción",
                                    self.service_sort_by == ServiceSortColumn::Description,
                                    self.service_sort_order,
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_service_sort(ServiceSortColumn::Description, cx);
                                })),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::NORMAL)
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .child(format!("{running_count} de {total_count} ejecutándose")),
                            ),
                    ),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .when(count == 0, |wrap| {
                        let has_filter = !self.global_query.trim().is_empty();
                        let cta = if has_filter {
                            Some(
                                Button::new("btn-clear-svc-filters")
                                    .small()
                                    .ghost()
                                    .cursor_pointer()
                                    .icon(Icon::new(IconName::X))
                                    .label("Limpiar búsqueda")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.global_query.clear();
                                        this.global_search_input
                                            .update(cx, |st, cx| st.set_value("", window, cx));
                                        this.rebuild_all_filters();
                                        cx.notify();
                                    }))
                                    .into_any_element(),
                            )
                        } else {
                            None
                        };
                        wrap.child(crate::palette::render_empty_state(
                            IconName::Settings,
                            if has_filter {
                                "Sin servicios coincidentes"
                            } else {
                                "Sin servicios disponibles"
                            },
                            if has_filter {
                                "Prueba con otro término de búsqueda o limpia el filtro global."
                            } else {
                                "No se pudieron enumerar servicios del administrador SCM de Windows."
                            },
                            p,
                            cta,
                        ))
                    })
                    .when(count > 0, |wrap| {
                        wrap.child(
                            uniform_list(
                                "services-list",
                                count,
                                cx.processor(move |this, range: Range<usize>, _window, cx| {
                                    let p = this.palette();
                                    let row_h = if this.settings.compact_density {
                                        px(26.)
                                    } else {
                                        px(30.)
                                    };

                                range
                                    .map(|idx| {
                                        let svc = &this.filtered_services[idx];
                                        let svc_name = svc.name.clone();
                                        let svc_key = svc.name.to_ascii_lowercase();
                                        let is_pinned = this.settings.pinned_services.contains(&svc_key);
                                        let note = this.settings.service_notes.get(&svc_key).cloned();
                                        let is_selected =
                                            this.selected_service.as_deref() == Some(&svc.name);
                                        let row_bg = if is_selected {
                                            p.surface_selected
                                        } else {
                                            gpui_kit::transparent_black()
                                        };
                                        let dot_color = if svc.is_running {
                                            p.success
                                        } else {
                                            p.text_muted
                                        };
                                        let start_color = match svc.start_type.as_str() {
                                            "Deshabilitado" => p.warning,
                                            "Automático" | "Automático (inicio retrasado)" => {
                                                p.text_primary
                                            }
                                            _ => p.text_secondary,
                                        };

                                        let menu_svc_name = svc.name.clone();
                                        let menu_display_name = svc.display_name.clone();
                                        let menu_pid = svc.pid;
                                        let menu_running = svc.is_running;
                                        let menu_start_type = svc.start_type.clone();
                                        let menu_binary = svc.binary_path.clone();

                                        let desc_text = match (note.as_deref(), svc.description.is_empty()) {
                                            (Some(n), true) => format!("Nota: {n}"),
                                            (Some(n), false) => format!("[{n}] · {}", svc.description),
                                            (None, _) => svc.description.clone(),
                                        };

                                        h_flex()
                                            .id(("svc-row", idx))
                                            .relative()
                                            .w_full()
                                            .h(row_h)
                                            .pl_3p5()
                                            .pr_4()
                                            .gap_3()
                                            .bg(row_bg)
                                            .hover(move |s| {
                                                s.bg(if is_selected {
                                                    p.surface_selected
                                                } else {
                                                    p.surface_hover
                                                })
                                            })
                                            .items_center()
                                            .cursor_pointer()
                                            .text_xs()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.select_service(svc_name.clone(), cx);
                                            }))
                                            .on_mouse_down(
                                                MouseButton::Right,
                                                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                                    cx.stop_propagation();
                                                    this.select_service(menu_svc_name.clone(), cx);
                                                    this.open_service_context_menu(
                                                        ServiceContextMenu {
                                                            position: ev.position,
                                                            service_name: menu_svc_name.clone(),
                                                            display_name: menu_display_name.clone(),
                                                            pid: menu_pid,
                                                            is_running: menu_running,
                                                            start_type: menu_start_type.clone(),
                                                            binary_path: menu_binary.clone(),
                                                            show_copy_submenu: false,
                                                            confirm_delete: false,
                                                        },
                                                        cx,
                                                    );
                                                }),
                                            )
                                            .when(is_selected, |el| {
                                                el.child(
                                                    div()
                                                        .absolute()
                                                        .left_0()
                                                        .top(px(4.))
                                                        .bottom(px(4.))
                                                        .w(px(3.))
                                                        .rounded_r(px(2.))
                                                        .bg(p.accent),
                                                )
                                            })
                                            .child(
                                                h_flex()
                                                    .w(w_display)
                                                    .flex_shrink_0()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .overflow_hidden()
                                                    .when(is_pinned, |r| {
                                                        r.child(
                                                            Icon::new(IconName::Pin)
                                                                .size(px(11.))
                                                                .text_color(p.accent),
                                                        )
                                                    })
                                                    .when(note.is_some(), |r| {
                                                        r.child(
                                                            Icon::new(IconName::StickyNote)
                                                                .size(px(11.))
                                                                .text_color(p.warning),
                                                        )
                                                    })
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(p.text_primary)
                                                            .child(svc.display_name.clone()),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .w(w_name)
                                                    .flex_shrink_0()
                                                    .truncate()
                                                    .text_color(p.text_muted)
                                                    .child(svc.name.clone()),
                                            )
                                            .child(
                                                h_flex()
                                                    .w(w_pid)
                                                    .flex_shrink_0()
                                                    .justify_end()
                                                    .font_features(tabular_nums())
                                                    .text_color(p.text_muted)
                                                    .child(
                                                        svc.pid
                                                            .map(|pid| pid.to_string())
                                                            .unwrap_or_default(),
                                                    ),
                                            )
                                            .child(
                                                h_flex()
                                                    .w(w_state)
                                                    .flex_shrink_0()
                                                    .pl_2()
                                                    .gap_1p5()
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .size(px(5.5))
                                                            .flex_shrink_0()
                                                            .rounded_full()
                                                            .bg(dot_color),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_color(if svc.is_running {
                                                                p.text_primary
                                                            } else {
                                                                p.text_secondary
                                                            })
                                                            .truncate()
                                                            .child(svc.state.clone()),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .w(w_start)
                                                    .flex_shrink_0()
                                                    .text_color(start_color)
                                                    .truncate()
                                                    .child(svc.start_type.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_color(p.text_muted)
                                                    .child(desc_text),
                                            )
                                    })
                                    .collect()
                            }),
                        )
                        .track_scroll(&self.service_list_scroll)
                        .size_full(),
                    )
                    .child(Scrollbar::vertical(&self.service_list_scroll))
                    }),
            )
    }

    pub(crate) fn render_service_context_menu_overlay(
        &self,
        menu: &ServiceContextMenu,
        viewport: Size<Pixels>,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let menu_w = 278.0_f32;
        let est_h = 468.0_f32 + if menu.show_copy_submenu { 112.0 } else { 0.0 };
        let vp_w = f32::from(viewport.width).max(360.0);
        let vp_h = f32::from(viewport.height).max(480.0);
        let x = f32::from(menu.position.x).clamp(8.0, (vp_w - menu_w - 8.0).max(8.0));
        let y = f32::from(menu.position.y).clamp(8.0, (vp_h - est_h - 8.0).max(8.0));

        let svc_name = menu.service_name.clone();
        let svc_key = svc_name.to_ascii_lowercase();
        let is_pinned = self.settings.pinned_services.contains(&svc_key);
        let has_note = self.settings.service_notes.contains_key(&svc_key);
        let can_start = !menu.is_running;
        let can_stop = menu.is_running;
        let has_pid = menu.pid.is_some();
        let has_bin = menu.binary_path.is_some();

        div()
            .id("svc-ctx-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_service_context_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.close_service_context_menu(cx);
                }),
            )
            .child(
                v_flex()
                    .id("svc-ctx-card")
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(menu_w))
                    .p_1()
                    .rounded(px(8.))
                    .bg(p.surface_elevated)
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow(card_shadow(p.is_dark))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child({
                        let name = svc_name.clone();
                        let row = svc_ctx_row(
                            "sctx-start",
                            Some(IconName::Play),
                            "Iniciar".to_string(),
                            false,
                            false,
                            None,
                            can_start,
                            p,
                        );
                        if can_start {
                            row.on_click(cx.listener(move |this, _, _, cx| {
                                this.control_named_service(name.clone(), "start", cx);
                            }))
                        } else {
                            row
                        }
                    })
                    .child({
                        let name = svc_name.clone();
                        let row = svc_ctx_row(
                            "sctx-stop",
                            Some(IconName::Square),
                            "Detener".to_string(),
                            false,
                            false,
                            None,
                            can_stop,
                            p,
                        );
                        if can_stop {
                            row.on_click(cx.listener(move |this, _, _, cx| {
                                this.control_named_service(name.clone(), "stop", cx);
                            }))
                        } else {
                            row
                        }
                    })
                    .child({
                        let name = svc_name.clone();
                        let row = svc_ctx_row(
                            "sctx-restart",
                            Some(IconName::RotateCw),
                            "Reiniciar".to_string(),
                            false,
                            false,
                            None,
                            can_stop,
                            p,
                        );
                        if can_stop {
                            row.on_click(cx.listener(move |this, _, _, cx| {
                                this.control_named_service(name.clone(), "restart", cx);
                            }))
                        } else {
                            row
                        }
                    })
                    .child(svc_ctx_divider(p))
                    .child({
                        let name = svc_name.clone();
                        svc_ctx_row(
                            "sctx-auto",
                            None,
                            "Tipo de inicio: Automático".to_string(),
                            false,
                            menu.start_type == "Automático",
                            None,
                            true,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_service_start_mode(
                                name.clone(),
                                ServiceStartMode::Automatic,
                                cx,
                            );
                        }))
                    })
                    .child({
                        let name = svc_name.clone();
                        svc_ctx_row(
                            "sctx-auto-delay",
                            None,
                            "Tipo de inicio: Automático (inicio retrasado)".to_string(),
                            false,
                            menu.start_type == "Automático (inicio retrasado)",
                            None,
                            true,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_service_start_mode(
                                name.clone(),
                                ServiceStartMode::AutomaticDelayed,
                                cx,
                            );
                        }))
                    })
                    .child({
                        let name = svc_name.clone();
                        svc_ctx_row(
                            "sctx-manual",
                            None,
                            "Tipo de inicio: Manual".to_string(),
                            false,
                            menu.start_type == "Manual",
                            None,
                            true,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_service_start_mode(
                                name.clone(),
                                ServiceStartMode::Manual,
                                cx,
                            );
                        }))
                    })
                    .child({
                        let name = svc_name.clone();
                        svc_ctx_row(
                            "sctx-disabled",
                            None,
                            "Tipo de inicio: Deshabilitado".to_string(),
                            false,
                            menu.start_type == "Deshabilitado",
                            None,
                            true,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_service_start_mode(
                                name.clone(),
                                ServiceStartMode::Disabled,
                                cx,
                            );
                        }))
                    })
                    .child(svc_ctx_divider(p))
                    .child({
                        let pid_opt = menu.pid;
                        let row = svc_ctx_row(
                            "sctx-goto-proc",
                            Some(IconName::ArrowRight),
                            "Ir al proceso".to_string(),
                            false,
                            false,
                            None,
                            has_pid,
                            p,
                        );
                        if let Some(pid) = pid_opt {
                            row.on_click(cx.listener(move |this, _, _, cx| {
                                this.service_context_menu = None;
                                this.jump_to_process_details(pid, cx);
                            }))
                        } else {
                            row
                        }
                    })
                    .child({
                        let bin_opt = menu.binary_path.clone();
                        let row = svc_ctx_row(
                            "sctx-open-loc",
                            Some(IconName::FolderOpen),
                            "Abrir ubicación del archivo".to_string(),
                            false,
                            false,
                            None,
                            has_bin,
                            p,
                        );
                        if let Some(bin) = bin_opt {
                            row.on_click(cx.listener(move |this, _, _, cx| {
                                this.service_context_menu = None;
                                if let Err(err) = monitor_core::reveal_in_explorer(&bin) {
                                    this.service_feedback = Some((false, err.to_string()));
                                }
                                cx.notify();
                            }))
                        } else {
                            row
                        }
                    })
                    .child(
                        svc_ctx_row(
                            "sctx-copy-toggle",
                            Some(IconName::Copy),
                            "Copiar".to_string(),
                            false,
                            false,
                            Some(if menu.show_copy_submenu {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            }),
                            true,
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(m) = this.service_context_menu.as_mut() {
                                m.show_copy_submenu = !m.show_copy_submenu;
                            }
                            cx.notify();
                        })),
                    )
                    .when(menu.show_copy_submenu, |card| {
                        let copy_disp = menu.display_name.clone();
                        let copy_key = menu.service_name.clone();
                        let copy_bin = menu.binary_path.clone();
                        let copy_pid = menu.pid;
                        card.child(
                            v_flex()
                                .w_full()
                                .pl_6()
                                .pr_1()
                                .py_0p5()
                                .bg(p.canvas_bg.alpha(0.42))
                                .child(
                                    div()
                                        .id("sctx-copy-disp")
                                        .w_full()
                                        .px_2p5()
                                        .py_1()
                                        .rounded(px(4.))
                                        .hover(move |s| s.bg(p.surface_hover))
                                        .cursor_pointer()
                                        .text_xs()
                                        .text_color(p.text_primary)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.service_context_menu = None;
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_disp.clone(),
                                            ));
                                            this.service_feedback =
                                                Some((true, "Nombre visible copiado.".to_string()));
                                            cx.notify();
                                        }))
                                        .child("Copiar nombre visible"),
                                )
                                .child(
                                    div()
                                        .id("sctx-copy-key")
                                        .w_full()
                                        .px_2p5()
                                        .py_1()
                                        .rounded(px(4.))
                                        .hover(move |s| s.bg(p.surface_hover))
                                        .cursor_pointer()
                                        .text_xs()
                                        .text_color(p.text_primary)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.service_context_menu = None;
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_key.clone(),
                                            ));
                                            this.service_feedback = Some((
                                                true,
                                                "Nombre de servicio copiado.".to_string(),
                                            ));
                                            cx.notify();
                                        }))
                                        .child("Copiar nombre de servicio"),
                                )
                                .when_some(copy_bin, |sub, bin| {
                                    sub.child(
                                        div()
                                            .id("sctx-copy-bin")
                                            .w_full()
                                            .px_2p5()
                                            .py_1()
                                            .rounded(px(4.))
                                            .hover(move |s| s.bg(p.surface_hover))
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(p.text_primary)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.service_context_menu = None;
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    bin.clone(),
                                                ));
                                                this.service_feedback = Some((
                                                    true,
                                                    "Ruta del binario copiada.".to_string(),
                                                ));
                                                cx.notify();
                                            }))
                                            .child("Copiar ruta del ejecutable"),
                                    )
                                })
                                .when_some(copy_pid, |sub, pid| {
                                    sub.child(
                                        div()
                                            .id("sctx-copy-pid")
                                            .w_full()
                                            .px_2p5()
                                            .py_1()
                                            .rounded(px(4.))
                                            .hover(move |s| s.bg(p.surface_hover))
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(p.text_primary)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.service_context_menu = None;
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    pid.to_string(),
                                                ));
                                                this.service_feedback = Some((
                                                    true,
                                                    format!("PID {pid} copiado."),
                                                ));
                                                cx.notify();
                                            }))
                                            .child("Copiar PID"),
                                    )
                                }),
                        )
                    })
                    .child(svc_ctx_divider(p))
                    .child({
                        let name = svc_name.clone();
                        let confirming = menu.confirm_delete;
                        svc_ctx_row(
                            "sctx-delete",
                            Some(IconName::Trash),
                            if confirming {
                                format!("Confirmar eliminación de '{name}'")
                            } else {
                                "Eliminar".to_string()
                            },
                            true,
                            false,
                            None,
                            true,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if confirming {
                                this.remove_service(name.clone(), cx);
                            } else if let Some(m) = this.service_context_menu.as_mut() {
                                m.confirm_delete = true;
                                cx.notify();
                            }
                        }))
                    })
                    .child(svc_ctx_divider(p))
                    .child({
                        let name = svc_name.clone();
                        svc_ctx_row(
                            "sctx-pin",
                            Some(if is_pinned {
                                IconName::PinOff
                            } else {
                                IconName::Pin
                            }),
                            if is_pinned {
                                "Desanclar"
                            } else {
                                "Anclar arriba"
                            }
                            .to_string(),
                            false,
                            is_pinned,
                            None,
                            true,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_pin_service(name.clone(), cx);
                        }))
                    })
                    .child({
                        let name = svc_name.clone();
                        svc_ctx_row(
                            "sctx-note",
                            Some(IconName::FileText),
                            if has_note {
                                "Editar nota"
                            } else {
                                "Añadir nota"
                            }
                            .to_string(),
                            false,
                            has_note,
                            None,
                            true,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.begin_edit_service_note(name.clone(), window, cx);
                        }))
                    }),
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn svc_ctx_row(
    id: &'static str,
    icon: Option<IconName>,
    label: String,
    danger: bool,
    checked: bool,
    trailing_icon: Option<IconName>,
    enabled: bool,
    p: UiPalette,
) -> Stateful<Div> {
    let icon_color = if !enabled {
        p.text_muted.alpha(0.45)
    } else if danger {
        p.danger
    } else if checked {
        p.accent
    } else {
        p.text_secondary
    };
    let text_color = if !enabled {
        p.text_muted.alpha(0.55)
    } else if danger {
        p.danger
    } else {
        p.text_primary
    };

    h_flex()
        .id(id)
        .w_full()
        .h(px(30.))
        .px_2p5()
        .rounded(px(5.))
        .when(enabled, |row| {
            row.cursor_pointer().hover(move |s| {
                s.bg(if danger {
                    p.danger.alpha(0.14)
                } else {
                    p.surface_hover
                })
            })
        })
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(16.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when_some(icon, |slot, ic| {
                            slot.child(Icon::new(ic).size(px(14.)).text_color(icon_color))
                        })
                        .when(icon.is_none() && checked, |slot| {
                            slot.child(Icon::new(IconName::Check).size(px(13.)).text_color(p.text_primary))
                        }),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .font_weight(if danger {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(text_color)
                        .child(label),
                ),
        )
        .when_some(trailing_icon, |row, chev| {
            row.child(Icon::new(chev).size(px(12.)).text_color(p.text_muted))
        })
}

fn svc_ctx_divider(p: UiPalette) -> impl IntoElement {
    div()
        .w_full()
        .h(px(1.))
        .my_1()
        .bg(p.border_subtle)
}
