use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::PowerPlanPreset;
use monitor_core::format::{
    format_bytes, format_percent, format_rate, format_rate_unit, format_uptime,
};

use crate::charts::{
    mini_sparkline, normalize_rates_with_ceiling, radial_gauge_ring, smooth_area_chart,
};
use crate::icon_cache::render_process_icon;
use crate::palette::{UiPalette, card_shadow, split_value_unit, tabular_nums};
use crate::{HistoryMetric, MonitorTab, MonitorView, PerfSection};

impl MonitorView {
    #[inline(never)]
    pub(crate) fn render_dashboard(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let header = self.render_dashboard_header(p, cx);
        let hero = self.render_dashboard_hero_row(p, cx);
        let telemetry = self.render_dashboard_telemetry_row(p, cx);
        let actions = self.render_dashboard_actions_row(p, cx);

        v_flex()
            .id("dashboard-scroll")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .gap_3p5()
            .child(header)
            .child(hero)
            .child(telemetry)
            .child(actions)
            .into_any_element()
    }

    #[inline(never)]
    fn render_dashboard_header(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let snap = &self.snapshot;

        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .gap_0p5()
                    .min_w_0()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_primary)
                                    .child("Glass Command Center"),
                            )
                            .child(
                                h_flex()
                                    .h(px(20.))
                                    .px_2()
                                    .rounded_full()
                                    .bg(p.accent.alpha(0.14))
                                    .border_1()
                                    .border_color(p.accent.alpha(0.32))
                                    .items_center()
                                    .gap_1()
                                    .child(div().size(px(5.)).rounded_full().bg(p.success))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.accent)
                                            .child(self.active_power_plan.label()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(format!(
                                "{} · {} · Encendido {}",
                                snap.host_name,
                                snap.os_name,
                                format_uptime(snap.uptime_secs)
                            )),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        Button::new("dash-op-cycle")
                            .small()
                            .secondary()
                            .icon(Icon::new(IconName::Sparkles))
                            .label(format!("{}%", self.glass_opacity))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cycle_glass_opacity(cx);
                            })),
                    )
                    .child(
                        Button::new("dash-backdrop-pill")
                            .small()
                            .secondary()
                            .icon(Icon::new(IconName::Layers))
                            .label(self.backdrop_mode.label())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cycle_backdrop(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_dashboard_hero_row(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let snap = &self.snapshot;
        let sens = &snap.sensors;
        let is_mbps = self.settings.net_speed_unit == "Mbps";

        let cpu_pct = snap.cpu_total_percent;
        let mem_pct = snap.memory.usage_percent();
        let gpu_pct = sens
            .gpu_util_percent
            .map(|v| v as f32)
            .or_else(|| snap.gpus.first().map(|g| g.vram_usage_percent()))
            .unwrap_or(0.0);
        let gpu_name = snap
            .gpus
            .first()
            .map(|g| g.name.clone())
            .unwrap_or_else(|| "Sin GPU dedicada".to_string());

        let cpu_temp_str = sens
            .cpu_temp_c
            .map(|t| format!("{t:.0}°C"))
            .unwrap_or_else(|| "—".to_string());
        let gpu_temp_str = sens
            .gpu_temp_c
            .map(|t| format!("{t:.0}°C"))
            .unwrap_or_else(|| "—".to_string());
        let nvme_temp_str = self
            .disk_smart
            .as_ref()
            .and_then(|s| s.composite_temp_c())
            .map(|t| format!("{t:.0}°C"))
            .unwrap_or_else(|| format!("{} disco(s)", snap.disks.len()));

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
        let disk_series = normalize_rates_with_ceiling(&disk_rates, self.smooth_disk_io_peak);
        let net_rates: Vec<f64> = snap
            .history
            .net_rx_bytes_per_sec
            .iter()
            .rev()
            .take(60)
            .zip(snap.history.net_tx_bytes_per_sec.iter().rev().take(60))
            .map(|(r, t)| r + t)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let net_series = normalize_rates_with_ceiling(&net_rates, self.smooth_net_peak);

        h_flex()
            .w_full()
            .gap_3()
            .child(self.dashboard_radial_card(
                "dash-cpu",
                "CPU",
                IconName::Cpu,
                cpu_pct,
                format_percent(cpu_pct),
                format!(
                    "{:.2} GHz · {} hilos",
                    snap.cpu_frequency_mhz as f32 / 1000.0,
                    snap.logical_cores
                ),
                format!("Temp: {cpu_temp_str}"),
                p.cpu,
                PerfSection::Cpu,
                p,
                cx,
            ))
            .child(self.dashboard_radial_card(
                "dash-mem",
                "Memoria RAM",
                IconName::MemoryStick,
                mem_pct,
                format_percent(mem_pct),
                format!(
                    "{} / {}",
                    format_bytes(snap.memory.used_bytes),
                    format_bytes(snap.memory.total_bytes)
                ),
                format!("Libre: {}", format_bytes(snap.memory.available_bytes)),
                p.memory,
                PerfSection::Memory,
                p,
                cx,
            ))
            .child(self.dashboard_radial_card(
                "dash-gpu",
                "GPU",
                IconName::Monitor,
                gpu_pct,
                format_percent(gpu_pct),
                gpu_name,
                format!("Temp: {gpu_temp_str}"),
                p.gpu,
                PerfSection::Gpu,
                p,
                cx,
            ))
            .child(self.dashboard_io_net_card(
                format_rate(snap.total_disk_io_bytes_per_sec),
                nvme_temp_str,
                disk_series,
                format_rate_unit(snap.total_rx_bytes_per_sec, is_mbps),
                format_rate_unit(snap.total_tx_bytes_per_sec, is_mbps),
                net_series,
                p,
                cx,
            ))
            .into_any_element()
    }

    #[inline(never)]
    fn render_dashboard_telemetry_row(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let chart_card = self.render_dashboard_chart_card(p, cx);
        let top_card = self.render_dashboard_top_procs_card(p, cx);

        h_flex()
            .w_full()
            .min_h(px(290.))
            .gap_3()
            .child(chart_card)
            .child(top_card)
            .into_any_element()
    }

    #[inline(never)]
    fn render_dashboard_chart_card(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let snap = &self.snapshot;
        let sens = &snap.sensors;
        let phase = self.scroll_phase();
        let is_mbps = self.settings.net_speed_unit == "Mbps";

        let cpu_pct = snap.cpu_total_percent;
        let mem_pct = snap.memory.usage_percent();
        let gpu_pct = sens
            .gpu_util_percent
            .map(|v| v as f32)
            .or_else(|| snap.gpus.first().map(|g| g.vram_usage_percent()))
            .unwrap_or(0.0);

        let (chart_data, chart_color, chart_title, chart_peak_label, chart_now_label) =
            match self.dashboard_chart_metric {
                HistoryMetric::Cpu => (
                    snap.history
                        .cpu_percent
                        .iter()
                        .rev()
                        .take(60)
                        .copied()
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect(),
                    p.cpu,
                    "Uso de CPU (60 s)",
                    "100%".to_string(),
                    format_percent(cpu_pct),
                ),
                HistoryMetric::Memory => (
                    snap.history
                        .memory_percent
                        .iter()
                        .rev()
                        .take(60)
                        .copied()
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect(),
                    p.memory,
                    "Memoria en uso (60 s)",
                    format_bytes(snap.memory.total_bytes),
                    format_percent(mem_pct),
                ),
                HistoryMetric::Disk => {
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
                    (
                        normalize_rates_with_ceiling(&disk_rates, self.smooth_disk_io_peak),
                        p.disk,
                        "Actividad de Disco I/O (60 s)",
                        format_rate(self.smooth_disk_io_peak),
                        format_rate(snap.total_disk_io_bytes_per_sec),
                    )
                }
                HistoryMetric::Network => {
                    let net_rates: Vec<f64> = snap
                        .history
                        .net_rx_bytes_per_sec
                        .iter()
                        .rev()
                        .take(60)
                        .zip(snap.history.net_tx_bytes_per_sec.iter().rev().take(60))
                        .map(|(r, t)| r + t)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    (
                        normalize_rates_with_ceiling(&net_rates, self.smooth_net_peak),
                        p.network,
                        "Tráfico de Red total (60 s)",
                        format_rate_unit(self.smooth_net_peak, is_mbps),
                        format_rate_unit(
                            snap.total_rx_bytes_per_sec + snap.total_tx_bytes_per_sec,
                            is_mbps,
                        ),
                    )
                }
                HistoryMetric::Gpu => {
                    let series = if snap.history.gpu_util_percent.is_empty() {
                        snap.history
                            .gpu_vram_percent
                            .iter()
                            .rev()
                            .take(60)
                            .copied()
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect()
                    } else {
                        snap.history
                            .gpu_util_percent
                            .iter()
                            .rev()
                            .take(60)
                            .copied()
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect()
                    };
                    (
                        series,
                        p.gpu,
                        "Carga de GPU (60 s)",
                        "100%".to_string(),
                        format_percent(gpu_pct),
                    )
                }
            };

        let (min_val, avg_val, max_val) = if chart_data.is_empty() {
            (0.0, 0.0, 0.0)
        } else {
            let mut min_v = f32::MAX;
            let mut max_v = f32::MIN;
            let mut sum = 0.0_f32;
            for &v in &chart_data {
                if v < min_v {
                    min_v = v;
                }
                if v > max_v {
                    max_v = v;
                }
                sum += v;
            }
            (min_v, sum / chart_data.len() as f32, max_v)
        };

        v_flex()
            .flex_1()
            .min_w_0()
            .h(px(300.))
            .p_4()
            .rounded(px(14.))
            .bg(p.surface)
            .border_1()
            .border_color(p.card_border)
            .shadow(card_shadow(p.is_dark))
            .gap_2p5()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(div().size(px(8.)).rounded_full().bg(chart_color))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(chart_title),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .font_features(tabular_nums())
                                    .text_color(chart_color)
                                    .child(chart_now_label),
                            ),
                    )
                    .child(
                        h_flex()
                            .p(px(2.))
                            .rounded(px(7.))
                            .bg(p.card_bg)
                            .border_1()
                            .border_color(p.card_border)
                            .gap(px(2.))
                            .children(HistoryMetric::all().into_iter().map(|m| {
                                let active = self.dashboard_chart_metric == m;
                                div()
                                    .id(("dash-metric", m as usize))
                                    .px_2()
                                    .py(px(3.))
                                    .rounded(px(5.))
                                    .bg(if active {
                                        p.accent.alpha(0.18)
                                    } else {
                                        transparent_black()
                                    })
                                    .hover(move |s| s.bg(p.surface_hover))
                                    .cursor_pointer()
                                    .text_size(px(11.))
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
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.dashboard_chart_metric = m;
                                        cx.notify();
                                    }))
                                    .child(m.label())
                            })),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .min_h(px(160.))
                    .rounded(px(10.))
                    .bg(p.plot_bg)
                    .border_1()
                    .border_color(p.plot_border)
                    .overflow_hidden()
                    .child(smooth_area_chart(
                        chart_data,
                        100.0,
                        chart_color,
                        p.grid_line,
                        self.settings.show_chart_grid,
                        2.1,
                        phase,
                        true,
                    )),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .font_features(tabular_nums())
                    .text_color(p.text_muted)
                    .child(format!("Escala máxima: {chart_peak_label}"))
                    .child(
                        h_flex()
                            .gap_4()
                            .child(format!("Mín: {min_val:.0}%"))
                            .child(format!("Prom: {avg_val:.0}%"))
                            .child(format!("Pico: {max_val:.0}%")),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_dashboard_top_procs_card(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let mut top_procs: Vec<&monitor_core::ProcessEntry> =
            self.snapshot.processes.iter().collect();
        top_procs.sort_by(|a, b| {
            b.cpu_percent
                .total_cmp(&a.cpu_percent)
                .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
        });
        top_procs.truncate(6);

        v_flex()
            .w(px(360.))
            .flex_shrink_0()
            .h(px(300.))
            .p_4()
            .rounded(px(14.))
            .bg(p.surface)
            .border_1()
            .border_color(p.card_border)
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
                            .gap_1p5()
                            .child(
                                Icon::new(IconName::Activity)
                                    .size(px(14.))
                                    .text_color(p.accent),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("Top procesos activos"),
                            ),
                    )
                    .child(
                        div()
                            .id("dash-view-all-procs")
                            .text_xs()
                            .text_color(p.accent)
                            .hover(|s| s.underline())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set_tab(MonitorTab::Processes, cx);
                            }))
                            .child("Ver todos →"),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .w_full()
                    .gap_1()
                    .children(top_procs.into_iter().map(|proc_item| {
                        let pid = proc_item.pid;
                        let img = self.icon_cache.get(proc_item.exe_path.as_deref());
                        h_flex()
                            .id(("dash-top-proc", pid as usize))
                            .w_full()
                            .h(px(36.))
                            .px_2()
                            .rounded(px(8.))
                            .bg(p.card_bg)
                            .border_1()
                            .border_color(p.border_subtle)
                            .hover(move |s| s.bg(p.surface_hover))
                            .cursor_pointer()
                            .items_center()
                            .gap_2()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.active_tab = MonitorTab::Processes;
                                this.select_process(pid, cx);
                            }))
                            .child(render_process_icon(img, proc_item.label(), 18.0, p))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_primary)
                                            .truncate()
                                            .child(proc_item.label().to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .font_features(tabular_nums())
                                            .text_color(p.text_muted)
                                            .child(format!("PID {pid}")),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(48.))
                                    .text_right()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .font_features(tabular_nums())
                                    .text_color(if proc_item.cpu_percent >= 20.0 {
                                        p.warning
                                    } else {
                                        p.cpu
                                    })
                                    .child(format_percent(proc_item.cpu_percent)),
                            )
                            .child(
                                div()
                                    .w(px(62.))
                                    .text_right()
                                    .text_size(px(11.))
                                    .font_features(tabular_nums())
                                    .text_color(p.text_secondary)
                                    .child(format_bytes(proc_item.memory_bytes)),
                            )
                            .child(
                                div()
                                    .id(("dash-kill-proc", pid as usize))
                                    .size(px(22.))
                                    .rounded(px(5.))
                                    .hover(move |s| s.bg(p.danger.alpha(0.18)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.request_terminate_pid(pid, false, cx);
                                    }))
                                    .child(
                                        Icon::new(IconName::X)
                                            .size(px(11.))
                                            .text_color(p.text_muted),
                                    ),
                            )
                    })),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_dashboard_actions_row(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let hud_on = self.settings.desktop_widget_enabled;
        let tb_on = self.settings.taskbar_monitor_enabled;

        v_flex()
            .w_full()
            .p_4()
            .rounded(px(14.))
            .bg(p.surface)
            .border_1()
            .border_color(p.card_border)
            .shadow(card_shadow(p.is_dark))
            .gap_2p5()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(IconName::Sparkles)
                                    .size(px(14.))
                                    .text_color(p.accent),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("Acciones rápidas del sistema"),
                            ),
                    )
                    .when_some(self.action_feedback.as_ref(), |row, (ok, msg)| {
                        row.child(
                            div()
                                .text_xs()
                                .text_color(if *ok { p.success } else { p.danger })
                                .child(msg.clone()),
                        )
                    }),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2p5()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().text_color(p.text_muted).child("Energía:"))
                            .child(
                                h_flex()
                                    .p(px(2.))
                                    .rounded(px(8.))
                                    .bg(p.card_bg)
                                    .border_1()
                                    .border_color(p.card_border)
                                    .gap(px(2.))
                                    .children(
                                        [
                                            PowerPlanPreset::PowerSaver,
                                            PowerPlanPreset::Balanced,
                                            PowerPlanPreset::HighPerformance,
                                        ]
                                        .into_iter()
                                        .map(|plan| {
                                            let active = self.active_power_plan == plan;
                                            div()
                                                .id(("dash-pwr", plan as usize))
                                                .px_2p5()
                                                .py_1()
                                                .rounded(px(6.))
                                                .bg(if active {
                                                    p.accent.alpha(0.20)
                                                } else {
                                                    transparent_black()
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
                                                    p.accent
                                                } else {
                                                    p.text_secondary
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.apply_power_plan(plan, cx);
                                                }))
                                                .child(plan.label())
                                        }),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("dash-trim-ram")
                                    .small()
                                    .secondary()
                                    .icon(Icon::new(IconName::Zap))
                                    .label("Optimizar RAM")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.run_ram_trim(cx);
                                    })),
                            )
                            .child(
                                Button::new("dash-toggle-hud")
                                    .small()
                                    .with_variant(if hud_on {
                                        gpui_kit::component::button::ButtonVariant::Primary
                                    } else {
                                        gpui_kit::component::button::ButtonVariant::Secondary
                                    })
                                    .icon(Icon::new(IconName::Monitor))
                                    .label("HUD Flotante")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_desktop_hud(cx);
                                    })),
                            )
                            .child(
                                Button::new("dash-toggle-tb")
                                    .small()
                                    .with_variant(if tb_on {
                                        gpui_kit::component::button::ButtonVariant::Primary
                                    } else {
                                        gpui_kit::component::button::ButtonVariant::Secondary
                                    })
                                    .icon(Icon::new(IconName::PanelTop))
                                    .label("Barra Compacta")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_taskbar_bar(cx);
                                    })),
                            )
                            .child(
                                Button::new("dash-export-json")
                                    .small()
                                    .ghost()
                                    .icon(Icon::new(IconName::Download))
                                    .label("JSON")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_diagnostics(false, cx);
                                    })),
                            )
                            .child(
                                Button::new("dash-export-csv")
                                    .small()
                                    .ghost()
                                    .icon(Icon::new(IconName::FileText))
                                    .label("CSV")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_diagnostics(true, cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn dashboard_radial_card(
        &self,
        id: &'static str,
        title: &'static str,
        icon: IconName,
        percent: f32,
        value_str: String,
        subtitle: String,
        extra: String,
        color: Hsla,
        section: PerfSection,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (num, unit) = split_value_unit(&value_str);
        h_flex()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(px(124.))
            .p_3p5()
            .rounded(px(14.))
            .bg(p.surface)
            .border_1()
            .border_color(p.card_border)
            .shadow(card_shadow(p.is_dark))
            .hover(move |s| s.bg(p.surface_elevated).border_color(color.alpha(0.45)))
            .cursor_pointer()
            .items_center()
            .gap_3()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_perf_section(section, cx);
            }))
            .child(
                div()
                    .relative()
                    .size(px(76.))
                    .flex_shrink_0()
                    .child(radial_gauge_ring(percent, color, p.track_bg, 6.5))
                    .child(
                        h_flex()
                            .absolute()
                            .inset_0()
                            .items_center()
                            .justify_center()
                            .font_features(tabular_nums())
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_primary)
                                    .child(num.to_string()),
                            )
                            .when_some(unit, |el, u| {
                                el.child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(p.text_muted)
                                        .child(u.to_string()),
                                )
                            }),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(icon).size(px(13.)).text_color(color))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_secondary)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(p.text_primary)
                            .truncate()
                            .child(subtitle),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_features(tabular_nums())
                            .text_color(p.text_muted)
                            .truncate()
                            .child(extra),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn dashboard_io_net_card(
        &self,
        disk_rate: String,
        disk_meta: String,
        disk_series: Vec<f32>,
        net_rx: String,
        net_tx: String,
        net_series: Vec<f32>,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        v_flex()
            .flex_1()
            .min_w_0()
            .h(px(124.))
            .p_3()
            .rounded(px(14.))
            .bg(p.surface)
            .border_1()
            .border_color(p.card_border)
            .shadow(card_shadow(p.is_dark))
            .justify_between()
            .gap_1p5()
            .child(
                h_flex()
                    .id("dash-disk-row")
                    .w_full()
                    .flex_1()
                    .px_2()
                    .rounded(px(8.))
                    .hover(move |s| s.bg(p.surface_hover))
                    .cursor_pointer()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_perf_section(PerfSection::Disks, cx);
                    }))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Icon::new(IconName::HardDrive)
                                            .size(px(12.))
                                            .text_color(p.disk),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_secondary)
                                            .child("Disco I/O"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .font_features(tabular_nums())
                                    .text_color(p.text_primary)
                                    .truncate()
                                    .child(format!("{disk_rate} · {disk_meta}")),
                            ),
                    )
                    .child(
                        div()
                            .w(px(64.))
                            .h(px(24.))
                            .flex_shrink_0()
                            .child(mini_sparkline(disk_series, 100.0, p.disk)),
                    ),
            )
            .child(div().w_full().h(px(1.)).bg(p.border_subtle))
            .child(
                h_flex()
                    .id("dash-net-row")
                    .w_full()
                    .flex_1()
                    .px_2()
                    .rounded(px(8.))
                    .hover(move |s| s.bg(p.surface_hover))
                    .cursor_pointer()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_perf_section(PerfSection::Network, cx);
                    }))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Icon::new(IconName::Wifi)
                                            .size(px(12.))
                                            .text_color(p.network),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_secondary)
                                            .child("Red"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::BOLD)
                                    .font_features(tabular_nums())
                                    .text_color(p.text_primary)
                                    .truncate()
                                    .child(format!("↓ {net_rx}  ↑ {net_tx}")),
                            ),
                    )
                    .child(
                        div()
                            .w(px(64.))
                            .h(px(24.))
                            .flex_shrink_0()
                            .child(mini_sparkline(net_series, 100.0, p.network)),
                    ),
            )
            .into_any_element()
    }
}
