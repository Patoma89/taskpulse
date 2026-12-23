use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::ConnectionProto;

use crate::palette::{UiPalette, tabular_nums};
use crate::{ConnectionSortColumn, MonitorView, ResizableCol, render_sortable_col_header};

impl MonitorView {
    pub(crate) fn render_connections(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.filtered_connections.len();
        let w_proto = px(self.col_widths.conn_proto);
        let w_local = px(self.col_widths.conn_local);
        let w_remote = px(self.col_widths.conn_remote);
        let w_state = px(self.col_widths.conn_state);
        let w_pid = px(self.col_widths.conn_pid);

        v_flex()
            .size_full()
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
                            .w(w_proto)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "conn-sort-proto",
                                    "Proto",
                                    self.conn_sort_by == ConnectionSortColumn::Protocol,
                                    self.conn_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_connection_sort(ConnectionSortColumn::Protocol, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "conn-rsz-proto",
                                ResizableCol::ConnProto,
                                false,
                                p,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .w(w_local)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "conn-sort-local",
                                    "Dirección local",
                                    self.conn_sort_by == ConnectionSortColumn::LocalAddr,
                                    self.conn_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_connection_sort(ConnectionSortColumn::LocalAddr, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "conn-rsz-local",
                                ResizableCol::ConnLocal,
                                false,
                                p,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .w(w_remote)
                            .h_full()
                            .flex_shrink_0()
                            .child(
                                render_sortable_col_header(
                                    "conn-sort-remote",
                                    "Dirección remota",
                                    self.conn_sort_by == ConnectionSortColumn::RemoteAddr,
                                    self.conn_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_connection_sort(ConnectionSortColumn::RemoteAddr, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "conn-rsz-remote",
                                ResizableCol::ConnRemote,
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
                                    "conn-sort-state",
                                    "Estado",
                                    self.conn_sort_by == ConnectionSortColumn::State,
                                    self.conn_sort_order,
                                    false,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_connection_sort(ConnectionSortColumn::State, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "conn-rsz-state",
                                ResizableCol::ConnState,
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
                                    "conn-sort-pid",
                                    "PID",
                                    self.conn_sort_by == ConnectionSortColumn::Pid,
                                    self.conn_sort_order,
                                    true,
                                    p,
                                )
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_connection_sort(ConnectionSortColumn::Pid, cx);
                                })),
                            )
                            .child(self.render_col_resize_handle(
                                "conn-rsz-pid",
                                ResizableCol::ConnPid,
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
                            .pl_2()
                            .items_center()
                            .justify_between()
                            .child(
                                render_sortable_col_header(
                                    "conn-sort-proc",
                                    "Proceso",
                                    self.conn_sort_by == ConnectionSortColumn::ProcessName,
                                    self.conn_sort_order,
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_connection_sort(ConnectionSortColumn::ProcessName, cx);
                                })),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::NORMAL)
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .child(format!("{count} endpoints")),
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
                                Button::new("btn-clear-conn-filters")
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
                            IconName::Network,
                            if has_filter {
                                "Sin conexiones coincidentes"
                            } else {
                                "Sin conexiones activas"
                            },
                            if has_filter {
                                "Ajusta el término de búsqueda para volver a ver los sockets TCP/UDP."
                            } else {
                                "No se detectaron sockets TCP/UDP abiertos en este momento."
                            },
                            p,
                            cta,
                        ))
                    })
                    .when(count > 0, |wrap| {
                        wrap.child(
                            uniform_list(
                                "connections-list",
                                count,
                                cx.processor(move |this, range: Range<usize>, _window, _cx| {
                                    let p = this.palette();
                                    let row_h = if this.settings.compact_density {
                                        px(28.)
                                    } else {
                                        px(32.)
                                    };

                                    range
                                        .map(|idx| {
                                            let conn = &this.filtered_connections[idx];
                                            let local =
                                                format!("{}:{}", conn.local_addr, conn.local_port);
                                            let remote = if conn.remote_port == 0
                                                && conn.remote_addr == "*"
                                            {
                                                "*:*".to_string()
                                            } else {
                                                format!(
                                                    "{}:{}",
                                                    conn.remote_addr, conn.remote_port
                                                )
                                            };

                                            let proto_color = match conn.protocol {
                                                ConnectionProto::Tcp => p.cpu,
                                                ConnectionProto::Udp => p.memory,
                                            };
                                            let state_color = match conn.state.as_str() {
                                                "ESTABLISHED" => p.success,
                                                "LISTEN" => p.accent,
                                                "TIME_WAIT" | "CLOSE_WAIT" => p.warning,
                                                _ => p.text_secondary,
                                            };

                                            h_flex()
                                                .id(("conn-row", idx))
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
                                                        .w(w_proto)
                                                        .flex_shrink_0()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .px_2()
                                                                .py_0p5()
                                                                .rounded(px(4.))
                                                                .bg(proto_color.alpha(0.14))
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(proto_color)
                                                                .child(conn.protocol.label()),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .w(w_local)
                                                        .flex_shrink_0()
                                                        .font_features(tabular_nums())
                                                        .truncate()
                                                        .text_color(p.text_primary)
                                                        .child(local),
                                                )
                                                .child(
                                                    div()
                                                        .w(w_remote)
                                                        .flex_shrink_0()
                                                        .font_features(tabular_nums())
                                                        .text_color(p.text_secondary)
                                                        .truncate()
                                                        .child(remote),
                                                )
                                                .child(
                                                    h_flex()
                                                        .w(w_state)
                                                        .flex_shrink_0()
                                                        .gap_1p5()
                                                        .items_center()
                                                        .child(
                                                            div()
                                                                .size(px(6.))
                                                                .flex_shrink_0()
                                                                .rounded_full()
                                                                .bg(state_color),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_color(p.text_secondary)
                                                                .truncate()
                                                                .child(conn.state.clone()),
                                                        ),
                                                )
                                                .child(
                                                    h_flex()
                                                        .w(w_pid)
                                                        .flex_shrink_0()
                                                        .justify_end()
                                                        .font_features(tabular_nums())
                                                        .text_color(p.text_muted)
                                                        .child(conn.pid.to_string()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .pl_2()
                                                        .truncate()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(p.text_primary)
                                                        .child(conn.process_name.clone()),
                                                )
                                        })
                                        .collect()
                                }),
                            )
                            .track_scroll(&self.connection_list_scroll)
                            .size_full(),
                        )
                        .child(Scrollbar::vertical(&self.connection_list_scroll))
                    }),
            )
    }
}
