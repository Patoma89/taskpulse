use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::format::{
    format_bytes, format_percent, format_rate, format_rate_unit, format_uptime,
};
use monitor_core::{
    ProcessEntry, ProcessKind, ProcessPriority, SignatureStatus, SortColumn, SortOrder,
    close_window_hwnd, focus_window_hwnd, minimize_window_hwnd,
};

use crate::charts::{mini_sparkline, normalize_rates_with_ceiling, smooth_area_chart};
use crate::icon_cache::render_process_icon;
use crate::palette::{UiPalette, card_shadow, split_value_unit, tabular_nums, warm_cell_bg};
use crate::{MonitorView, PerfSection, ProcessContextMenu, ProcessRow, ResizableCol};

#[derive(Clone, Copy)]
struct ProcessTableCols {
    show_pid: bool,
    show_disk: bool,
    show_sig: bool,
    show_status: bool,
    w_pid: Pixels,
    w_cpu: Pixels,
    w_mem: Pixels,
    w_read: Pixels,
    w_write: Pixels,
    w_sig: Pixels,
    w_status: Pixels,
}

impl MonitorView {
    pub(crate) fn render_processes(
        &self,
        p: UiPalette,
        viewport_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let row_count = self.display_rows.len();
        let total_proc_count = self.filtered_processes.len();
        let active_proc_count = self
            .filtered_processes
            .iter()
            .filter(|pr| pr.cpu_percent >= 0.05 || pr.total_disk_bytes() > 0)
            .count();
        let selected = self.selected_process().cloned();
        let snap = &self.snapshot;
        let phase = self.scroll_phase();

        let sidebar_w = if self.sidebar_collapsed { 56.0 } else { 206.0 };
        let content_w = (viewport_w - sidebar_w).max(240.0);
        let show_right_panel =
            selected.is_some() || (self.show_pc_panel && viewport_w >= 1120.0);
        let right_panel_w = if show_right_panel {
            if viewport_w < 980.0 { 268.0 } else { 324.0 }
        } else {
            0.0
        };
        let table_w = (content_w - right_panel_w - 28.0).max(200.0);
        let cols = ProcessTableCols {
            show_pid: table_w >= 450.0,
            show_disk: table_w >= 720.0,
            show_sig: self.settings.show_signature_col && table_w >= 660.0,
            show_status: table_w >= 580.0,
            w_pid: px(self.col_widths.proc_pid),
            w_cpu: px(self.col_widths.proc_cpu),
            w_mem: px(self.col_widths.proc_mem),
            w_read: px(self.col_widths.proc_read),
            w_write: px(self.col_widths.proc_write),
            w_sig: px(self.col_widths.proc_sig),
            w_status: px(self.col_widths.proc_status),
        };
        let is_distribution = self.process_view_mode == crate::ProcessViewMode::Distribution;
        let wide_strip = content_w >= 680.0;

        let cpu_series: Vec<f32> = snap
            .history
            .cpu_percent
            .iter()
            .rev()
            .take(60)
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let mem_series: Vec<f32> = snap
            .history
            .memory_percent
            .iter()
            .rev()
            .take(60)
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let disk_rates: Vec<f64> = snap
            .history
            .disk_io_bytes_per_sec
            .iter()
            .rev()
            .take(60)
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let disk_peak = self.smooth_disk_io_peak;
        let disk_series = normalize_rates_with_ceiling(&disk_rates, disk_peak);
        let net_rates: Vec<f64> = snap
            .history
            .net_rx_bytes_per_sec
            .iter()
            .rev()
            .take(60)
            .zip(snap.history.net_tx_bytes_per_sec.iter().rev().take(60))
            .map(|(rx, tx)| rx + tx)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let net_peak = self.smooth_net_peak;
        let net_series = normalize_rates_with_ceiling(&net_rates, net_peak);
        let gpu_series: Vec<f32> = snap
            .history
            .gpu_vram_percent
            .iter()
            .rev()
            .take(60)
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();

        let total_read_bytes: u64 = snap
            .processes
            .iter()
            .map(|pr| pr.disk_read_bytes)
            .fold(0u64, u64::saturating_add);
        let total_write_bytes: u64 = snap
            .processes
            .iter()
            .map(|pr| pr.disk_write_bytes)
            .fold(0u64, u64::saturating_add);

        v_flex()
            .size_full()
            .when(self.settings.show_process_strip, |root| {
                root.child(
                    // Edge-to-edge 5-pane live telemetry strip
                    h_flex()
                        .w_full()
                        .h(px(88.))
                        .flex_shrink_0()
                        .bg(p.card_bg)
                        .border_b_1()
                        .border_color(p.border_subtle)
                        .child(self.edge_strip_pane(
                            "strip-cpu",
                            "CPU",
                            "100%".to_string(),
                            format_percent(snap.cpu_total_percent),
                            format!("{} MHz · {} hilos", snap.cpu_frequency_mhz, snap.logical_cores),
                            cpu_series,
                            p.cpu,
                            phase,
                            PerfSection::Cpu,
                            true,
                            p,
                            cx,
                        ))
                        .child(self.edge_strip_pane(
                            "strip-mem",
                            "Memoria",
                            format_bytes(snap.memory.total_bytes),
                            format!(
                                "{} / {}",
                                format_bytes(snap.memory.used_bytes),
                                format_bytes(snap.memory.total_bytes),
                            ),
                            format_percent(snap.memory.usage_percent()),
                            mem_series,
                            p.memory,
                            phase,
                            PerfSection::Memory,
                            true,
                            p,
                            cx,
                        ))
                        .when(wide_strip, |strip| {
                            strip.child(self.edge_strip_pane(
                                "strip-disk",
                                "Disco",
                                format_rate(disk_peak),
                                format_rate(snap.total_disk_io_bytes_per_sec),
                                format!("{} volumen(es)", snap.disks.len()),
                                disk_series,
                                p.disk,
                                phase,
                                PerfSection::Disks,
                                true,
                                p,
                                cx,
                            ))
                        })
                        .child(self.edge_strip_pane(
                            "strip-net",
                            "Red",
                            format_rate_unit(net_peak, self.settings.net_speed_unit == "Mbps"),
                            format_rate_unit(
                                snap.total_rx_bytes_per_sec + snap.total_tx_bytes_per_sec,
                                self.settings.net_speed_unit == "Mbps",
                            ),
                            format!(
                                "↓ {}  ↑ {}",
                                format_rate_unit(
                                    snap.total_rx_bytes_per_sec,
                                    self.settings.net_speed_unit == "Mbps",
                                ),
                                format_rate_unit(
                                    snap.total_tx_bytes_per_sec,
                                    self.settings.net_speed_unit == "Mbps",
                                )
                            ),
                            net_series,
                            p.network,
                            phase,
                            PerfSection::Network,
                            wide_strip && !snap.gpus.is_empty(),
                            p,
                            cx,
                        ))
                        .when(wide_strip && !snap.gpus.is_empty(), |strip| {
                            if let Some(gpu) = snap.gpus.first() {
                                strip.child(self.edge_strip_pane(
                                    "strip-gpu",
                                    "GPU",
                                    "100%".to_string(),
                                    format_percent(gpu.vram_usage_percent()),
                                    gpu.name.clone(),
                                    gpu_series,
                                    p.gpu,
                                    phase,
                                    PerfSection::Gpu,
                                    false,
                                    p,
                                    cx,
                                ))
                            } else {
                                strip
                            }
                        }),
                )
            })
            .when_some(self.action_feedback.as_ref(), |this, (ok, msg)| {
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
                            Button::new("btn-dismiss-feedback")
                                .xsmall()
                                .ghost()
                                .icon(Icon::new(IconName::X))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.action_feedback = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .overflow_hidden()
                            .child(
                                // Dedicated slim horizontal summary bar above the table header
                                h_flex()
                                    .w_full()
                                    .h(px(30.))
                                    .px_3p5()
                                    .flex_shrink_0()
                                    .bg(p.card_bg)
                                    .border_b_1()
                                    .border_color(p.border_subtle)
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .overflow_hidden()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_2()
                                            .whitespace_nowrap()
                                            .text_xs()
                                            .font_features(tabular_nums())
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py(px(1.))
                                                    .rounded_full()
                                                    .bg(p.surface_elevated)
                                                    .border_1()
                                                    .border_color(p.border_subtle)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text_primary)
                                                    .child(format!("{total_proc_count} procesos")),
                                            )
                                            .child(
                                                div()
                                                    .text_color(p.text_secondary)
                                                    .child(format!("{active_proc_count} activos")),
                                            )
                                            .when(
                                                self.process_view_mode
                                                    == crate::ProcessViewMode::Grouped,
                                                |row| {
                                                    row.child(
                                                        div()
                                                            .text_color(p.text_muted)
                                                            .child(format!("· {row_count} grupos")),
                                                    )
                                                },
                                            ),
                                    )
                                    .when(table_w >= 520.0, |bar| {
                                        bar.child(
                                            h_flex()
                                                .items_center()
                                                .gap_3()
                                                .whitespace_nowrap()
                                                .text_xs()
                                                .font_features(tabular_nums())
                                                .text_color(p.text_muted)
                                                .child(format!(
                                                    "CPU {}",
                                                    format_percent(snap.cpu_total_percent)
                                                ))
                                                .child(format!(
                                                    "RAM {}",
                                                    format_percent(snap.memory.usage_percent())
                                                )),
                                        )
                                    }),
                            )
                            .when(is_distribution, |col| {
                                col.child(
                                    div()
                                        .flex_1()
                                        .min_h_0()
                                        .w_full()
                                        .child(self.render_process_distribution(p, cx)),
                                )
                            })
                            .when(!is_distribution, |col| {
                                col.child(
                                    // 2-line dense column header with live system totals
                                    h_flex()
                                        .w_full()
                                        .h(px(44.))
                                        .pl_3p5()
                                        .pr_4()
                                        .gap_2p5()
                                        .flex_shrink_0()
                                        .bg(p.surface.alpha(0.40))
                                        .border_b_1()
                                        .border_color(p.border_subtle)
                                        .items_center()
                                        .overflow_hidden()
                                        .child(self.two_line_sort_header(
                                            "col-name",
                                            String::new(),
                                            "Nombre",
                                            SortColumn::Name,
                                            true,
                                            None,
                                            false,
                                            p,
                                            cx,
                                        ))
                                        .when(cols.show_pid, |h| {
                                            h.child(
                                                div()
                                                    .relative()
                                                    .w(cols.w_pid)
                                                    .h_full()
                                                    .flex_shrink_0()
                                                    .child(self.two_line_sort_header(
                                                        "col-pid",
                                                        String::new(),
                                                        "PID",
                                                        SortColumn::Pid,
                                                        false,
                                                        Some(cols.w_pid),
                                                        true,
                                                        p,
                                                        cx,
                                                    ))
                                                    .child(self.render_col_resize_handle(
                                                        "proc-rsz-pid",
                                                        ResizableCol::ProcPid,
                                                        true,
                                                        p,
                                                        cx,
                                                    )),
                                            )
                                        })
                                        .child(
                                            div()
                                                .relative()
                                                .w(cols.w_cpu)
                                                .h_full()
                                                .flex_shrink_0()
                                                .child(self.two_line_sort_header(
                                                    "col-cpu",
                                                    format_percent(snap.cpu_total_percent),
                                                    "CPU",
                                                    SortColumn::Cpu,
                                                    false,
                                                    Some(cols.w_cpu),
                                                    true,
                                                    p,
                                                    cx,
                                                ))
                                                .child(self.render_col_resize_handle(
                                                    "proc-rsz-cpu",
                                                    ResizableCol::ProcCpu,
                                                    true,
                                                    p,
                                                    cx,
                                                )),
                                        )
                                        .child(
                                            div()
                                                .relative()
                                                .w(cols.w_mem)
                                                .h_full()
                                                .flex_shrink_0()
                                                .child(self.two_line_sort_header(
                                                    "col-mem",
                                                    format_percent(snap.memory.usage_percent()),
                                                    "Memoria",
                                                    SortColumn::Memory,
                                                    false,
                                                    Some(cols.w_mem),
                                                    true,
                                                    p,
                                                    cx,
                                                ))
                                                .child(self.render_col_resize_handle(
                                                    "proc-rsz-mem",
                                                    ResizableCol::ProcMem,
                                                    true,
                                                    p,
                                                    cx,
                                                )),
                                        )
                                        .when(cols.show_disk, |h| {
                                            h.child(
                                                div()
                                                    .relative()
                                                    .w(cols.w_read)
                                                    .h_full()
                                                    .flex_shrink_0()
                                                    .child(self.two_line_sort_header(
                                                        "col-read",
                                                        format_bytes(total_read_bytes),
                                                        "Lectura",
                                                        SortColumn::DiskRead,
                                                        false,
                                                        Some(cols.w_read),
                                                        true,
                                                        p,
                                                        cx,
                                                    ))
                                                    .child(self.render_col_resize_handle(
                                                        "proc-rsz-read",
                                                        ResizableCol::ProcRead,
                                                        true,
                                                        p,
                                                        cx,
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .relative()
                                                    .w(cols.w_write)
                                                    .h_full()
                                                    .flex_shrink_0()
                                                    .child(self.two_line_sort_header(
                                                        "col-write",
                                                        format_bytes(total_write_bytes),
                                                        "Escritura",
                                                        SortColumn::DiskWrite,
                                                        false,
                                                        Some(cols.w_write),
                                                        true,
                                                        p,
                                                        cx,
                                                    ))
                                                    .child(self.render_col_resize_handle(
                                                        "proc-rsz-write",
                                                        ResizableCol::ProcWrite,
                                                        true,
                                                        p,
                                                        cx,
                                                    )),
                                            )
                                        })
                                        .when(cols.show_sig, |h| {
                                            h.child(
                                                div()
                                                    .relative()
                                                    .w(cols.w_sig)
                                                    .h_full()
                                                    .flex_shrink_0()
                                                    .child(self.two_line_sort_header(
                                                        "col-sig",
                                                        String::new(),
                                                        "Firma digital",
                                                        SortColumn::Signature,
                                                        false,
                                                        Some(cols.w_sig),
                                                        false,
                                                        p,
                                                        cx,
                                                    ))
                                                    .child(self.render_col_resize_handle(
                                                        "proc-rsz-sig",
                                                        ResizableCol::ProcSig,
                                                        true,
                                                        p,
                                                        cx,
                                                    )),
                                            )
                                        })
                                        .when(cols.show_status, |h| {
                                            h.child(
                                                div()
                                                    .relative()
                                                    .w(cols.w_status)
                                                    .h_full()
                                                    .flex_shrink_0()
                                                    .child(self.two_line_sort_header(
                                                        "col-status",
                                                        String::new(),
                                                        "Estado",
                                                        SortColumn::Status,
                                                        false,
                                                        Some(cols.w_status),
                                                        false,
                                                        p,
                                                        cx,
                                                    ))
                                                    .child(self.render_col_resize_handle(
                                                        "proc-rsz-status",
                                                        ResizableCol::ProcStatus,
                                                        true,
                                                        p,
                                                        cx,
                                                    )),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .id("proc-table-hover-area")
                                        .relative()
                                        .w_full()
                                        .flex_1()
                                        .min_h_0()
                                        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                            let was_hovered = this.process_table_hovered;
                                            this.process_table_hovered = *hovered;
                                            if was_hovered
                                                && !*hovered
                                                && this.settings.pause_sort_on_hover
                                            {
                                                this.rebuild_filtered_processes();
                                                cx.notify();
                                            }
                                        }))
                                        .when(row_count == 0, |wrap| {
                                            let has_filter = !self.global_query.trim().is_empty()
                                                || self.active_only;
                                            let cta = if has_filter {
                                                Some(
                                                    Button::new("btn-clear-proc-filters")
                                                        .small()
                                                        .ghost()
                                                        .cursor_pointer()
                                                        .icon(Icon::new(IconName::X))
                                                        .label("Limpiar filtros")
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                this.active_only = false;
                                                                this.global_query.clear();
                                                                this.global_search_input.update(
                                                                    cx,
                                                                    |st, cx| {
                                                                        st.set_value("", window, cx)
                                                                    },
                                                                );
                                                                this.rebuild_all_filters();
                                                                cx.notify();
                                                            },
                                                        ))
                                                        .into_any_element(),
                                                )
                                            } else {
                                                None
                                            };
                                            wrap.child(crate::palette::render_empty_state(
                                                IconName::Search,
                                                if has_filter {
                                                    "Sin procesos coincidentes"
                                                } else {
                                                    "No hay procesos disponibles"
                                                },
                                                if has_filter {
                                                    "Ajusta el texto de búsqueda o desactiva \"Solo activos\" para volver a ver la lista."
                                                } else {
                                                    "Espera un ciclo de muestreo para recibir la telemetría del sistema."
                                                },
                                                p,
                                                cta,
                                            ))
                                        })
                                        .when(row_count > 0, |wrap| {
                                            wrap.child(
                                                uniform_list(
                                                    "processes-list",
                                                    row_count,
                                                    cx.processor(
                                                        move |this,
                                                              range: Range<usize>,
                                                              _window,
                                                              cx| {
                                                            let p = this.palette();
                                                            let total_mem = this
                                                                .snapshot
                                                                .memory
                                                                .total_bytes
                                                                .max(1)
                                                                as f32;

                                                            range
                                                                .map(|idx| {
                                                                    this.render_process_row(
                                                                        idx,
                                                                        &this.display_rows[idx],
                                                                        total_mem,
                                                                        cols,
                                                                        p,
                                                                        cx,
                                                                    )
                                                                })
                                                                .collect()
                                                        },
                                                    ),
                                                )
                                                .track_scroll(&self.process_list_scroll)
                                                .size_full(),
                                            )
                                            .child(Scrollbar::vertical(&self.process_list_scroll))
                                        }),
                                )
                            }),
                    )
                    .when(show_right_panel, |split| {
                        split.child(
                            v_flex()
                                .w(px(right_panel_w))
                                .h_full()
                                .flex_shrink_0()
                                .bg(p.card_bg)
                                .border_l_1()
                                .border_color(p.border_subtle)
                                .p_3()
                                .gap_2p5()
                                .child(match selected {
                                    Some(ref proc_entry) => self
                                        .render_process_inspector(proc_entry, p, cx)
                                        .into_any_element(),
                                    None => self.render_this_pc_panel(p, cx).into_any_element(),
                                }),
                        )
                    }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn edge_strip_pane(
        &self,
        id: &'static str,
        title: &'static str,
        ceiling: String,
        value: String,
        subtitle: String,
        series: Vec<f32>,
        accent: Hsla,
        scroll_phase: f32,
        target_section: PerfSection,
        right_border: bool,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .relative()
            .flex_1()
            .h_full()
            .min_w_0()
            .when(right_border, |el| el.border_r_1().border_color(p.border_subtle))
            .hover(move |s| s.bg(p.surface_hover.alpha(0.45)))
            .cursor_pointer()
            .overflow_hidden()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_perf_section(target_section, cx);
            }))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .pt_4()
                    .opacity(0.85)
                    .child(smooth_area_chart(
                        series,
                        100.0,
                        accent,
                        p.border_subtle,
                        false,
                        1.4,
                        scroll_phase,
                        false,
                    )),
            )
            .child(
                v_flex()
                    .relative()
                    .size_full()
                    .px_3()
                    .py_2()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(div().size(px(6.)).rounded_full().bg(accent))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_primary)
                                            .whitespace_nowrap()
                                            .child(title),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .whitespace_nowrap()
                                    .child(ceiling),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child({
                                let (num_part, unit_part) = split_value_unit(&value);
                                let num_owned = num_part.to_string();
                                let unit_owned = unit_part.map(|u| u.to_string());
                                h_flex()
                                    .items_baseline()
                                    .gap_1()
                                    .font_features(tabular_nums())
                                    .child(
                                        div()
                                            .text_size(px(19.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_primary)
                                            .truncate()
                                            .child(num_owned),
                                    )
                                    .when_some(unit_owned, |row, u| {
                                        row.child(
                                            div()
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(p.text_secondary)
                                                .child(u),
                                        )
                                    })
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .truncate()
                                    .child(subtitle),
                            ),
                    ),
            )
    }

    fn render_process_row(
        &self,
        row_idx: usize,
        row: &ProcessRow,
        total_mem: f32,
        cols: ProcessTableCols,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match row {
            ProcessRow::GroupHeader {
                key,
                name,
                exe_path,
                pids,
                count,
                total_cpu,
                total_mem: grp_mem,
                total_read,
                total_write,
                primary_pid,
                status,
                expanded,
                any_32bit,
                any_hung,
                any_elevated_user,
                sig_status,
                kind,
            } => {
                let is_selected = self.selected_pid == Some(*primary_pid);
                let is_starred = self.starred_processes.contains(&name.to_ascii_lowercase());
                let row_bg = if is_selected {
                    p.surface_selected
                } else {
                    gpui_kit::transparent_black()
                };
                let icon = self.icon_cache.get(exe_path.as_deref());
                let key_for_chevron = key.clone();
                let key_for_row = key.clone();
                let key_for_menu = key.clone();
                let name_for_menu = name.clone();
                let exe_for_menu = exe_path.clone();
                let pids_for_menu = pids.clone();
                let expanded_val = *expanded;
                let pid = *primary_pid;
                let mem_pct = (*grp_mem as f32 / total_mem) * 100.0;
                let show_shield = self.settings.badge_admin_shield
                    && *any_elevated_user
                    && *kind != ProcessKind::WindowsSystem;
                let show_32bit = self.settings.badge_32bit && *any_32bit;
                let show_hung = self.settings.badge_not_responding && *any_hung;
                let show_sig_bad = self.settings.badge_signature
                    && matches!(sig_status, SignatureStatus::Unsigned | SignatureStatus::Invalid);

                let row_h = if self.settings.compact_density {
                    px(26.)
                } else {
                    px(30.)
                };

                h_flex()
                    .id(("proc-grp", row_idx))
                    .relative()
                    .w_full()
                    .h(row_h)
                    .pl_3p5()
                    .pr_4()
                    .gap_2p5()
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
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_process(pid, cx);
                        this.toggle_group_expanded(key_for_row.clone(), cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.select_process(pid, cx);
                            this.open_context_menu(
                                ProcessContextMenu {
                                    position: ev.position,
                                    target_pid: pid,
                                    target_name: name_for_menu.clone(),
                                    exe_path: exe_for_menu.clone(),
                                    group_key: Some(key_for_menu.clone()),
                                    group_pids: pids_for_menu.clone(),
                                    group_expanded: expanded_val,
                                    show_priority_submenu: false,
                                    show_copy_submenu: false,
                                },
                                cx,
                            );
                        }),
                    )
                    .when(is_selected, |el| el.child(selected_accent_bar(p.accent)))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w(px(140.))
                            .gap_1p5()
                            .items_center()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(
                                div()
                                    .id(("grp-chev", row_idx))
                                    .size(px(18.))
                                    .flex_shrink_0()
                                    .rounded(px(4.))
                                    .hover(move |s| s.bg(p.border_strong))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_group_expanded(key_for_chevron.clone(), cx);
                                    }))
                                    .child(
                                        Icon::new(if *expanded {
                                            IconName::ChevronDown
                                        } else {
                                            IconName::ChevronRight
                                        })
                                        .size(px(12.))
                                        .text_color(p.text_muted),
                                    ),
                            )
                            .child(render_process_icon(icon, name, 17.0, p))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(name.clone()),
                            )
                            .when(show_shield, |r| {
                                r.child(
                                    Icon::new(IconName::Shield)
                                        .size(px(11.))
                                        .text_color(p.warning),
                                )
                            })
                            .when(show_32bit, |r| {
                                r.child(inline_badge("32 bits", p.text_secondary, p.surface_elevated))
                            })
                            .when(show_hung, |r| {
                                r.child(inline_badge("No responde", p.danger, p.danger.alpha(0.14)))
                            })
                            .when(show_sig_bad, |r| {
                                let (lbl, fg) = if *sig_status == SignatureStatus::Invalid {
                                    ("Firma no válida", p.danger)
                                } else {
                                    ("Sin firma", p.warning)
                                };
                                r.child(inline_badge(lbl, fg, fg.alpha(0.12)))
                            })
                            .when(is_starred, |r| {
                                r.child(
                                    Icon::new(IconName::Star)
                                        .size(px(11.))
                                        .text_color(p.warning),
                                )
                            })
                            .child(
                                div()
                                    .px_1p5()
                                    .flex_shrink_0()
                                    .rounded(px(4.))
                                    .bg(p.surface_elevated)
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .child(format!("{count}")),
                            ),
                    )
                    .when(cols.show_pid, |r| r.child(pid_cell(cols.w_pid, None, p)))
                    .child(warm_metric_cell(
                        cols.w_cpu,
                        *total_cpu,
                        format_percent(*total_cpu),
                        self.settings.heat_highlighting_enabled,
                        self.settings.threshold_cpu_warn as f32,
                        self.settings.threshold_cpu_crit as f32,
                        p,
                    ))
                    .child(warm_metric_cell(
                        cols.w_mem,
                        (mem_pct * 3.0).clamp(0.0, 100.0),
                        format_bytes(*grp_mem),
                        self.settings.heat_highlighting_enabled,
                        self.settings.threshold_mem_warn as f32,
                        self.settings.threshold_mem_crit as f32,
                        p,
                    ))
                    .when(cols.show_disk, |r| {
                        r.child(io_cell(cols.w_read, *total_read, p))
                            .child(io_cell(cols.w_write, *total_write, p))
                    })
                    .when(cols.show_sig, |r| r.child(sig_cell(cols.w_sig, *sig_status, p)))
                    .when(cols.show_status, |r| r.child(status_cell(cols.w_status, status, p)))
                    .into_any_element()
            }
            ProcessRow::SingleProcess(proc_entry) => {
                self.render_leaf_process_row(proc_entry, false, total_mem, cols, p, cx)
            }
            ProcessRow::GroupChild { proc_entry, .. } => {
                self.render_leaf_process_row(proc_entry, true, total_mem, cols, p, cx)
            }
            ProcessRow::WindowRow { window, parent_pid } => {
                let hwnd = window.hwnd;
                let ppid = *parent_pid;
                let is_hung = window.is_hung;
                let title = window.title.clone();
                let row_h = if self.settings.compact_density {
                    px(24.)
                } else {
                    px(27.)
                };
                h_flex()
                    .id(("win-row", hwnd))
                    .w_full()
                    .h(row_h)
                    .pl_3p5()
                    .pr_4()
                    .gap_2()
                    .bg(p.shell_bg.alpha(0.28))
                    .hover(move |s| s.bg(p.surface_hover))
                    .items_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_process(ppid, cx);
                        focus_window_hwnd(hwnd);
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w(px(140.))
                            .pl_8()
                            .gap_1p5()
                            .items_center()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(
                                Icon::new(IconName::AppWindow)
                                    .size(px(12.))
                                    .text_color(p.accent),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .child(title),
                            )
                            .when(is_hung && self.settings.badge_not_responding, |r| {
                                r.child(inline_badge(
                                    "No responde",
                                    p.danger,
                                    p.danger.alpha(0.14),
                                ))
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_1()
                            .child(
                                Button::new(("win-focus", hwnd))
                                    .xsmall()
                                    .ghost()
                                    .icon(Icon::new(IconName::ExternalLink))
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        focus_window_hwnd(hwnd);
                                    })),
                            )
                            .child(
                                Button::new(("win-min", hwnd))
                                    .xsmall()
                                    .ghost()
                                    .icon(Icon::new(IconName::Minus))
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        minimize_window_hwnd(hwnd);
                                    })),
                            )
                            .child(
                                Button::new(("win-close", hwnd))
                                    .xsmall()
                                    .ghost()
                                    .icon(Icon::new(IconName::X).text_color(p.danger))
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        close_window_hwnd(hwnd);
                                    })),
                            ),
                    )
                    .into_any_element()
            }
            ProcessRow::TreeNode {
                proc_entry,
                depth,
                has_children,
                expanded,
            } => self.render_tree_process_row(
                proc_entry,
                *depth,
                *has_children,
                *expanded,
                total_mem,
                cols,
                p,
                cx,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tree_process_row(
        &self,
        proc_item: &ProcessEntry,
        depth: usize,
        has_children: bool,
        expanded: bool,
        total_mem: f32,
        cols: ProcessTableCols,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pid = proc_item.pid;
        let is_selected = self.selected_pid == Some(pid);
        let is_suspended = self.suspended_pids.contains(&pid);
        let is_efficiency = self.efficiency_pids.contains(&pid);
        let icon = self.icon_cache.get(proc_item.exe_path.as_deref());
        let mem_pct = (proc_item.memory_bytes as f32 / total_mem) * 100.0;
        let name_for_menu = proc_item.name.clone();
        let exe_for_menu = proc_item.exe_path.clone();
        let status_display = if is_suspended {
            "Suspendido"
        } else if is_efficiency {
            "Eficiencia"
        } else {
            proc_item.status.as_str()
        };
        let row_h = if self.settings.compact_density {
            px(26.)
        } else {
            px(30.)
        };
        let indent_px = px(12. + (depth.min(6) as f32) * 16.);

        h_flex()
            .id(("tree-row", pid))
            .relative()
            .w_full()
            .h(row_h)
            .pl_2()
            .pr_4()
            .gap_2p5()
            .bg(if is_selected {
                p.surface_selected
            } else {
                gpui_kit::transparent_black()
            })
            .hover(move |s| {
                s.bg(if is_selected {
                    p.surface_selected
                } else {
                    p.surface_hover
                })
            })
            .items_center()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_process(pid, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.select_process(pid, cx);
                    this.open_context_menu(
                        ProcessContextMenu {
                            position: ev.position,
                            target_pid: pid,
                            target_name: name_for_menu.clone(),
                            exe_path: exe_for_menu.clone(),
                            group_key: None,
                            group_pids: vec![pid],
                            group_expanded: false,
                            show_priority_submenu: false,
                            show_copy_submenu: false,
                        },
                        cx,
                    );
                }),
            )
            .when(is_selected, |el| el.child(selected_accent_bar(p.accent)))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(140.))
                    .pl(indent_px)
                    .gap_1p5()
                    .items_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(if has_children {
                        div()
                            .id(("tree-toggle", pid))
                            .size(px(16.))
                            .flex_shrink_0()
                            .rounded(px(4.))
                            .hover(move |s| s.bg(p.surface_hover))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_tree_node(pid, cx);
                            }))
                            .child(
                                Icon::new(if expanded {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(px(11.))
                                .text_color(p.text_muted),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .w(px(16.))
                            .h(px(16.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(depth > 0, |el| {
                                el.child(
                                    div()
                                        .size(px(3.))
                                        .rounded_full()
                                        .bg(p.border_strong),
                                )
                            })
                            .into_any_element()
                    })
                    .child(render_process_icon(icon, &proc_item.name, 16.0, p))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .whitespace_nowrap()
                            .text_xs()
                            .font_weight(if depth == 0 {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if depth == 0 {
                                p.text_primary
                            } else {
                                p.text_secondary
                            })
                            .child(proc_item.label().to_string()),
                    )
                    .when(
                        self.settings.badge_admin_shield
                            && proc_item.is_elevated_user
                            && proc_item.kind != ProcessKind::WindowsSystem,
                        |r| {
                            r.child(
                                Icon::new(IconName::Shield)
                                    .size(px(11.))
                                    .text_color(p.warning),
                            )
                        },
                    )
                    .when(self.settings.badge_32bit && proc_item.is_32bit, |r| {
                        r.child(inline_badge(
                            "32 bits",
                            p.text_secondary,
                            p.surface_elevated,
                        ))
                    })
                    .when(
                        self.settings.badge_not_responding && proc_item.is_not_responding,
                        |r| r.child(inline_badge("No responde", p.danger, p.danger.alpha(0.14))),
                    )
                    .when(
                        self.settings.badge_signature
                            && matches!(
                                proc_item.signature_status,
                                SignatureStatus::Unsigned | SignatureStatus::Invalid
                            ),
                        |r| {
                            let (lbl, fg) =
                                if proc_item.signature_status == SignatureStatus::Invalid {
                                    ("Firma no válida", p.danger)
                                } else {
                                    ("Sin firma", p.warning)
                                };
                            r.child(inline_badge(lbl, fg, fg.alpha(0.12)))
                        },
                    ),
            )
            .when(cols.show_pid, |r| r.child(pid_cell(cols.w_pid, Some(pid), p)))
            .child(warm_metric_cell(
                cols.w_cpu,
                proc_item.cpu_percent,
                format_percent(proc_item.cpu_percent),
                self.settings.heat_highlighting_enabled,
                self.settings.threshold_cpu_warn as f32,
                self.settings.threshold_cpu_crit as f32,
                p,
            ))
            .child(warm_metric_cell(
                cols.w_mem,
                (mem_pct * 3.0).clamp(0.0, 100.0),
                format_bytes(proc_item.memory_bytes),
                self.settings.heat_highlighting_enabled,
                self.settings.threshold_mem_warn as f32,
                self.settings.threshold_mem_crit as f32,
                p,
            ))
            .when(cols.show_disk, |r| {
                r.child(io_cell(cols.w_read, proc_item.disk_read_bytes, p))
                    .child(io_cell(cols.w_write, proc_item.disk_write_bytes, p))
            })
            .when(cols.show_sig, |r| {
                r.child(sig_cell(cols.w_sig, proc_item.signature_status, p))
            })
            .when(cols.show_status, |r| r.child(status_cell(cols.w_status, status_display, p)))
            .into_any_element()
    }

    fn render_leaf_process_row(
        &self,
        proc_item: &ProcessEntry,
        is_child: bool,
        total_mem: f32,
        cols: ProcessTableCols,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pid = proc_item.pid;
        let is_selected = self.selected_pid == Some(pid);
        let is_starred = self
            .starred_processes
            .contains(&proc_item.name.to_ascii_lowercase());
        let is_suspended = self.suspended_pids.contains(&pid);
        let is_efficiency = self.efficiency_pids.contains(&pid);
        let row_bg = if is_selected {
            p.surface_selected
        } else if is_child {
            p.shell_bg.alpha(0.35)
        } else {
            gpui_kit::transparent_black()
        };
        let icon = self.icon_cache.get(proc_item.exe_path.as_deref());
        let mem_pct = (proc_item.memory_bytes as f32 / total_mem) * 100.0;
        let name_for_menu = proc_item.name.clone();
        let exe_for_menu = proc_item.exe_path.clone();

        let status_display = if is_suspended {
            "Suspendido"
        } else if is_efficiency {
            "Eficiencia"
        } else {
            proc_item.status.as_str()
        };

        let row_h = if self.settings.compact_density {
            px(26.)
        } else {
            px(30.)
        };

        h_flex()
            .id(("proc-row", pid))
            .relative()
            .w_full()
            .h(row_h)
            .pl_3p5()
            .pr_4()
            .gap_2p5()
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
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_process(pid, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.select_process(pid, cx);
                    this.open_context_menu(
                        ProcessContextMenu {
                            position: ev.position,
                            target_pid: pid,
                            target_name: name_for_menu.clone(),
                            exe_path: exe_for_menu.clone(),
                            group_key: None,
                            group_pids: vec![pid],
                            group_expanded: false,
                            show_priority_submenu: false,
                            show_copy_submenu: false,
                        },
                        cx,
                    );
                }),
            )
            .when(is_selected, |el| el.child(selected_accent_bar(p.accent)))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(140.))
                    .gap_2()
                    .items_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when(is_child, |name_col| {
                        name_col.pl_6().child(
                            div()
                                .w(px(2.))
                                .h(px(14.))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(p.border_strong),
                        )
                    })
                    .child(render_process_icon(
                        icon,
                        proc_item.label(),
                        if is_child { 15.0 } else { 17.0 },
                        p,
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .whitespace_nowrap()
                            .text_xs()
                            .font_weight(if is_child {
                                FontWeight::NORMAL
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if is_child {
                                p.text_secondary
                            } else {
                                p.text_primary
                            })
                            .child(proc_item.label().to_string()),
                    )
                    .when(is_child && proc_item.label() != proc_item.name, |r| {
                        r.child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(10.5))
                                .text_color(p.text_muted)
                                .whitespace_nowrap()
                                .child(proc_item.name.clone()),
                        )
                    })
                    .when(
                        self.settings.badge_admin_shield
                            && proc_item.is_elevated_user
                            && proc_item.kind != ProcessKind::WindowsSystem,
                        |r| {
                            r.child(
                                Icon::new(IconName::Shield)
                                    .size(px(11.))
                                    .text_color(p.warning),
                            )
                        },
                    )
                    .when(self.settings.badge_32bit && proc_item.is_32bit, |r| {
                        r.child(inline_badge(
                            "32 bits",
                            p.text_secondary,
                            p.surface_elevated,
                        ))
                    })
                    .when(
                        self.settings.badge_not_responding && proc_item.is_not_responding,
                        |r| r.child(inline_badge("No responde", p.danger, p.danger.alpha(0.14))),
                    )
                    .when(
                        self.settings.badge_signature
                            && matches!(
                                proc_item.signature_status,
                                SignatureStatus::Unsigned | SignatureStatus::Invalid
                            ),
                        |r| {
                            let (lbl, fg) =
                                if proc_item.signature_status == SignatureStatus::Invalid {
                                    ("Firma no válida", p.danger)
                                } else {
                                    ("Sin firma", p.warning)
                                };
                            r.child(inline_badge(lbl, fg, fg.alpha(0.12)))
                        },
                    )
                    .when(is_starred, |r| {
                        r.child(
                            Icon::new(IconName::Star)
                                .size(px(11.))
                                .text_color(p.warning),
                        )
                    }),
            )
            .when(cols.show_pid, |r| r.child(pid_cell(cols.w_pid, Some(pid), p)))
            .child(warm_metric_cell(
                cols.w_cpu,
                proc_item.cpu_percent,
                format_percent(proc_item.cpu_percent),
                self.settings.heat_highlighting_enabled,
                self.settings.threshold_cpu_warn as f32,
                self.settings.threshold_cpu_crit as f32,
                p,
            ))
            .child(warm_metric_cell(
                cols.w_mem,
                (mem_pct * 3.0).clamp(0.0, 100.0),
                format_bytes(proc_item.memory_bytes),
                self.settings.heat_highlighting_enabled,
                self.settings.threshold_mem_warn as f32,
                self.settings.threshold_mem_crit as f32,
                p,
            ))
            .when(cols.show_disk, |r| {
                r.child(io_cell(cols.w_read, proc_item.disk_read_bytes, p))
                    .child(io_cell(cols.w_write, proc_item.disk_write_bytes, p))
            })
            .when(cols.show_sig, |r| {
                r.child(sig_cell(cols.w_sig, proc_item.signature_status, p))
            })
            .when(cols.show_status, |r| r.child(status_cell(cols.w_status, status_display, p)))
            .into_any_element()
    }

    fn render_this_pc_panel(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = &self.snapshot;
        let primary_disk = snap.disks.first();
        let primary_net = snap.networks.first();
        let primary_gpu = snap.gpus.first();

        v_flex()
            .size_full()
            .gap_2p5()
            .when(!self.settings.dismissed_pc_hint, |col| {
                col.child(
                    h_flex()
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .rounded(px(7.))
                        .bg(p.accent.alpha(0.10))
                        .border_1()
                        .border_color(p.accent.alpha(0.28))
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(p.text_secondary)
                                .child("Consejo: usa Ctrl+K para buscar comandos o procesos al instante."),
                        )
                        .child(
                            Button::new("btn-dismiss-pc-hint")
                                .xsmall()
                                .ghost()
                                .icon(Icon::new(IconName::X))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.update_setting(cx, |st| st.dismissed_pc_hint = true);
                                })),
                        ),
                )
            })
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .pb_1()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::Monitor).size(px(16.)).text_color(p.text_primary))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_primary)
                                    .child("Este PC"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_muted)
                            .truncate()
                            .child(snap.host_name.clone()),
                    ),
            )
            .child(self.pc_hardware_card(
                "pc-cpu",
                IconName::Cpu,
                "Procesador",
                snap.cpu_brand.clone(),
                format!(
                    "{} núcleos · {} MHz{}",
                    snap.logical_cores,
                    snap.cpu_frequency_mhz,
                    snap.sensors
                        .cpu_temp_c
                        .map(|t| format!(" · {t:.0} °C"))
                        .unwrap_or_default()
                ),
                p.cpu,
                PerfSection::Cpu,
                p,
                cx,
            ))
            .child(self.pc_hardware_card(
                "pc-mem",
                IconName::MemoryStick,
                "Memoria",
                format_bytes(snap.memory.total_bytes),
                format!(
                    "{} en uso ({})",
                    format_bytes(snap.memory.used_bytes),
                    format_percent(snap.memory.usage_percent())
                ),
                p.memory,
                PerfSection::Memory,
                p,
                cx,
            ))
            .when_some(primary_disk, |col, disk| {
                col.child(self.pc_hardware_card(
                    "pc-disk",
                    IconName::HardDrive,
                    "Almacenamiento",
                    format!(
                        "{} {}",
                        disk.mount_point,
                        if disk.name.is_empty() {
                            "Disco local"
                        } else {
                            &disk.name
                        }
                    ),
                    format!(
                        "{} · {} ({} libres){}",
                        format_bytes(disk.total_bytes),
                        disk.kind,
                        format_bytes(disk.available_bytes),
                        snap.sensors
                            .disk_temp_c
                            .map(|t| format!(" · {t:.0} °C"))
                            .unwrap_or_default()
                    ),
                    p.disk,
                    PerfSection::Disks,
                    p,
                    cx,
                ))
            })
            .when_some(primary_net, |col, net| {
                col.child(self.pc_hardware_card(
                    "pc-net",
                    IconName::Wifi,
                    "Red",
                    net.interface_name.clone(),
                    format!(
                        "↓ {} · ↑ {}",
                        format_rate(net.rx_bytes_per_sec),
                        format_rate(net.tx_bytes_per_sec)
                    ),
                    p.network,
                    PerfSection::Network,
                    p,
                    cx,
                ))
            })
            .when_some(primary_gpu, |col, gpu| {
                col.child(self.pc_hardware_card(
                    "pc-gpu",
                    IconName::Gauge,
                    "Gráficos",
                    gpu.name.clone(),
                    format!(
                        "VRAM {} / {}{}",
                        format_bytes(gpu.vram_used_bytes),
                        format_bytes(gpu.dedicated_vram_bytes),
                        snap.sensors
                            .gpu_temp_c
                            .map(|t| format!(" · {t:.0} °C"))
                            .unwrap_or_default()
                    ),
                    p.gpu,
                    PerfSection::Gpu,
                    p,
                    cx,
                ))
            })
            .child(
                div()
                    .pt_1()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child("Haz clic en un proceso de la tabla para inspeccionarlo o finalizarlo."),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn pc_hardware_card(
        &self,
        id: &'static str,
        icon: IconName,
        category: &'static str,
        title: String,
        detail: String,
        accent: Hsla,
        section: PerfSection,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .id(id)
            .w_full()
            .p_2p5()
            .rounded(px(8.))
            .bg(p.surface)
            .hover(move |s| s.bg(p.surface_elevated).border_color(p.border_strong))
            .border_1()
            .border_color(p.border_subtle)
            .cursor_pointer()
            .items_start()
            .gap_2p5()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_perf_section(section, cx);
            }))
            .child(
                div()
                    .size(px(26.))
                    .flex_shrink_0()
                    .rounded(px(6.))
                    .bg(accent.alpha(0.14))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon).size(px(14.)).text_color(accent)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().text_xs().text_color(p.text_muted).child(category))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(detail),
                    ),
            )
    }

    fn render_process_inspector(
        &self,
        proc_entry: &ProcessEntry,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let icon = self.icon_cache.get(proc_entry.exe_path.as_deref());
        let cpu_series: Vec<f32> = self.selected_proc_cpu_history.iter().copied().collect();
        let cpu_peak = cpu_series.iter().copied().fold(10.0_f32, f32::max);
        let pid = proc_entry.pid;
        let details = self
            .selected_proc_details
            .as_ref()
            .filter(|(p_id, _)| *p_id == pid)
            .map(|(_, d)| d);

        let title = details
            .and_then(|d| d.file_description.clone())
            .unwrap_or_else(|| proc_entry.label().to_string());
        let company = details.and_then(|d| d.company_name.clone());
        let has_exe = proc_entry.exe_path.is_some();
        let is_starred = self
            .starred_processes
            .contains(&proc_entry.name.to_ascii_lowercase());
        let is_suspended = self.suspended_pids.contains(&pid);
        let is_efficiency = self.efficiency_pids.contains(&pid);

        let summary_copy = format!(
            "{} (PID {})\nCPU: {} | RAM: {}\nRuta: {}",
            proc_entry.name,
            pid,
            format_percent(proc_entry.cpu_percent),
            format_bytes(proc_entry.memory_bytes),
            proc_entry.exe_path.as_deref().unwrap_or("—")
        );
        let proc_name_for_star = proc_entry.name.clone();

        v_flex()
            .size_full()
            .justify_between()
            .gap_2p5()
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_start()
                            .gap_2p5()
                            .child(render_process_icon(icon, &proc_entry.name, 34.0, p))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(1.))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_primary)
                                            .truncate()
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_muted)
                                            .truncate()
                                            .child(proc_entry.name.clone()),
                                    )
                                    .when_some(company, |col, comp| {
                                        col.child(
                                            div()
                                                .text_xs()
                                                .text_color(p.text_muted)
                                                .truncate()
                                                .child(comp),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_shrink_0()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(
                                        Button::new("insp-copy")
                                            .xsmall()
                                            .ghost()
                                            .icon(Icon::new(IconName::Copy))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.copy_to_clipboard(
                                                    summary_copy.clone(),
                                                    "Resumen del proceso copiado.".to_string(),
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("insp-close")
                                            .xsmall()
                                            .ghost()
                                            .icon(Icon::new(IconName::X))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.clear_selection(cx);
                                            })),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_1()
                                    .when(has_exe, |row| {
                                        row.child(
                                            Button::new("insp-folder")
                                                .xsmall()
                                                .ghost()
                                                .icon(Icon::new(IconName::FolderOpen))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.reveal_selected_in_explorer(cx);
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("insp-star")
                                            .xsmall()
                                            .ghost()
                                            .icon(
                                                Icon::new(IconName::Star).text_color(if is_starred {
                                                    p.warning
                                                } else {
                                                    p.text_muted
                                                }),
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_starred_process(
                                                    proc_name_for_star.clone(),
                                                    cx,
                                                );
                                            })),
                                    ),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .p_2p5()
                            .rounded(px(8.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .gap_1()
                            .child(div().text_xs().text_color(p.text_muted).child("CPU"))
                            .child(
                                h_flex()
                                    .items_end()
                                    .justify_between()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::BOLD)
                                            .font_features(tabular_nums())
                                            .text_color(p.text_primary)
                                            .child(format_percent(proc_entry.cpu_percent)),
                                    )
                                    .child(
                                        div()
                                            .w(px(52.))
                                            .h(px(16.))
                                            .child(mini_sparkline(cpu_series, cpu_peak, p.cpu)),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .p_2p5()
                            .rounded(px(8.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .gap_1()
                            .child(div().text_xs().text_color(p.text_muted).child("Memoria"))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .font_features(tabular_nums())
                                    .text_color(p.text_primary)
                                    .truncate()
                                    .child(format_bytes(proc_entry.memory_bytes)),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .id("insp-meta-scroll")
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_1p5()
                    .pr_1()
                    .child(
                        div()
                            .pt_1()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Proceso"),
                    )
                    .child(detail_row("PID", pid.to_string(), p))
                    .child(self.render_parent_detail_row(proc_entry.parent_pid, details, p, cx))
                    .child(detail_row(
                        "Procesos secundarios",
                        details
                            .map(|d| d.child_count.to_string())
                            .unwrap_or_else(|| "0".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "Iniciado",
                        details
                            .map(|d| d.started_at.clone())
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "Tiempo en ejecución",
                        format_uptime(proc_entry.run_time_secs),
                        p,
                    ))
                    .child(detail_row(
                        "Nombre de usuario",
                        details
                            .and_then(|d| d.username.clone())
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "Integridad",
                        details
                            .map(|d| d.integrity_level.clone())
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "Arquitectura",
                        details
                            .map(|d| d.architecture.clone())
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "Prioridad",
                        details
                            .map(|d| d.priority_label.clone())
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "Modo de eficiencia",
                        if is_efficiency {
                            "Activado"
                        } else {
                            "Desactivado"
                        }
                        .to_string(),
                        p,
                    ))
                    .child(detail_row(
                        "Suspendido",
                        if is_suspended { "Sí" } else { "No" }.to_string(),
                        p,
                    ))
                    .child(detail_row(
                        "Sesión",
                        details
                            .and_then(|d| d.session_id)
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(
                        div()
                            .pt_2()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Recursos"),
                    )
                    .child(detail_row(
                        "CPU del kernel",
                        details
                            .map(|d| format!("{:.2} s", d.kernel_time_secs))
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "CPU de usuario",
                        details
                            .map(|d| format!("{:.2} s", d.user_time_secs))
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "Subprocesos",
                        details
                            .and_then(|d| d.thread_count)
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "Identificadores",
                        details
                            .and_then(|d| d.handle_count)
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .child(detail_row(
                        "Lectura de disco",
                        format_bytes(proc_entry.disk_read_bytes),
                        p,
                    ))
                    .child(detail_row(
                        "Escritura de disco",
                        format_bytes(proc_entry.disk_write_bytes),
                        p,
                    ))
                    .child(detail_row(
                        "GPU",
                        format_percent(proc_entry.gpu_percent),
                        p,
                    ))
                    .child(
                        div()
                            .pt_2()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Versión y firma"),
                    )
                    .child(detail_row(
                        "Firma digital",
                        proc_entry.signature_status.label().to_string(),
                        p,
                    ))
                    .child(detail_row(
                        "Firmante",
                        proc_entry
                            .signature_signer
                            .clone()
                            .unwrap_or_else(|| "—".to_string()),
                        p,
                    ))
                    .when_some(proc_entry.exe_path.clone(), |col, path| {
                        col.child(detail_row("Ejecutable", path, p))
                    })
                    .when_some(
                        details.and_then(|d| d.affinity_mask.zip(d.system_affinity_mask)),
                        |col, (proc_mask, sys_mask)| {
                            let cores = self.snapshot.logical_cores.clamp(1, 32);
                            col.child(
                                v_flex()
                                    .pt_2p5()
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text_primary)
                                                    .child("Afinidad de CPU"),
                                            )
                                            .child(
                                                div()
                                                    .id("insp-aff-all")
                                                    .text_size(px(10.5))
                                                    .text_color(p.accent)
                                                    .hover(|s| s.underline())
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.set_pid_affinity(pid, sys_mask, cx);
                                                    }))
                                                    .child("Todos"),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .flex_wrap()
                                            .gap_1()
                                            .children((0..cores).filter(|c| (sys_mask & (1usize << c)) != 0).map(|c| {
                                                let bit = 1usize << c;
                                                let enabled = (proc_mask & bit) != 0;
                                                let next_mask = if enabled {
                                                    proc_mask & !bit
                                                } else {
                                                    proc_mask | bit
                                                };
                                                div()
                                                    .id(("insp-cpu-bit", c))
                                                    .min_w(px(24.))
                                                    .h(px(20.))
                                                    .px_1()
                                                    .rounded(px(4.))
                                                    .bg(if enabled {
                                                        p.accent.alpha(0.22)
                                                    } else {
                                                        p.card_bg
                                                    })
                                                    .border_1()
                                                    .border_color(if enabled {
                                                        p.accent.alpha(0.55)
                                                    } else {
                                                        p.border_subtle
                                                    })
                                                    .hover(move |s| s.bg(p.surface_hover))
                                                    .cursor_pointer()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_size(px(10.))
                                                    .font_features(tabular_nums())
                                                    .font_weight(if enabled {
                                                        FontWeight::SEMIBOLD
                                                    } else {
                                                        FontWeight::NORMAL
                                                    })
                                                    .text_color(if enabled {
                                                        p.accent
                                                    } else {
                                                        p.text_muted
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.set_pid_affinity(pid, next_mask, cx);
                                                    }))
                                                    .child(c.to_string())
                                            })),
                                    ),
                            )
                        },
                    )
                    .when(!self.selected_proc_connections.is_empty(), |col| {
                        let conns = self.selected_proc_connections.iter().take(8).cloned().collect::<Vec<_>>();
                        let total = self.selected_proc_connections.len();
                        col.child(
                            v_flex()
                                .pt_2p5()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child(format!("Conexiones de red ({total})")),
                                )
                                .children(conns.into_iter().map(|c| {
                                    div()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(5.))
                                        .bg(p.card_bg)
                                        .border_1()
                                        .border_color(p.border_subtle)
                                        .text_size(px(10.5))
                                        .font_features(tabular_nums())
                                        .text_color(p.text_secondary)
                                        .truncate()
                                        .child(format!(
                                            "{} {}:{} → {}:{} [{}]",
                                            c.protocol.label(),
                                            c.local_addr,
                                            c.local_port,
                                            c.remote_addr,
                                            c.remote_port,
                                            c.state
                                        ))
                                })),
                        )
                    })
                    .when_some(
                        details.filter(|d| !d.loaded_modules.is_empty()),
                        |col, d| {
                            let count = d.loaded_modules.len();
                            let mods = d.loaded_modules.clone();
                            col.child(
                                v_flex()
                                    .pt_2p5()
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .id("insp-mod-toggle")
                                            .items_center()
                                            .justify_between()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.show_inspector_modules = !this.show_inspector_modules;
                                                cx.notify();
                                            }))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text_primary)
                                                    .child(format!("Módulos cargados ({count})")),
                                            )
                                            .child(
                                                Icon::new(if self.show_inspector_modules {
                                                    IconName::ChevronDown
                                                } else {
                                                    IconName::ChevronRight
                                                })
                                                .size(px(12.))
                                                .text_color(p.text_muted),
                                            ),
                                    )
                                    .when(self.show_inspector_modules, |mcol| {
                                        mcol.child(
                                            h_flex()
                                                .w_full()
                                                .flex_wrap()
                                                .gap_1()
                                                .children(mods.into_iter().map(|name| {
                                                    div()
                                                        .px_1p5()
                                                        .py(px(1.))
                                                        .rounded(px(4.))
                                                        .bg(p.card_bg)
                                                        .border_1()
                                                        .border_color(p.border_subtle)
                                                        .text_size(px(10.))
                                                        .text_color(p.text_secondary)
                                                        .child(name)
                                                })),
                                        )
                                    }),
                            )
                        },
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .pt_2()
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .gap_2()
                    .child(
                        div()
                            .id("insp-btn-end-task")
                            .flex_1()
                            .h(px(32.))
                            .rounded(px(6.))
                            .bg(p.danger)
                            .hover(move |s| s.bg(p.danger.alpha(0.88)))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .px_2()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui_kit::white())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.request_terminate_selected(cx);
                            }))
                            .child("Finalizar tarea"),
                    )
                    .child(
                        div()
                            .id("insp-btn-end-tree")
                            .flex_1()
                            .h(px(32.))
                            .rounded(px(6.))
                            .bg(p.surface_elevated)
                            .border_1()
                            .border_color(p.border_strong)
                            .hover(move |s| s.bg(p.surface_hover))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .px_2()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.request_kill_process_tree(pid, cx);
                            }))
                            .child("Finalizar árbol"),
                    ),
            )
    }

    fn render_parent_detail_row(
        &self,
        parent_pid: Option<u32>,
        details: Option<&monitor_core::ProcessDetails>,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let parent_alive = parent_pid.filter(|ppid| {
            self.snapshot
                .processes
                .iter()
                .any(|proc_item| proc_item.pid == *ppid)
        });
        let parent_label = match (parent_pid, details.and_then(|d| d.parent_name.as_deref())) {
            (Some(ppid), Some(name)) => format!("{name} ({ppid})"),
            (Some(ppid), None) => format!("PID {ppid}"),
            (None, _) => "—".to_string(),
        };

        h_flex()
            .w_full()
            .items_start()
            .gap_2()
            .py(px(2.))
            .child(
                div()
                    .w(px(122.))
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child("Proceso padre"),
            )
            .child(match parent_alive {
                Some(ppid) => div()
                    .id("insp-parent-link")
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .font_features(tabular_nums())
                    .text_color(p.accent)
                    .hover(move |s| s.underline())
                    .cursor_pointer()
                    .truncate()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_process(ppid, cx);
                    }))
                    .child(parent_label)
                    .into_any_element(),
                None => div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .font_features(tabular_nums())
                    .text_color(p.text_secondary)
                    .truncate()
                    .child(parent_label)
                    .into_any_element(),
            })
    }

    pub(crate) fn render_context_menu_overlay(
        &self,
        menu: &ProcessContextMenu,
        viewport: Size<Pixels>,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let menu_w = 248.0_f32;
        let est_h = 420.0_f32
            + if menu.show_priority_submenu {
                145.0
            } else {
                0.0
            }
            + if menu.show_copy_submenu { 88.0 } else { 0.0 };
        let vp_w = f32::from(viewport.width).max(320.0);
        let vp_h = f32::from(viewport.height).max(440.0);
        let x = f32::from(menu.position.x).clamp(8.0, (vp_w - menu_w - 8.0).max(8.0));
        let y = f32::from(menu.position.y).clamp(8.0, (vp_h - est_h - 8.0).max(8.0));

        let pid = menu.target_pid;
        let target_name = menu.target_name.clone();
        let group_pids = menu.group_pids.clone();
        let group_count = group_pids.len();
        let is_group = menu.group_key.is_some() && group_count > 1;
        let is_suspended = self.suspended_pids.contains(&pid);
        let is_efficiency = self.efficiency_pids.contains(&pid);
        let is_starred = self
            .starred_processes
            .contains(&target_name.to_ascii_lowercase());
        let has_exe = menu.exe_path.is_some();

        div()
            .id("ctx-menu-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_context_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.close_context_menu(cx);
                }),
            )
            .child(
                v_flex()
                    .id("ctx-menu-card")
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
                        let pids_kill = group_pids.clone();
                        let name_kill = target_name.clone();
                        let label = if is_group {
                            format!("Finalizar los {group_count} procesos")
                        } else {
                            "Finalizar proceso".to_string()
                        };
                        ctx_menu_row(
                            "ctx-end-task",
                            IconName::CircleX,
                            label,
                            Some("Del"),
                            true,
                            false,
                            None,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if is_group {
                                this.request_kill_group_processes(
                                    pids_kill.clone(),
                                    name_kill.clone(),
                                    cx,
                                );
                            } else {
                                this.request_terminate_pid(pid, false, cx);
                            }
                        }))
                    })
                    .when(!is_group, |card| {
                        card.child(
                            ctx_menu_row(
                                "ctx-end-tree",
                                IconName::OctagonX,
                                "Finalizar árbol de procesos".to_string(),
                                None,
                                true,
                                false,
                                None,
                                p,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.request_kill_process_tree(pid, cx);
                            })),
                        )
                    })
                    .child(ctx_menu_divider(p))
                    .child(
                        ctx_menu_row(
                            "ctx-suspend",
                            if is_suspended {
                                IconName::Play
                            } else {
                                IconName::Pause
                            },
                            if is_suspended {
                                "Reanudar proceso"
                            } else {
                                "Suspender proceso"
                            }
                            .to_string(),
                            None,
                            false,
                            is_suspended,
                            None,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_suspend_process(pid, cx);
                        })),
                    )
                    .child(
                        ctx_menu_row(
                            "ctx-efficiency",
                            IconName::Leaf,
                            "Modo de eficiencia".to_string(),
                            None,
                            false,
                            is_efficiency,
                            None,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_efficiency_mode(pid, cx);
                        })),
                    )
                    .child(
                        ctx_menu_row(
                            "ctx-priority-toggle",
                            IconName::Gauge,
                            "Prioridad".to_string(),
                            None,
                            false,
                            false,
                            Some(if menu.show_priority_submenu {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            }),
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(m) = this.context_menu.as_mut() {
                                m.show_priority_submenu = !m.show_priority_submenu;
                                m.show_copy_submenu = false;
                            }
                            cx.notify();
                        })),
                    )
                    .when(menu.show_priority_submenu, |card| {
                        card.child(
                            v_flex()
                                .w_full()
                                .pl_6()
                                .pr_1()
                                .py_0p5()
                                .bg(p.canvas_bg.alpha(0.42))
                                .children(
                                    [
                                        ProcessPriority::Idle,
                                        ProcessPriority::BelowNormal,
                                        ProcessPriority::Normal,
                                        ProcessPriority::AboveNormal,
                                        ProcessPriority::High,
                                    ]
                                    .into_iter()
                                    .map(|prio| {
                                        div()
                                            .id(("ctx-prio", prio as usize))
                                            .w_full()
                                            .px_2p5()
                                            .py_1()
                                            .rounded(px(4.))
                                            .hover(move |s| s.bg(p.surface_hover))
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(p.text_primary)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.set_pid_priority(pid, prio, cx);
                                            }))
                                            .child(prio.label())
                                    }),
                                ),
                        )
                    })
                    .child(ctx_menu_divider(p))
                    .child({
                        let star_name = target_name.clone();
                        ctx_menu_row(
                            "ctx-star",
                            IconName::Star,
                            if is_starred {
                                "Quitar de destacados"
                            } else {
                                "Añadir a destacados"
                            }
                            .to_string(),
                            None,
                            false,
                            is_starred,
                            None,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_starred_process(star_name.clone(), cx);
                        }))
                    })
                    .when_some(menu.group_key.clone(), |card, gkey| {
                        let expanded = menu.group_expanded;
                        card.child(
                            ctx_menu_row(
                                "ctx-expand",
                                if expanded {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                },
                                if expanded { "Contraer" } else { "Expandir" }.to_string(),
                                None,
                                false,
                                false,
                                None,
                                p,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.context_menu = None;
                                this.toggle_group_expanded(gkey.clone(), cx);
                            })),
                        )
                    })
                    .child(ctx_menu_divider(p))
                    .child({
                        let exe_for_open = menu.exe_path.clone();
                        let row = ctx_menu_row(
                            "ctx-open-loc",
                            IconName::FolderOpen,
                            "Abrir ubicación del archivo".to_string(),
                            None,
                            false,
                            false,
                            None,
                            p,
                        );
                        if has_exe {
                            row.on_click(cx.listener(move |this, _, _, cx| {
                                this.context_menu = None;
                                if let Some(path) = exe_for_open.as_deref()
                                    && let Err(err) = monitor_core::reveal_in_explorer(path)
                                {
                                    this.action_feedback = Some((false, err.to_string()));
                                }
                                cx.notify();
                            }))
                        } else {
                            row.opacity(0.45)
                        }
                    })
                    .child(
                        ctx_menu_row(
                            "ctx-copy-toggle",
                            IconName::Copy,
                            "Copiar".to_string(),
                            None,
                            false,
                            false,
                            Some(if menu.show_copy_submenu {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            }),
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(m) = this.context_menu.as_mut() {
                                m.show_copy_submenu = !m.show_copy_submenu;
                                m.show_priority_submenu = false;
                            }
                            cx.notify();
                        })),
                    )
                    .when(menu.show_copy_submenu, |card| {
                        let copy_name = target_name.clone();
                        let copy_pid = pid.to_string();
                        let copy_exe = menu.exe_path.clone();
                        card.child(
                            v_flex()
                                .w_full()
                                .pl_6()
                                .pr_1()
                                .py_0p5()
                                .bg(p.canvas_bg.alpha(0.42))
                                .child(
                                    div()
                                        .id("ctx-copy-name")
                                        .w_full()
                                        .px_2p5()
                                        .py_1()
                                        .rounded(px(4.))
                                        .hover(move |s| s.bg(p.surface_hover))
                                        .cursor_pointer()
                                        .text_xs()
                                        .text_color(p.text_primary)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.copy_to_clipboard(
                                                copy_name.clone(),
                                                "Nombre copiado al portapapeles.".to_string(),
                                                cx,
                                            );
                                        }))
                                        .child("Copiar nombre"),
                                )
                                .child(
                                    div()
                                        .id("ctx-copy-pid")
                                        .w_full()
                                        .px_2p5()
                                        .py_1()
                                        .rounded(px(4.))
                                        .hover(move |s| s.bg(p.surface_hover))
                                        .cursor_pointer()
                                        .text_xs()
                                        .text_color(p.text_primary)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.copy_to_clipboard(
                                                copy_pid.clone(),
                                                format!("PID {pid} copiado."),
                                                cx,
                                            );
                                        }))
                                        .child("Copiar PID"),
                                )
                                .when_some(copy_exe, |sub, path| {
                                    sub.child(
                                        div()
                                            .id("ctx-copy-path")
                                            .w_full()
                                            .px_2p5()
                                            .py_1()
                                            .rounded(px(4.))
                                            .hover(move |s| s.bg(p.surface_hover))
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(p.text_primary)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.copy_to_clipboard(
                                                    path.clone(),
                                                    "Ruta del ejecutable copiada.".to_string(),
                                                    cx,
                                                );
                                            }))
                                            .child("Copiar ruta"),
                                    )
                                }),
                        )
                    })
                    .child(
                        ctx_menu_row(
                            "ctx-details",
                            IconName::Info,
                            "Detalles".to_string(),
                            Some("Enter"),
                            false,
                            false,
                            None,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.jump_to_process_details(pid, cx);
                        })),
                    ),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn two_line_sort_header(
        &self,
        id: &'static str,
        top_value: String,
        label: &'static str,
        col: SortColumn,
        flex_grow: bool,
        width: Option<Pixels>,
        align_right: bool,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_sorted = self.sort_by == col;

        let mut el = v_flex()
            .id(id)
            .justify_center()
            .gap(px(1.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_sort(col, cx);
            }))
            .child(
                div()
                    .h(px(14.))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(tabular_nums())
                    .text_color(p.text_primary)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .when(align_right, |d| d.flex().justify_end())
                    .child(top_value),
            )
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .when(align_right, |r| r.justify_end())
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_sorted {
                        p.text_primary
                    } else {
                        p.text_muted
                    })
                    .child(label)
                    .when(is_sorted, |r| {
                        let icon = match self.sort_order {
                            SortOrder::Ascending => IconName::ChevronUp,
                            SortOrder::Descending => IconName::ChevronDown,
                        };
                        r.child(Icon::new(icon).size(px(11.)).text_color(p.accent))
                    }),
            );

        if flex_grow {
            el = el.flex_1().min_w(px(140.)).overflow_hidden();
        } else if let Some(w) = width {
            el = el.w(w).flex_shrink_0().overflow_hidden();
            if !align_right {
                el = el.pl_2();
            }
        }
        el
    }
}

fn selected_accent_bar(color: Hsla) -> impl IntoElement {
    div()
        .absolute()
        .left_0()
        .top(px(4.))
        .bottom(px(4.))
        .w(px(3.))
        .rounded_r(px(2.))
        .bg(color)
}

fn pid_cell(width: Pixels, pid: Option<u32>, p: UiPalette) -> impl IntoElement {
    h_flex()
        .w(width)
        .flex_shrink_0()
        .justify_end()
        .text_xs()
        .font_features(tabular_nums())
        .text_color(p.text_muted)
        .child(match pid {
            Some(v) => v.to_string(),
            None => "—".to_string(),
        })
}

fn warm_metric_cell(
    width: Pixels,
    intensity_pct: f32,
    label: String,
    heat_enabled: bool,
    warn_threshold: f32,
    crit_threshold: f32,
    p: UiPalette,
) -> impl IntoElement {
    let bg = if !heat_enabled {
        None
    } else if intensity_pct >= crit_threshold {
        Some(p.danger.alpha(0.24))
    } else if intensity_pct >= warn_threshold {
        Some(p.warning.alpha(0.22))
    } else {
        warm_cell_bg(intensity_pct, p)
    };
    let hot = heat_enabled && intensity_pct >= 0.8;

    h_flex()
        .w(width)
        .h(px(24.))
        .flex_shrink_0()
        .justify_end()
        .items_center()
        .px_2()
        .rounded(px(4.))
        .when_some(bg, |el, color| el.bg(color))
        .text_xs()
        .font_weight(if hot {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .font_features(tabular_nums())
        .text_color(if heat_enabled && intensity_pct >= crit_threshold {
            p.danger
        } else if heat_enabled && intensity_pct >= warn_threshold {
            p.warning
        } else if hot {
            p.text_primary
        } else {
            p.text_secondary
        })
        .child(label)
}

fn io_cell(width: Pixels, bytes: u64, p: UiPalette) -> impl IntoElement {
    let active = bytes >= 1024 * 64;
    h_flex()
        .w(width)
        .h(px(24.))
        .flex_shrink_0()
        .justify_end()
        .items_center()
        .px_1p5()
        .rounded(px(4.))
        .when(active, |el| el.bg(p.heat_cell.alpha(0.14)))
        .text_xs()
        .font_features(tabular_nums())
        .text_color(if bytes == 0 {
            p.text_muted
        } else if active {
            p.text_primary
        } else {
            p.text_secondary
        })
        .child(if bytes == 0 {
            "0".to_string()
        } else {
            format_bytes(bytes)
        })
}

fn status_cell(width: Pixels, status: &str, p: UiPalette) -> impl IntoElement {
    let status_dot_color = match status {
        "En ejecución" => p.success,
        "Detenido" | "Zombi" => p.warning,
        _ => p.text_muted,
    };

    h_flex()
        .w(width)
        .flex_shrink_0()
        .pl_2()
        .gap_1p5()
        .items_center()
        .overflow_hidden()
        .child(
            div()
                .size(px(5.5))
                .flex_shrink_0()
                .rounded_full()
                .bg(status_dot_color),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(p.text_secondary)
                .child(status.to_string()),
        )
}

fn detail_row(label: &'static str, value: String, p: UiPalette) -> impl IntoElement {
    h_flex()
        .w_full()
        .items_start()
        .gap_2()
        .py(px(2.))
        .child(
            div()
                .w(px(122.))
                .flex_shrink_0()
                .text_xs()
                .text_color(p.text_muted)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .font_features(tabular_nums())
                .text_color(p.text_primary)
                .truncate()
                .child(value),
        )
}

#[allow(clippy::too_many_arguments)]
fn ctx_menu_row(
    id: &'static str,
    icon: IconName,
    label: String,
    shortcut: Option<&'static str>,
    danger: bool,
    checked: bool,
    trailing_icon: Option<IconName>,
    p: UiPalette,
) -> Stateful<Div> {
    let icon_color = if danger {
        p.danger
    } else if checked {
        p.accent
    } else {
        p.text_secondary
    };
    let text_color = if danger { p.danger } else { p.text_primary };

    h_flex()
        .id(id)
        .w_full()
        .h(px(30.))
        .px_2p5()
        .rounded(px(5.))
        .hover(move |s| {
            s.bg(if danger {
                p.danger.alpha(0.14)
            } else {
                p.surface_hover
            })
        })
        .cursor_pointer()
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
                    Icon::new(icon)
                        .size(px(14.))
                        .text_color(icon_color),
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
        .when(checked, |row| {
            row.child(Icon::new(IconName::Check).size(px(12.)).text_color(p.accent))
        })
        .when_some(shortcut, |row, hint| {
            row.child(
                div()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child(hint),
            )
        })
        .when_some(trailing_icon, |row, chev| {
            row.child(
                Icon::new(chev)
                    .size(px(12.))
                    .text_color(p.text_muted),
            )
        })
}

fn ctx_menu_divider(p: UiPalette) -> impl IntoElement {
    div()
        .w_full()
        .h(px(1.))
        .my_1()
        .bg(p.border_subtle)
}

fn inline_badge(label: &'static str, fg: Hsla, bg: Hsla) -> impl IntoElement {
    div()
        .px_1p5()
        .py(px(0.5))
        .flex_shrink_0()
        .rounded(px(4.))
        .bg(bg)
        .text_size(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .whitespace_nowrap()
        .child(label)
}

fn sig_cell(width: Pixels, status: SignatureStatus, p: UiPalette) -> impl IntoElement {
    let color = match status {
        SignatureStatus::Valid => p.success,
        SignatureStatus::Unsigned => p.warning,
        SignatureStatus::Invalid => p.danger,
        SignatureStatus::Pending => p.text_muted,
    };
    div()
        .w(width)
        .flex_shrink_0()
        .pl_2()
        .text_xs()
        .truncate()
        .text_color(color)
        .child(status.label())
}
