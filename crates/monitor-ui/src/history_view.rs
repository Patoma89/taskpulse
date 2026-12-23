use std::collections::{HashMap, VecDeque};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::{HistoryProcessSnapshot, SignatureStatus, SortOrder};
use monitor_core::format::{format_bytes, format_percent, format_rate, format_rate_unit};

use crate::charts::{mini_sparkline, stepped_history_chart};
use crate::icon_cache::render_process_icon;
use crate::palette::{UiPalette, card_shadow, tabular_nums, warm_cell_bg};
use crate::{
    HistoryMetric, HistorySortColumn, HistoryTableMode, MonitorView, render_sortable_col_header,
};

struct HistorySeriesData {
    values: Vec<f32>,
    max_val: f32,
    y_ticks: [String; 4],
    live_text: String,
    accent: Hsla,
}

pub(crate) struct HistoryProcessRow {
    pub(crate) pid: u32,
    pub(crate) name: String,
    exe_path: Option<String>,
    count: usize,
    cpu_percent: f32,
    memory_bytes: u64,
    disk_bytes_per_sec: f64,
    status: String,
    is_32bit: bool,
    signature_status: SignatureStatus,
}

impl MonitorView {
    pub(crate) fn render_history(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = &self.snapshot;
        let window_samples = self.history_window_secs;
        let total_recorded = snap.history.cpu_percent.len();

        let primary = self.extract_history_series(self.history_metric, window_samples, p);
        let full_primary = self.extract_history_series(self.history_metric, snap.history.capacity, p);

        let overlay = self
            .history_overlay
            .filter(|m| *m != self.history_metric)
            .map(|m| (m, self.extract_history_series(m, window_samples, p)));

        let timestamps = slice_last_strings(&snap.history.timestamps, window_samples);
        let x_labels = sample_x_labels(&timestamps, 8);
        let full_start_ts = snap
            .history
            .timestamps
            .front()
            .cloned()
            .unwrap_or_else(|| "—".to_string());

        let secondary_for_chart = overlay
            .as_ref()
            .map(|(_, data)| (data.values.clone(), data.max_val, data.accent));

        let rows = self.build_history_process_rows(window_samples);
        let oldest_text = snap
            .history
            .oldest_timestamp
            .clone()
            .unwrap_or_else(|| "Recién iniciado".to_string());
        let row_count = rows.len();
        let row_elements: Vec<AnyElement> = rows
            .into_iter()
            .enumerate()
            .map(|(idx, row)| {
                self.render_history_process_row(idx, row, p, cx)
                    .into_any_element()
            })
            .collect();

        v_flex()
            .id("history-scroll")
            .size_full()
            .p_4()
            .gap_3()
            .when(!self.settings.record_history_enabled, |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .px_3p5()
                        .py_2()
                        .rounded(px(8.))
                        .bg(p.warning.alpha(0.10))
                        .border_1()
                        .border_color(p.warning.alpha(0.32))
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Icon::new(IconName::Pause)
                                        .size(px(14.))
                                        .text_color(p.warning),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_primary)
                                        .child("Grabación de historial pausada — el monitoreo en vivo sigue activo."),
                                ),
                        )
                        .child(
                            Button::new("btn-resume-history-rec")
                                .xsmall()
                                .ghost()
                                .cursor_pointer()
                                .icon(Icon::new(IconName::Play))
                                .label("Reanudar grabación")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.update_setting(cx, |st| {
                                        st.record_history_enabled = true;
                                    });
                                })),
                        ),
                )
            })
            .child(self.render_history_metric_bar(p, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h(px(300.))
                    .w_full()
                    .p_3p5()
                    .rounded(px(10.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .shadow(card_shadow(p.is_dark))
                    .gap_2p5()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_3()
                                    .flex_wrap()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .size(px(7.))
                                                    .rounded(px(2.))
                                                    .bg(primary.accent),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text_primary)
                                                    .child(self.history_metric.title()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::BOLD)
                                                    .font_features(tabular_nums())
                                                    .text_color(p.text_primary)
                                                    .child(primary.live_text.clone()),
                                            ),
                                    )
                                    .when_some(overlay.as_ref(), |row, (ov_metric, ov_data)| {
                                        let ov_m = *ov_metric;
                                        row.child(
                                            h_flex()
                                                .id("hist-overlay-badge")
                                                .px_2()
                                                .py_0p5()
                                                .rounded_full()
                                                .bg(ov_data.accent.alpha(0.10))
                                                .border_1()
                                                .border_color(ov_data.accent.alpha(0.42))
                                                .items_center()
                                                .gap_1p5()
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.toggle_history_overlay(ov_m, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .w(px(8.))
                                                        .h(px(2.))
                                                        .rounded_full()
                                                        .bg(ov_data.accent),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(p.text_primary)
                                                        .child(format!(
                                                            "{} · {} · Eje derecho",
                                                            ov_m.title(),
                                                            ov_data.live_text
                                                        )),
                                                )
                                                .child(
                                                    Icon::new(IconName::X)
                                                        .size(px(10.))
                                                        .text_color(p.text_muted),
                                                ),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .child(format!("{total_recorded} muestras")),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .flex_1()
                            .min_h(px(220.))
                            .items_stretch()
                            .gap_1p5()
                            .child(
                                v_flex()
                                    .w(px(54.))
                                    .h_full()
                                    .flex_shrink_0()
                                    .justify_between()
                                    .items_end()
                                    .py_1()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .children(primary.y_ticks.into_iter().map(|t| div().child(t))),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .h_full()
                                    .min_w_0()
                                    .rounded(px(6.))
                                    .bg(p.canvas_bg.alpha(0.35))
                                    .border_1()
                                    .border_color(p.border_subtle.alpha(0.65))
                                    .overflow_hidden()
                                    .child(stepped_history_chart(
                                        primary.values,
                                        primary.max_val,
                                        primary.accent,
                                        secondary_for_chart,
                                        p.border_subtle.alpha(0.65),
                                        self.settings.show_chart_grid,
                                        true,
                                        window_samples,
                                        self.scroll_phase(),
                                    )),
                            )
                            .when_some(overlay, |row, (_, ov_data)| {
                                row.child(
                                    v_flex()
                                        .w(px(56.))
                                        .h_full()
                                        .flex_shrink_0()
                                        .justify_between()
                                        .items_start()
                                        .py_1()
                                        .text_xs()
                                        .font_features(tabular_nums())
                                        .text_color(ov_data.accent)
                                        .children(ov_data.y_ticks.into_iter().map(|t| div().child(t))),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .pl(px(58.))
                            .pr_2()
                            .justify_between()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(p.text_muted)
                            .children(x_labels.into_iter().map(|lbl| div().child(lbl))),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .pt_1()
                            .gap_2p5()
                            .items_center()
                            .child(self.render_history_window_selector(p, cx))
                            .child(
                                div()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .flex_shrink_0()
                                    .child(full_start_ts),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(26.))
                                    .min_w_0()
                                    .rounded(px(5.))
                                    .bg(p.canvas_bg.alpha(0.55))
                                    .border_1()
                                    .border_color(primary.accent.alpha(0.45))
                                    .overflow_hidden()
                                    .child(mini_sparkline(
                                        full_primary.values,
                                        full_primary.max_val,
                                        primary.accent,
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .flex_shrink_0()
                                    .child("Ahora"),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .h(px(236.))
                    .flex_shrink_0()
                    .p_3p5()
                    .rounded(px(10.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .shadow(card_shadow(p.is_dark))
                    .gap_2()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child("Procesos más recientes"),
                                    )
                                    .child(self.render_history_table_mode_switcher(p, cx)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .child(format!("{row_count} proceso(s)")),
                            ),
                    )
                    .child({
                        let default_col = match self.history_metric {
                            HistoryMetric::Memory => HistorySortColumn::Memory,
                            HistoryMetric::Disk => HistorySortColumn::Disk,
                            _ => HistorySortColumn::Cpu,
                        };
                        let (active_col, active_order) = self
                            .history_sort
                            .unwrap_or((default_col, SortOrder::Descending));
                        h_flex()
                            .w_full()
                            .h(px(28.))
                            .px_2p5()
                            .gap_2p5()
                            .items_center()
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_muted)
                            .child(
                                render_sortable_col_header(
                                    "hist-sort-name",
                                    "Nombre",
                                    active_col == HistorySortColumn::Name,
                                    active_order,
                                    false,
                                    p,
                                )
                                .flex_1()
                                .min_w_0()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_history_sort(HistorySortColumn::Name, cx);
                                })),
                            )
                            .child(div().w(px(84.)).flex_shrink_0().child("Tendencia"))
                            .child(
                                render_sortable_col_header(
                                    "hist-sort-cpu",
                                    "CPU",
                                    active_col == HistorySortColumn::Cpu,
                                    active_order,
                                    true,
                                    p,
                                )
                                .w(px(68.))
                                .flex_shrink_0()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_history_sort(HistorySortColumn::Cpu, cx);
                                })),
                            )
                            .child(
                                render_sortable_col_header(
                                    "hist-sort-mem",
                                    "Memoria",
                                    active_col == HistorySortColumn::Memory,
                                    active_order,
                                    true,
                                    p,
                                )
                                .w(px(88.))
                                .flex_shrink_0()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_history_sort(HistorySortColumn::Memory, cx);
                                })),
                            )
                            .child(
                                render_sortable_col_header(
                                    "hist-sort-disk",
                                    "Disco",
                                    active_col == HistorySortColumn::Disk,
                                    active_order,
                                    true,
                                    p,
                                )
                                .w(px(88.))
                                .flex_shrink_0()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_history_sort(HistorySortColumn::Disk, cx);
                                })),
                            )
                            .child(
                                render_sortable_col_header(
                                    "hist-sort-status",
                                    "Estado",
                                    active_col == HistorySortColumn::Status,
                                    active_order,
                                    false,
                                    p,
                                )
                                .w(px(96.))
                                .flex_shrink_0()
                                .pl_2()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_history_sort(HistorySortColumn::Status, cx);
                                })),
                            )
                    })
                    .child(
                        div()
                            .id("hist-rows-scroll")
                            .flex_1()
                            .w_full()
                            .overflow_y_scroll()
                            .child(v_flex().w_full().children(row_elements)),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .pt_1p5()
                            .border_t_1()
                            .border_color(p.border_subtle.alpha(0.6))
                            .justify_between()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(p.text_muted)
                            .child(format!("Registro más antiguo: {oldest_text}"))
                            .child("Historial continuo en memoria (hasta 15 min). Haz clic en un proceso para ver detalles."),
                    ),
            )
    }

    fn render_history_metric_bar(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = &self.snapshot;
        let mem_pct = snap.memory.usage_percent();
        let disk_rate = snap.total_disk_io_bytes_per_sec;
        let net_rate = snap.total_rx_bytes_per_sec + snap.total_tx_bytes_per_sec;
        let gpu_pct = snap
            .gpus
            .first()
            .map(|g| g.vram_usage_percent())
            .unwrap_or(0.0);

        h_flex()
            .w_full()
            .gap_2()
            .flex_wrap()
            .children(HistoryMetric::all().into_iter().map(|metric| {
                let active = self.history_metric == metric;
                let overlay_active = self.history_overlay == Some(metric);
                let accent = metric_accent(metric, p);
                let readout = match metric {
                    HistoryMetric::Cpu => format_percent(snap.cpu_total_percent),
                    HistoryMetric::Memory => {
                        format!("{} ({})", format_bytes(snap.memory.used_bytes), format_percent(mem_pct))
                    }
                    HistoryMetric::Disk => format_rate(disk_rate),
                    HistoryMetric::Network => {
                        format_rate_unit(net_rate, self.settings.net_speed_unit == "Mbps")
                    }
                    HistoryMetric::Gpu => format_percent(gpu_pct),
                };

                h_flex()
                    .id(("hist-metric-pill", metric as usize))
                    .px_2p5()
                    .py_1p5()
                    .rounded(px(8.))
                    .bg(if active {
                        p.surface_elevated
                    } else {
                        p.surface
                    })
                    .border_1()
                    .border_color(if active {
                        accent.alpha(0.65)
                    } else if overlay_active {
                        accent.alpha(0.42)
                    } else {
                        p.border_subtle
                    })
                    .hover(move |s| s.bg(p.surface_hover))
                    .cursor_pointer()
                    .items_center()
                    .gap_2()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.history_metric = metric;
                        if this.history_overlay == Some(metric) {
                            this.history_overlay = None;
                        }
                        cx.notify();
                    }))
                    .child(div().size(px(7.)).rounded(px(2.)).bg(accent))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active {
                                p.text_primary
                            } else {
                                p.text_secondary
                            })
                            .child(metric.label()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .font_features(tabular_nums())
                            .text_color(p.text_primary)
                            .child(readout),
                    )
                    .when(!active, |pill| {
                        pill.child(
                            div()
                                .id(("hist-ov-btn", metric as usize))
                                .size(px(18.))
                                .rounded(px(4.))
                                .bg(if overlay_active {
                                    accent.alpha(0.20)
                                } else {
                                    p.canvas_bg.alpha(0.55)
                                })
                                .hover(move |s| s.bg(accent.alpha(0.28)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(if overlay_active {
                                    accent
                                } else {
                                    p.text_muted
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle_history_overlay(metric, cx);
                                }))
                                .child(if overlay_active { "×" } else { "+" }),
                        )
                    })
            }))
    }

    fn render_history_window_selector(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .p(px(2.))
            .rounded(px(7.))
            .bg(p.canvas_bg)
            .border_1()
            .border_color(p.border_subtle)
            .gap(px(2.))
            .flex_shrink_0()
            .children(
                [(60usize, "1 min"), (300usize, "5 min"), (900usize, "15 min")]
                    .into_iter()
                    .map(|(secs, label)| {
                        let active = self.history_window_secs == secs;
                        div()
                            .id(("hist-win", secs))
                            .px_2()
                            .py_1()
                            .rounded(px(5.))
                            .bg(if active {
                                p.surface_elevated
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .hover(move |s| s.bg(p.surface_hover))
                            .cursor_pointer()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active {
                                p.text_primary
                            } else {
                                p.text_muted
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.history_window_secs = secs;
                                cx.notify();
                            }))
                            .child(label)
                    }),
            )
    }

    fn render_history_table_mode_switcher(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .p(px(2.))
            .rounded(px(7.))
            .bg(p.canvas_bg)
            .border_1()
            .border_color(p.border_subtle)
            .gap(px(2.))
            .children(
                [
                    (HistoryTableMode::Moment, "Momento"),
                    (HistoryTableMode::Interval, "Intervalo"),
                ]
                .into_iter()
                .map(|(mode, label)| {
                    let active = self.history_table_mode == mode;
                    div()
                        .id(("hist-tmode", mode as usize))
                        .px_2p5()
                        .py_0p5()
                        .rounded(px(5.))
                        .bg(if active {
                            p.surface_elevated
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .hover(move |s| s.bg(p.surface_hover))
                        .cursor_pointer()
                        .text_xs()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            p.text_primary
                        } else {
                            p.text_muted
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.history_table_mode = mode;
                            cx.notify();
                        }))
                        .child(label)
                }),
            )
    }

    fn render_history_process_row(
        &self,
        idx: usize,
        row: HistoryProcessRow,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let icon = self.icon_cache.get(row.exe_path.as_deref());
        let trend_key = row.name.to_ascii_lowercase();
        let trend_samples: Vec<f32> = self
            .process_cpu_trends
            .get(&trend_key)
            .map(|q| q.iter().copied().collect())
            .unwrap_or_else(|| vec![row.cpu_percent, row.cpu_percent]);
        let trend_max = trend_samples
            .iter()
            .copied()
            .fold(10.0_f32, f32::max);
        let mem_pct =
            (row.memory_bytes as f32 / self.snapshot.memory.total_bytes.max(1) as f32) * 100.0;
        let pid = row.pid;
        let is_selected = self.history_selected_idx == Some(idx);

        let fallback = self.last_proc_flags.get(&trend_key).copied();
        let is_32bit = row.is_32bit || fallback.is_some_and(|(b, _)| b);
        let sig_status = if row.signature_status != SignatureStatus::Pending {
            row.signature_status
        } else {
            fallback.map(|(_, s)| s).unwrap_or(SignatureStatus::Pending)
        };
        let show_32bit = self.settings.badge_32bit && is_32bit;
        let show_sig_bad = self.settings.badge_signature
            && matches!(sig_status, SignatureStatus::Unsigned | SignatureStatus::Invalid);

        h_flex()
            .id(("hist-proc-row", idx))
            .relative()
            .w_full()
            .h(px(32.))
            .px_2p5()
            .gap_2p5()
            .rounded(px(6.))
            .when(is_selected, |r| {
                r.bg(p.surface_selected).child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(5.))
                        .bottom(px(5.))
                        .w(px(3.))
                        .rounded_r(px(2.))
                        .bg(p.accent),
                )
            })
            .when(!is_selected && idx.is_multiple_of(2), |r| {
                r.bg(p.canvas_bg.alpha(0.32))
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
            .on_click(cx.listener(move |this, _, _, cx| {
                this.history_selected_idx = Some(idx);
                this.jump_to_process_details(pid, cx);
            }))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .overflow_hidden()
                    .child(render_process_icon(icon, &row.name, 16.0, p))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(row.name.clone()),
                    )
                    .when(show_32bit, |r| {
                        r.child(
                            div()
                                .px_1p5()
                                .py(px(0.5))
                                .flex_shrink_0()
                                .rounded(px(4.))
                                .bg(p.surface_elevated)
                                .text_size(px(10.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_secondary)
                                .whitespace_nowrap()
                                .child("32 bits"),
                        )
                    })
                    .when(show_sig_bad, |r| {
                        let (lbl, fg) = if sig_status == SignatureStatus::Invalid {
                            ("Firma no válida", p.danger)
                        } else {
                            ("Sin firma", p.warning)
                        };
                        r.child(
                            div()
                                .px_1p5()
                                .py(px(0.5))
                                .flex_shrink_0()
                                .rounded(px(4.))
                                .bg(fg.alpha(0.12))
                                .text_size(px(10.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(fg)
                                .whitespace_nowrap()
                                .child(lbl),
                        )
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(p.text_muted)
                            .child(if row.count > 1 {
                                format!("×{}", row.count)
                            } else {
                                format!("PID {}", row.pid)
                            }),
                    ),
            )
            .child(
                div()
                    .w(px(84.))
                    .h(px(20.))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .bg(p.canvas_bg.alpha(0.45))
                    .overflow_hidden()
                    .child(mini_sparkline(trend_samples, trend_max, p.cpu)),
            )
            .child(hist_heat_cell(
                px(68.),
                row.cpu_percent,
                format_percent(row.cpu_percent),
                self.settings.heat_highlighting_enabled,
                p,
            ))
            .child(hist_heat_cell(
                px(88.),
                (mem_pct * 3.0).clamp(0.0, 100.0),
                format_bytes(row.memory_bytes),
                self.settings.heat_highlighting_enabled,
                p,
            ))
            .child(
                div()
                    .w(px(88.))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_xs()
                    .font_features(tabular_nums())
                    .text_color(if row.disk_bytes_per_sec >= 1024.0 {
                        p.text_primary
                    } else {
                        p.text_muted
                    })
                    .child(if row.disk_bytes_per_sec < 1.0 {
                        "0".to_string()
                    } else {
                        format_rate(row.disk_bytes_per_sec)
                    }),
            )
            .child(
                div()
                    .w(px(96.))
                    .flex_shrink_0()
                    .pl_2()
                    .truncate()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child(row.status),
            )
    }

    fn extract_history_series(
        &self,
        metric: HistoryMetric,
        window_samples: usize,
        p: UiPalette,
    ) -> HistorySeriesData {
        let h = &self.snapshot.history;
        let accent = metric_accent(metric, p);
        match metric {
            HistoryMetric::Cpu => {
                let values = slice_last_f32(&h.cpu_percent, window_samples);
                let peak = values.iter().copied().fold(20.0_f32, f32::max);
                let max_val = if peak <= 25.0 {
                    25.0
                } else if peak <= 50.0 {
                    50.0
                } else {
                    100.0
                };
                HistorySeriesData {
                    values,
                    max_val,
                    y_ticks: [
                        format!("{:.0}%", max_val),
                        format!("{:.0}%", max_val * 0.67),
                        format!("{:.0}%", max_val * 0.33),
                        "0%".to_string(),
                    ],
                    live_text: format_percent(self.snapshot.cpu_total_percent),
                    accent,
                }
            }
            HistoryMetric::Memory => {
                let values: Vec<f32> = slice_last_u64(&h.memory_used_bytes, window_samples)
                    .into_iter()
                    .map(|b| b as f32 / (1024.0 * 1024.0 * 1024.0))
                    .collect();
                let peak_gb = values.iter().copied().fold(1.0_f32, f32::max);
                let total_gb =
                    (self.snapshot.memory.total_bytes as f32 / (1024.0 * 1024.0 * 1024.0)).max(1.0);
                let max_val = (peak_gb * 1.25).clamp(1.0, total_gb);
                HistorySeriesData {
                    values,
                    max_val,
                    y_ticks: [
                        format!("{max_val:.1} GB"),
                        format!("{:.1} GB", max_val * 0.67),
                        format!("{:.1} GB", max_val * 0.33),
                        "0 GB".to_string(),
                    ],
                    live_text: format_bytes(self.snapshot.memory.used_bytes),
                    accent,
                }
            }
            HistoryMetric::Disk => {
                let rates = slice_last_f64(&h.disk_io_bytes_per_sec, window_samples);
                let max_bps = rates.iter().copied().fold(64.0 * 1024.0, f64::max) * 1.15;
                let values = rates.into_iter().map(|v| v as f32).collect();
                HistorySeriesData {
                    values,
                    max_val: max_bps as f32,
                    y_ticks: [
                        format_rate(max_bps),
                        format_rate(max_bps * 0.67),
                        format_rate(max_bps * 0.33),
                        "0 B/s".to_string(),
                    ],
                    live_text: format_rate(self.snapshot.total_disk_io_bytes_per_sec),
                    accent,
                }
            }
            HistoryMetric::Network => {
                let rx = slice_last_f64(&h.net_rx_bytes_per_sec, window_samples);
                let tx = slice_last_f64(&h.net_tx_bytes_per_sec, window_samples);
                let rates: Vec<f64> = rx.into_iter().zip(tx).map(|(r, t)| r + t).collect();
                let max_bps = rates.iter().copied().fold(32.0 * 1024.0, f64::max) * 1.15;
                let values = rates.into_iter().map(|v| v as f32).collect();
                let use_bits = self.settings.net_speed_unit == "Mbps";
                HistorySeriesData {
                    values,
                    max_val: max_bps as f32,
                    y_ticks: [
                        format_rate_unit(max_bps, use_bits),
                        format_rate_unit(max_bps * 0.67, use_bits),
                        format_rate_unit(max_bps * 0.33, use_bits),
                        if use_bits { "0 bps" } else { "0 B/s" }.to_string(),
                    ],
                    live_text: format_rate_unit(
                        self.snapshot.total_rx_bytes_per_sec + self.snapshot.total_tx_bytes_per_sec,
                        use_bits,
                    ),
                    accent,
                }
            }
            HistoryMetric::Gpu => {
                let values = slice_last_f32(&h.gpu_vram_percent, window_samples);
                let peak = values.iter().copied().fold(25.0_f32, f32::max);
                let max_val = if peak <= 50.0 { 50.0 } else { 100.0 };
                let live = self
                    .snapshot
                    .gpus
                    .first()
                    .map(|g| g.vram_usage_percent())
                    .unwrap_or(0.0);
                HistorySeriesData {
                    values,
                    max_val,
                    y_ticks: [
                        format!("{:.0}%", max_val),
                        format!("{:.0}%", max_val * 0.67),
                        format!("{:.0}%", max_val * 0.33),
                        "0%".to_string(),
                    ],
                    live_text: format_percent(live),
                    accent,
                }
            }
        }
    }

    pub(crate) fn build_history_process_rows(&self, window_samples: usize) -> Vec<HistoryProcessRow> {
        let needle = self.global_query.trim().to_lowercase();
        let samples = &self.snapshot.history.sample_top_processes;

        let mut rows: Vec<HistoryProcessRow> = match self.history_table_mode {
            HistoryTableMode::Moment => {
                if let Some(latest) = samples.back() {
                    latest
                        .iter()
                        .map(row_from_snapshot)
                        .collect()
                } else {
                    self.snapshot
                        .processes
                        .iter()
                        .take(15)
                        .map(|p| HistoryProcessRow {
                            pid: p.pid,
                            name: p.name.clone(),
                            exe_path: p.exe_path.clone(),
                            count: 1,
                            cpu_percent: p.cpu_percent,
                            memory_bytes: p.memory_bytes,
                            disk_bytes_per_sec: p.total_disk_bytes() as f64,
                            status: p.status.clone(),
                            is_32bit: p.is_32bit,
                            signature_status: p.signature_status,
                        })
                        .collect()
                }
            }
            HistoryTableMode::Interval => {
                struct Agg {
                    pid: u32,
                    name: String,
                    exe_path: Option<String>,
                    samples: usize,
                    cpu_sum: f32,
                    mem_max: u64,
                    disk_sum: f64,
                    status: String,
                    is_32bit: bool,
                    signature_status: SignatureStatus,
                }

                let skip = samples.len().saturating_sub(window_samples);
                let mut map: HashMap<String, Agg> = HashMap::new();
                for frame in samples.iter().skip(skip) {
                    for item in frame {
                        let key = item.name.to_ascii_lowercase();
                        let entry = map.entry(key).or_insert_with(|| Agg {
                            pid: item.pid,
                            name: item.name.clone(),
                            exe_path: item.exe_path.clone(),
                            samples: 0,
                            cpu_sum: 0.0,
                            mem_max: 0,
                            disk_sum: 0.0,
                            status: item.status.clone(),
                            is_32bit: item.is_32bit,
                            signature_status: item.signature_status,
                        });
                        entry.pid = item.pid;
                        entry.samples += 1;
                        entry.cpu_sum += item.cpu_percent;
                        entry.mem_max = entry.mem_max.max(item.memory_bytes);
                        entry.disk_sum += item.disk_bytes_per_sec;
                        entry.is_32bit = entry.is_32bit || item.is_32bit;
                        if item.signature_status != SignatureStatus::Pending {
                            entry.signature_status = item.signature_status;
                        }
                        if entry.exe_path.is_none() && item.exe_path.is_some() {
                            entry.exe_path = item.exe_path.clone();
                        }
                    }
                }
                map.into_values()
                    .map(|a| {
                        let denom = a.samples.max(1) as f32;
                        HistoryProcessRow {
                            pid: a.pid,
                            name: a.name,
                            exe_path: a.exe_path,
                            count: a.samples,
                            cpu_percent: a.cpu_sum / denom,
                            memory_bytes: a.mem_max,
                            disk_bytes_per_sec: a.disk_sum / a.samples.max(1) as f64,
                            status: a.status,
                            is_32bit: a.is_32bit,
                            signature_status: a.signature_status,
                        }
                    })
                    .collect()
            }
        };

        if !needle.is_empty() {
            rows.retain(|r| {
                r.name.to_lowercase().contains(&needle) || r.pid.to_string().contains(&needle)
            });
        }

        let default_col = match self.history_metric {
            HistoryMetric::Memory => HistorySortColumn::Memory,
            HistoryMetric::Disk => HistorySortColumn::Disk,
            _ => HistorySortColumn::Cpu,
        };
        let (sort_col, sort_order) = self
            .history_sort
            .unwrap_or((default_col, SortOrder::Descending));
        rows.sort_by(|a, b| {
            let ord = match sort_col {
                HistorySortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                HistorySortColumn::Cpu => a
                    .cpu_percent
                    .total_cmp(&b.cpu_percent)
                    .then_with(|| a.memory_bytes.cmp(&b.memory_bytes)),
                HistorySortColumn::Memory => a.memory_bytes.cmp(&b.memory_bytes),
                HistorySortColumn::Disk => a.disk_bytes_per_sec.total_cmp(&b.disk_bytes_per_sec),
                HistorySortColumn::Status => a.status.to_lowercase().cmp(&b.status.to_lowercase()),
            };
            match sort_order {
                SortOrder::Ascending => ord,
                SortOrder::Descending => ord.reverse(),
            }
        });
        rows.truncate(15);
        rows
    }
}

fn row_from_snapshot(s: &HistoryProcessSnapshot) -> HistoryProcessRow {
    HistoryProcessRow {
        pid: s.pid,
        name: s.name.clone(),
        exe_path: s.exe_path.clone(),
        count: 1,
        cpu_percent: s.cpu_percent,
        memory_bytes: s.memory_bytes,
        disk_bytes_per_sec: s.disk_bytes_per_sec,
        status: s.status.clone(),
        is_32bit: s.is_32bit,
        signature_status: s.signature_status,
    }
}

fn metric_accent(metric: HistoryMetric, p: UiPalette) -> Hsla {
    match metric {
        HistoryMetric::Cpu => p.cpu,
        HistoryMetric::Memory => p.memory,
        HistoryMetric::Disk => p.disk,
        HistoryMetric::Network => p.network,
        HistoryMetric::Gpu => p.gpu,
    }
}

fn hist_heat_cell(
    width: Pixels,
    intensity: f32,
    label: String,
    heat_enabled: bool,
    p: UiPalette,
) -> impl IntoElement {
    let bg = if heat_enabled {
        warm_cell_bg(intensity, p)
    } else {
        None
    };
    h_flex()
        .w(width)
        .h(px(24.))
        .flex_shrink_0()
        .justify_end()
        .items_center()
        .px_2()
        .rounded(px(4.))
        .when_some(bg, |el, c| el.bg(c))
        .text_xs()
        .font_features(tabular_nums())
        .text_color(if heat_enabled && intensity >= 0.8 {
            p.text_primary
        } else {
            p.text_secondary
        })
        .child(label)
}

fn slice_last_f32(deque: &VecDeque<f32>, max_samples: usize) -> Vec<f32> {
    let skip = deque.len().saturating_sub(max_samples);
    deque.iter().skip(skip).copied().collect()
}

fn slice_last_f64(deque: &VecDeque<f64>, max_samples: usize) -> Vec<f64> {
    let skip = deque.len().saturating_sub(max_samples);
    deque.iter().skip(skip).copied().collect()
}

fn slice_last_u64(deque: &VecDeque<u64>, max_samples: usize) -> Vec<u64> {
    let skip = deque.len().saturating_sub(max_samples);
    deque.iter().skip(skip).copied().collect()
}

fn slice_last_strings(deque: &VecDeque<String>, max_samples: usize) -> Vec<String> {
    let skip = deque.len().saturating_sub(max_samples);
    deque.iter().skip(skip).cloned().collect()
}

fn sample_x_labels(timestamps: &[String], slots: usize) -> Vec<String> {
    if timestamps.is_empty() {
        return vec!["—".to_string(); 2];
    }
    if timestamps.len() <= slots {
        return timestamps.to_vec();
    }
    let last = timestamps.len() - 1;
    (0..slots)
        .map(|i| {
            let idx = (i * last) / (slots - 1).max(1);
            timestamps[idx].clone()
        })
        .collect()
}
