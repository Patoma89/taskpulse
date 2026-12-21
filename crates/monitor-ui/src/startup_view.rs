use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MonitorView;
use crate::icon_cache::render_process_icon;
use crate::palette::{UiPalette, render_toggle_switch, tabular_nums};

const COL_ST_NAME: Pixels = px(250.);
const COL_ST_STATE: Pixels = px(164.);
const COL_ST_LOC: Pixels = px(220.);

impl MonitorView {
    pub(crate) fn render_startup(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.filtered_startup.len();
        let enabled_count = self.startup_items.iter().filter(|i| i.enabled).count();
        let total_count = self.startup_items.len();

        v_flex()
            .size_full()
            .when_some(self.startup_feedback.as_ref(), |this, (ok, msg)| {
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
                            Button::new("btn-dismiss-st-fb")
                                .xsmall()
                                .ghost()
                                .icon(Icon::new(IconName::X))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.startup_feedback = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .h(px(34.))
                    .pl_3p5()
                    .pr_4()
                    .gap_3()
                    .flex_shrink_0()
                    .bg(p.surface.alpha(0.45))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_secondary)
                    .child(div().w(COL_ST_NAME).flex_shrink_0().child("Nombre"))
                    .child(div().w(COL_ST_STATE).flex_shrink_0().child("Estado"))
                    .child(div().w(COL_ST_LOC).flex_shrink_0().child("Ubicación"))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_between()
                            .child("Comando")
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
                                cx.processor(|this, range: Range<usize>, _window, cx| {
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
                                            let icon =
                                                this.icon_cache.get(item.exe_path.as_deref());

                                            h_flex()
                                                .id(("st-row", idx))
                                                .w_full()
                                                .h(row_h)
                                                .pl_3p5()
                                                .pr_4()
                                                .gap_3()
                                                .hover(move |s| s.bg(p.surface_hover))
                                                .items_center()
                                                .text_xs()
                                                .child(
                                                    h_flex()
                                                        .w(COL_ST_NAME)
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
                                                        .w(COL_ST_STATE)
                                                        .flex_shrink_0()
                                                        .gap_2()
                                                        .items_center()
                                                        .child(render_toggle_switch(
                                                            ("st-toggle", idx),
                                                            item.enabled,
                                                            item.can_toggle,
                                                            p,
                                                            cx.listener(move |this, _, _, cx| {
                                                                this.toggle_startup_item(
                                                                    item_id.clone(),
                                                                    cx,
                                                                );
                                                            }),
                                                        ))
                                                        .child(
                                                            div()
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
                                                        .w(COL_ST_LOC)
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
    }
}
