use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::reveal_in_explorer;

use crate::icon_cache::render_process_icon;
use crate::palette::{UiPalette, render_toggle_switch, tabular_nums};
use crate::{MonitorView, ResizableCol, StartupSortColumn, render_sortable_col_header};

impl MonitorView {
    pub(crate) fn render_startup(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.filtered_startup.len();
        let enabled_count = self.startup_items.iter().filter(|i| i.enabled).count();
        let total_count = self.startup_items.len();
        let w_name = px(self.col_widths.st_name);
        let w_state = px(self.col_widths.st_state);
        let w_trigger = px(self.col_widths.st_trigger);
        let w_loc = px(self.col_widths.st_loc);
        let selected_entry = self
            .selected_startup_id
            .as_deref()
            .and_then(|id| self.startup_items.iter().find(|i| i.id == id))
            .cloned();

        v_flex()
            .size_full()
            .when_some(self.startup_feedback.as_ref(), |this, (ok, msg)| {
                let tone = if *ok { p.success } else { p.danger };
                let show_admin_btn = !*ok && !self.is_elevated;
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
                        .gap_2()
                        .text_xs()
                        .text_color(tone)
                        .child(div().flex_1().min_w_0().truncate().child(msg.clone()))
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1p5()
                                .when(show_admin_btn, |row| {
                                    row.child(
                                        Button::new("btn-st-relaunch-admin")
                                            .xsmall()
                                            .secondary()
                                            .icon(Icon::new(IconName::Shield))
                                            .label("Reiniciar como Admin")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Err(err) =
                                                    monitor_core::relaunch_as_admin()
                                                {
                                                    this.startup_feedback =
                                                        Some((false, err.to_string()));
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                })
                                .child(
                                    Button::new("btn-dismiss-st-fb")
                                        .xsmall()
                                        .ghost()
                                        .icon(Icon::new(IconName::X))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.startup_feedback = None;
                                            cx.notify();
                                        })),
                                ),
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
                            .w(w_name)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "st-sort-name",
                                    "Nombre",
                                    self.startup_sort_by == StartupSortColumn::Name,
                                    self.startup_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_startup_sort(StartupSortColumn::Name, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "st-rsz-name",
                                ResizableCol::StName,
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
                                    "st-sort-state",
                                    "Estado",
                                    self.startup_sort_by == StartupSortColumn::Enabled,
                                    self.startup_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_startup_sort(StartupSortColumn::Enabled, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "st-rsz-state",
                                ResizableCol::StState,
                                false,
                                p,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .w(w_trigger)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "st-sort-trigger",
                                    "Desencadenador",
                                    self.startup_sort_by == StartupSortColumn::Trigger,
                                    self.startup_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_startup_sort(StartupSortColumn::Trigger, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "st-rsz-trigger",
                                ResizableCol::StTrigger,
                                false,
                                p,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .w(w_loc)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "st-sort-loc",
                                    "Ubicación",
                                    self.startup_sort_by == StartupSortColumn::Location,
                                    self.startup_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_startup_sort(StartupSortColumn::Location, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "st-rsz-loc",
                                ResizableCol::StLoc,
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
                                    "st-sort-cmd",
                                    "Comando",
                                    self.startup_sort_by == StartupSortColumn::Command,
                                    self.startup_sort_order,
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_startup_sort(StartupSortColumn::Command, cx);
                                })),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::NORMAL)
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .child(format!("Habilitados: {enabled_count} de {total_count}")),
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
                                Button::new("btn-clear-st-filters")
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
                            IconName::Rocket,
                            if has_filter {
                                "Sin elementos de inicio coincidentes"
                            } else {
                                "Sin elementos de inicio"
                            },
                            if has_filter {
                                "Prueba con otro término o limpia el filtro global."
                            } else {
                                "No se detectaron entradas de arranque automático en el Registro de Windows."
                            },
                            p,
                            cta,
                        ))
                    })
                    .when(count > 0, |wrap| {
                        wrap.child(
                            uniform_list(
                                "startup-list",
                                count,
                                cx.processor(move |this, range: Range<usize>, _window, cx| {
                                    let p = this.palette();
                                    let row_h = if this.settings.compact_density {
                                        px(28.)
                                    } else {
                                        px(34.)
                                    };

                                    range
                                        .map(|idx| {
                                            let item = &this.filtered_startup[idx];
                                            let item_id = item.id.clone();
                                            let item_id_sel = item.id.clone();
                                            let is_selected = this
                                                .selected_startup_id
                                                .as_deref()
                                                == Some(item.id.as_str());
                                            let icon =
                                                this.icon_cache.get(item.exe_path.as_deref());

                                            h_flex()
                                                .id(("st-row", idx))
                                                .relative()
                                                .w_full()
                                                .h(row_h)
                                                .pl_3p5()
                                                .pr_4()
                                                .gap_3()
                                                .bg(if is_selected {
                                                    p.surface_selected
                                                } else {
                                                    transparent_black()
                                                })
                                                .hover(move |s| {
                                                    s.bg(if is_selected {
                                                        p.surface_selected
                                                    } else {
                                                        p.surface_hover
                                                    })
                                                })
                                                .cursor_pointer()
                                                .items_center()
                                                .text_xs()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.selected_startup_id =
                                                        Some(item_id_sel.clone());
                                                    cx.notify();
                                                }))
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
                                                        .w(w_name)
                                                        .flex_shrink_0()
                                                        .gap_2()
                                                        .items_center()
                                                        .overflow_hidden()
                                                        .child(render_process_icon(
                                                            icon,
                                                            &item.name,
                                                            18.0,
                                                            p,
                                                        ))
                                                        .child(
                                                            div()
                                                                .min_w_0()
                                                                .truncate()
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(p.text_primary)
                                                                .child(item.name.clone()),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .w(w_state)
                                                        .flex_shrink_0()
                                                        .gap_2()
                                                        .items_center()
                                                        .overflow_hidden()
                                                        .child(render_toggle_switch(
                                                            ("st-toggle", idx),
                                                            item.enabled,
                                                            item.can_toggle,
                                                            p,
                                                            cx.listener(move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                this.toggle_startup_item(
                                                                    item_id.clone(),
                                                                    cx,
                                                                );
                                                            }),
                                                        ))
                                                        .child(
                                                            div()
                                                                .truncate()
                                                                .text_color(if item.enabled {
                                                                    p.text_primary
                                                                } else {
                                                                    p.text_muted
                                                                })
                                                                .child(if item.enabled {
                                                                    "Habilitado"
                                                                } else {
                                                                    "Deshabilitado"
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .w(w_trigger)
                                                        .flex_shrink_0()
                                                        .truncate()
                                                        .text_color(p.text_secondary)
                                                        .child(if item.trigger.is_empty() {
                                                            "Al iniciar sesión".to_string()
                                                        } else {
                                                            item.trigger.clone()
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .w(w_loc)
                                                        .flex_shrink_0()
                                                        .truncate()
                                                        .text_color(p.text_secondary)
                                                        .child(item.location.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_color(p.text_muted)
                                                        .child(item.command.clone()),
                                                )
                                        })
                                        .collect()
                                }),
                            )
                            .track_scroll(&self.startup_list_scroll)
                            .size_full(),
                        )
                        .child(Scrollbar::vertical(&self.startup_list_scroll))
                    }),
            )
            .when_some(selected_entry, |root, entry| {
                let cmd_copy = entry.command.clone();
                let exe_opt = entry.exe_path.clone();
                root.child(
                    v_flex()
                        .w_full()
                        .flex_shrink_0()
                        .px_3p5()
                        .py_2p5()
                        .gap_1p5()
                        .bg(p.card_bg)
                        .border_t_1()
                        .border_color(p.border_subtle)
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(p.text_primary)
                                                .child(entry.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py(px(0.5))
                                                .rounded(px(4.))
                                                .bg(p.surface_elevated)
                                                .text_size(px(10.5))
                                                .text_color(p.text_secondary)
                                                .child(entry.location.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(p.text_muted)
                                                .child(format!("· {}", entry.trigger)),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            Button::new("st-det-copy")
                                                .xsmall()
                                                .ghost()
                                                .icon(Icon::new(IconName::Copy))
                                                .label("Copiar comando")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.copy_to_clipboard(
                                                        cmd_copy.clone(),
                                                        "Comando copiado al portapapeles."
                                                            .to_string(),
                                                        cx,
                                                    );
                                                })),
                                        )
                                        .when_some(exe_opt, |btns, exe| {
                                            btns.child(
                                                Button::new("st-det-open")
                                                    .xsmall()
                                                    .ghost()
                                                    .icon(Icon::new(IconName::FolderOpen))
                                                    .label("Abrir ubicación")
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        if let Err(err) = reveal_in_explorer(&exe) {
                                                            this.startup_feedback =
                                                                Some((false, err.to_string()));
                                                            cx.notify();
                                                        }
                                                    })),
                                            )
                                        })
                                        .child(
                                            Button::new("st-det-close")
                                                .xsmall()
                                                .ghost()
                                                .icon(Icon::new(IconName::X))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.selected_startup_id = None;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .px_2p5()
                                .py_1p5()
                                .rounded(px(6.))
                                .bg(p.canvas_bg.alpha(0.55))
                                .border_1()
                                .border_color(p.border_subtle)
                                .text_xs()
                                .text_color(p.text_secondary)
                                .child(entry.command),
                        ),
                )
            })
    }
}
