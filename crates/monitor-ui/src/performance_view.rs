use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::format::{format_bytes, format_percent, format_rate, format_uptime};

use crate::charts::{
    ChartHoverUnit, DualChartHover, normalize_rates_with_ceiling, smooth_area_chart,
    smooth_dual_area_chart,
};
use crate::palette::{UiPalette, split_value_unit, tabular_nums};
use crate::{MonitorView, PerfSection};

fn tail_60_f32(deque: &std::collections::VecDeque<f32>) -> Vec<f32> {
    let skip = deque.len().saturating_sub(60);
    deque.iter().skip(skip).copied().collect()
}

fn tail_60_f64(deque: &std::collections::VecDeque<f64>) -> Vec<f64> {
    let skip = deque.len().saturating_sub(60);
    deque.iter().skip(skip).copied().collect()
}

fn format_kbps(bytes_per_sec: f64) -> String {
    let bits_per_sec = bytes_per_sec * 8.0;
    if bits_per_sec >= 1_000_000.0 {
        format!("{:.1} Mbps", bits_per_sec / 1_000_000.0)
    } else {
        format!("{:.1} Kbps", bits_per_sec / 1000.0)
    }
}

fn format_link_speed(bps: u64) -> String {
    if bps == 0 {
        "—".to_string()
    } else if bps >= 1_000_000_000 {
        format!(
            "{} Gbps ({} MB/s)",
            bps / 1_000_000_000,
            bps / 8_000_000
        )
    } else if bps >= 1_000_000 {
        format!(
            "{} Mbps ({:.1} MB/s)",
            bps / 1_000_000,
            bps as f64 / 8_000_000.0
        )
    } else {
        format!("{} Kbps", bps / 1000)
    }
}

impl MonitorView {
    pub(crate) fn render_performance(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = &self.snapshot;
        let sens = &snap.sensors;
        let hw = &snap.hardware;
        let phase = self.scroll_phase();

        let cpu_series = tail_60_f32(&snap.history.cpu_percent);
        let cpu_kernel_series = tail_60_f32(&snap.history.cpu_kernel_percent);
        let cpu_freq_series = tail_60_f32(&snap.history.cpu_freq_ghz);
        let cpu_temp_series = tail_60_f32(&snap.history.cpu_temp_c);
        let cpu_live_mhz = sens
            .cpu_live_freq_mhz
            .unwrap_or(snap.cpu_frequency_mhz as u32);
        let mem_series = tail_60_f32(&snap.history.memory_percent);

        let disk_rates = tail_60_f64(&snap.history.disk_io_bytes_per_sec);
        let disk_read_rates = tail_60_f64(&snap.history.disk_read_bytes_per_sec);
        let disk_write_rates = tail_60_f64(&snap.history.disk_write_bytes_per_sec);
        let disk_peak = self.smooth_disk_io_peak;
        let disk_series = normalize_rates_with_ceiling(&disk_rates, disk_peak);
        let disk_rw_peak = self.smooth_disk_rw_peak;
        let disk_read_norm = normalize_rates_with_ceiling(&disk_read_rates, disk_rw_peak);
        let disk_write_norm = normalize_rates_with_ceiling(&disk_write_rates, disk_rw_peak);

        let rx_tail = tail_60_f64(&snap.history.net_rx_bytes_per_sec);
        let tx_tail = tail_60_f64(&snap.history.net_tx_bytes_per_sec);
        let net_rates: Vec<f64> = rx_tail.iter().zip(tx_tail.iter()).map(|(r, t)| r + t).collect();
        let net_series = normalize_rates_with_ceiling(&net_rates, self.smooth_net_peak);
        let net_dual_peak = self.smooth_net_dual_peak;
        let net_rx_norm = normalize_rates_with_ceiling(&rx_tail, net_dual_peak);
        let net_tx_norm = normalize_rates_with_ceiling(&tx_tail, net_dual_peak);

        let gpu_vram_series = tail_60_f32(&snap.history.gpu_vram_percent);
        let gpu_util_series = {
            let s = tail_60_f32(&snap.history.gpu_util_percent);
            if s.is_empty() {
                gpu_vram_series.clone()
            } else {
                s
            }
        };
        let gpu_temp_series = tail_60_f32(&snap.history.gpu_temp_c);

        // Rail metadata strings
        let mem_total_gb = (snap.memory.total_bytes as f64 / (1024.0 * 1024.0 * 1024.0)).round() as u64;
        let mem_type_tag = if hw.memory.memory_type.is_empty() {
            "RAM".to_string()
        } else {
            hw.memory.memory_type.clone()
        };

        let primary_disk = snap.disks.first();
        let disk_title = primary_disk
            .map(|d| format!("Disco 0 ({})", d.mount_point.trim_end_matches('\\')))
            .unwrap_or_else(|| "Disco 0".to_string());
        let disk_model = hw
            .storage
            .as_ref()
            .map(|s| s.model.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| primary_disk.map(|d| d.name.clone()))
            .unwrap_or_else(|| "Unidad local".to_string());
        let disk_kind = primary_disk
            .map(|d| {
                if let Some(st) = hw.storage.as_ref() {
                    format!("{} ({})", d.kind, st.bus_type)
                } else {
                    d.kind.clone()
                }
            })
            .unwrap_or_else(|| "Disco".to_string());
        let disk_sub3 = match sens.disk_temp_c {
            Some(t) => format!("{disk_kind} · {t:.0} °C"),
            None => format!("{disk_kind} · {}", format_rate(snap.total_disk_io_bytes_per_sec)),
        };

        let primary_adapter = hw.network_adapters.first();
        let net_title = primary_adapter
            .map(|a| a.friendly_name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Red".to_string());
        let net_desc = primary_adapter
            .map(|a| a.description.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{} interfaz(es)", snap.networks.len()));
        let net_sub3 = format!(
            "R: {}  E: {}",
            format_rate(snap.total_rx_bytes_per_sec),
            format_rate(snap.total_tx_bytes_per_sec)
        );

        let gpu_primary = snap.gpus.first();
        let gpu_rail_metric = sens
            .gpu_util_percent
            .map(|u| format!("{u}%"))
            .unwrap_or_else(|| {
                gpu_primary
                    .map(|g| format_percent(g.vram_usage_percent()))
                    .unwrap_or_else(|| "—".to_string())
            });
        let gpu_sub3 = match sens.gpu_temp_c {
            Some(t) => format!("{gpu_rail_metric} · {t:.0} °C"),
            None => gpu_rail_metric,
        };

        h_flex()
            .size_full()
            .child(
                v_flex()
                    .w(px(216.))
                    .h_full()
                    .flex_shrink_0()
                    .px_2()
                    .py_2p5()
                    .gap_1()
                    .child(self.perf_rail_card(
                        "rail-cpu",
                        PerfSection::Cpu,
                        "CPU",
                        snap.cpu_brand.clone(),
                        format!(
                            "{}  {:.2} GHz{}",
                            format_percent(snap.cpu_total_percent),
                            cpu_live_mhz as f32 / 1000.0,
                            sens.cpu_temp_c
                                .map(|t| format!(" · {t:.0} °C"))
                                .unwrap_or_default(),
                        ),
                        cpu_series.clone(),
                        p.cpu,
                        phase,
                        p,
                        cx,
                    ))
                    .child(self.perf_rail_card(
                        "rail-mem",
                        PerfSection::Memory,
                        "Memoria",
                        format!("{mem_total_gb} GB {mem_type_tag}"),
                        format!(
                            "{} / {} ({})",
                            format_bytes(snap.memory.used_bytes),
                            format_bytes(snap.memory.total_bytes),
                            format_percent(snap.memory.usage_percent())
                        ),
                        mem_series.clone(),
                        p.memory,
                        phase,
                        p,
                        cx,
                    ))
                    .child(self.perf_rail_card(
                        "rail-disks",
                        PerfSection::Disks,
                        disk_title,
                        disk_model,
                        disk_sub3,
                        disk_series.clone(),
                        p.disk,
                        phase,
                        p,
                        cx,
                    ))
                    .child(self.perf_rail_card(
                        "rail-net",
                        PerfSection::Network,
                        net_title,
                        net_desc,
                        net_sub3,
                        net_series.clone(),
                        p.network,
                        phase,
                        p,
                        cx,
                    ))
                    .when_some(gpu_primary, |rail, gpu| {
                        rail.child(self.perf_rail_card(
                            "rail-gpu",
                            PerfSection::Gpu,
                            "GPU 0",
                            gpu.name.clone(),
                            gpu_sub3,
                            gpu_util_series.clone(),
                            p.gpu,
                            phase,
                            p,
                            cx,
                        ))
                    }),
            )
            .child(
                v_flex()
                    .id("perf-detail-scroll")
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .mr_2()
                    .mb_1p5()
                    .rounded(px(10.))
                    .bg(p.layer_bg)
                    .border_1()
                    .border_color(p.card_border)
                    .when(self.perf_detail_view, |el| el.overflow_y_scroll())
                    .px_6()
                    .py_5()
                    .gap_3p5()
                    .child(match self.perf_section {
                        PerfSection::Cpu => self
                            .render_perf_cpu(
                                cpu_series,
                                cpu_kernel_series,
                                cpu_temp_series,
                                cpu_freq_series,
                                phase,
                                p,
                                cx,
                            )
                            .into_any_element(),
                        PerfSection::Memory => self
                            .render_perf_memory(mem_series, phase, p, cx)
                            .into_any_element(),
                        PerfSection::Disks => self
                            .render_perf_disks(
                                disk_series,
                                disk_read_norm,
                                disk_write_norm,
                                disk_peak,
                                disk_rw_peak,
                                phase,
                                p,
                                cx,
                            )
                            .into_any_element(),
                        PerfSection::Network => self
                            .render_perf_network(net_rx_norm, net_tx_norm, net_dual_peak, phase, p)
                            .into_any_element(),
                        PerfSection::Gpu => self
                            .render_perf_gpu(
                                gpu_util_series,
                                gpu_temp_series,
                                gpu_vram_series,
                                phase,
                                p,
                                cx,
                            )
                            .into_any_element(),
                    }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn perf_rail_card(
        &self,
        id: &'static str,
        section: PerfSection,
        title: impl Into<String>,
        line2: String,
        line3: String,
        series: Vec<f32>,
        accent: Hsla,
        scroll_phase: f32,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.perf_section == section;
        let bg = if active {
            p.nav_active_bg
        } else {
            gpui_kit::transparent_black()
        };

        h_flex()
            .id(id)
            .w_full()
            .px_2()
            .py_1p5()
            .rounded(px(8.))
            .bg(bg)
            .hover(move |s| s.bg(p.nav_active_bg.alpha(0.85)))
            .cursor_pointer()
            .items_center()
            .gap_2()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_perf_section(section, cx);
            }))
            .child(
                div()
                    .w(px(3.))
                    .h(px(22.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(if active {
                        accent
                    } else {
                        gpui_kit::transparent_black()
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .truncate()
                            .child(title.into()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(p.text_muted)
                            .truncate()
                            .child(line2),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_features(tabular_nums())
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(line3),
                    ),
            )
            .child(
                div()
                    .w(px(64.))
                    .h(px(36.))
                    .flex_shrink_0()
                    .rounded(px(5.))
                    .bg(p.plot_bg)
                    .border_1()
                    .border_color(p.plot_border)
                    .p(px(2.))
                    .child(smooth_area_chart(
                        series,
                        100.0,
                        accent,
                        p.grid_line,
                        false,
                        1.25,
                        scroll_phase,
                        false,
                    )),
            )
    }

    fn perf_section_header(
        &self,
        title: String,
        model: String,
        show_toggle: bool,
        show_disk_refresh: bool,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_detail = self.perf_detail_view;

        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(title),
                    )
                    .when(show_toggle, |row| {
                        row.child(
                            h_flex()
                                .p(px(2.))
                                .rounded(px(6.))
                                .bg(p.card_bg)
                                .border_1()
                                .border_color(p.card_border)
                                .gap(px(2.))
                                .child(
                                    div()
                                        .id("perf-mode-resumen")
                                        .px_2p5()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(if !is_detail {
                                            p.nav_active_bg
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .hover(move |s| s.bg(p.surface_hover))
                                        .cursor_pointer()
                                        .text_xs()
                                        .font_weight(if !is_detail {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(if !is_detail {
                                            p.text_primary
                                        } else {
                                            p.text_secondary
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.perf_detail_view = false;
                                            cx.notify();
                                        }))
                                        .child("Resumen"),
                                )
                                .child(
                                    div()
                                        .id("perf-mode-detalles")
                                        .px_2p5()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(if is_detail {
                                            p.surface_elevated
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .hover(move |s| s.bg(p.surface_hover))
                                        .cursor_pointer()
                                        .text_xs()
                                        .font_weight(if is_detail {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(if is_detail {
                                            p.text_primary
                                        } else {
                                            p.text_secondary
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.perf_detail_view = true;
                                            cx.notify();
                                        }))
                                        .child("Detalles"),
                                ),
                        )
                    })
                    .when(show_disk_refresh, |row| {
                        row.child(
                            Button::new("perf-disk-smart-refresh")
                                .xsmall()
                                .ghost()
                                .icon(Icon::new(IconName::RotateCw))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_disk_smart(cx);
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(p.text_secondary)
                    .truncate()
                    .child(model),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_perf_cpu(
        &self,
        series: Vec<f32>,
        kernel_series: Vec<f32>,
        temp_series: Vec<f32>,
        freq_series: Vec<f32>,
        scroll_phase: f32,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let snap = &self.snapshot;
        let sens = &snap.sensors;
        let hw = &snap.hardware.cpu;
        let is_hybrid = hw.p_cores > 0 && hw.e_cores > 0;
        let physical = if is_hybrid {
            format!("{} ({}P + {}E)", hw.p_cores + hw.e_cores, hw.p_cores, hw.e_cores)
        } else {
            snap.physical_cores
                .map(|c| c.to_string())
                .unwrap_or_else(|| "—".to_string())
        };
        let live_mhz = sens
            .cpu_live_freq_mhz
            .unwrap_or(snap.cpu_frequency_mhz as u32);
        let live_ghz = live_mhz as f32 / 1000.0;
        let base_ghz = snap.cpu_frequency_mhz as f32 / 1000.0;
        let microcode_str = hw
            .microcode_revision
            .map(|r| format!("0x{:X}", r))
            .unwrap_or_else(|| "—".to_string());
        let threads_total = snap.perf.thread_count;
        let handles_total = snap.perf.handle_count;
        let proc_total = snap.perf.process_count.max(snap.processes.len() as u32);

        let header = self.perf_section_header(
            "CPU".to_string(),
            snap.cpu_brand.clone(),
            true,
            false,
            p,
            cx,
        );

        if self.perf_detail_view {
            let inst_pills: Vec<AnyElement> = hw
                .instruction_sets
                .iter()
                .map(|isa| {
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded(px(4.))
                        .bg(p.surface_elevated.alpha(0.75))
                        .border_1()
                        .border_color(p.border_subtle)
                        .text_size(px(10.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_secondary)
                        .child(isa.clone())
                        .into_any_element()
                })
                .collect();

            let temp_min_max = if temp_series.is_empty() {
                "—".to_string()
            } else {
                let lo = temp_series.iter().copied().fold(f32::INFINITY, f32::min);
                let hi = temp_series.iter().copied().fold(0.0f32, f32::max);
                format!("{lo:.0} – {hi:.0} °C")
            };
            let freq_min_max = if freq_series.is_empty() {
                format!("{live_ghz:.2} GHz")
            } else {
                let lo = freq_series.iter().copied().fold(f32::INFINITY, f32::min);
                let hi = freq_series.iter().copied().fold(0.0f32, f32::max);
                format!("{lo:.2} – {hi:.2} GHz")
            };

            let cstate_rows: Vec<AnyElement> = snap
                .cores
                .iter()
                .map(|core| {
                    let cs = sens
                        .core_c_states
                        .iter()
                        .find(|c| c.core_index == core.index);
                    let (c1, c2, c3) = cs
                        .map(|c| (c.c1_percent, c.c2_percent, c.c3_percent))
                        .unwrap_or((0.0, 0.0, 0.0));
                    let core_temp = sens
                        .cpu_core_temps_c
                        .iter()
                        .find(|(ix, _)| *ix == core.index)
                        .map(|(_, t)| *t);
                    let core_temp_color = match core_temp {
                        Some(t) if t >= 85.0 => p.danger,
                        Some(t) if t >= 75.0 => p.warning,
                        Some(_) => p.text_primary,
                        None => p.text_muted,
                    };
                    h_flex()
                        .w_full()
                        .py_1()
                        .px_1()
                        .rounded(px(4.))
                        .hover(move |s| s.bg(p.surface_hover.alpha(0.35)))
                        .items_center()
                        .text_xs()
                        .font_features(tabular_nums())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(p.text_secondary)
                                .child(format!("Núcleo {}", core.index + 1)),
                        )
                        .child(
                            div()
                                .w(px(90.))
                                .flex_shrink_0()
                                .flex()
                                .justify_end()
                                .text_color(p.cpu)
                                .child(format!("{:.1}", core.usage_percent)),
                        )
                        .child(
                            div()
                                .w(px(86.))
                                .flex_shrink_0()
                                .flex()
                                .justify_end()
                                .text_color(core_temp_color)
                                .child(
                                    core_temp
                                        .map(|t| format!("{t:.0} °C"))
                                        .unwrap_or_else(|| "—".to_string()),
                                ),
                        )
                        .child(
                            div()
                                .w(px(120.))
                                .flex_shrink_0()
                                .flex()
                                .justify_end()
                                .text_color(p.text_primary)
                                .child(format!("{c1:.1}")),
                        )
                        .child(
                            div()
                                .w(px(120.))
                                .flex_shrink_0()
                                .flex()
                                .justify_end()
                                .text_color(p.text_primary)
                                .child(format!("{c2:.1}")),
                        )
                        .child(
                            div()
                                .w(px(120.))
                                .flex_shrink_0()
                                .flex()
                                .justify_end()
                                .text_color(p.text_primary)
                                .child(format!("{c3:.1}")),
                        )
                        .into_any_element()
                })
                .collect();

            let owned_zones: Vec<(String, String)> = sens
                .thermal_zones
                .iter()
                .map(|(n, t)| (n.clone(), format!("{t:.1} °C")))
                .collect();

            return v_flex()
                .gap_3p5()
                .child(header)
                .child(soft_card(
                    "Detalles del procesador",
                    p,
                    v_flex()
                        .gap_1p5()
                        .child(flat_spec(
                            "Fabricante",
                            if hw.vendor.is_empty() {
                                "Desconocido".to_string()
                            } else {
                                hw.vendor.clone()
                            },
                            p,
                        ))
                        .child(flat_spec(
                            "Familia / modelo / revisión",
                            format!("0x{:X} / 0x{:X} / {:X}", hw.family, hw.model, hw.stepping),
                            p,
                        ))
                        .child(flat_spec("Revisión del microcódigo", microcode_str, p))
                        .child(flat_spec("Arquitectura", format!("{physical} · {} lógicos", snap.logical_cores), p))
                        .child(flat_spec(
                            "Fuente de temperatura",
                            if !sens.cpu_temp_source.is_empty() {
                                sens.cpu_temp_source.clone()
                            } else if sens.cpu_temp_c.is_some() {
                                "Sensores ACPI / Windows PDH".to_string()
                            } else {
                                "No expuesta por ACPI".to_string()
                            },
                            p,
                        ))
                        .child(
                            v_flex()
                                .pt_1p5()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_muted)
                                        .child("Conjuntos de instrucciones"),
                                )
                                .child(h_flex().gap_1().flex_wrap().children(inst_pills)),
                        ),
                ))
                .child(
                    v_flex()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded(px(8.))
                        .bg(p.surface.alpha(0.68))
                        .border_1()
                        .border_color(p.border_subtle)
                        .gap_2p5()
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child("Gráficos de temperatura y frecuencia"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_features(tabular_nums())
                                        .text_color(p.text_muted)
                                        .child(format!(
                                            "Periodo de 60 segundos: {temp_min_max} · {freq_min_max}"
                                        )),
                                ),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .gap_4()
                                .child(
                                    div().flex_1().min_w_0().child(perf_plot_box(
                                        "Temperatura",
                                        "100 °C".to_string(),
                                        165.0,
                                        sens.cpu_temp_c
                                            .map(|t| format!("Actual: {t:.0} °C"))
                                            .unwrap_or_else(|| "0".to_string()),
                                        p.cpu,
                                        smooth_area_chart(
                                            temp_series,
                                            100.0,
                                            p.cpu,
                                            p.grid_line,
                                            self.settings.show_chart_grid,
                                            1.7,
                                            scroll_phase,
                                            true,
                                        ),
                                        p,
                                    )),
                                )
                                .child(
                                    div().flex_1().min_w_0().child(perf_plot_box(
                                        "Frecuencia del procesador",
                                        "6,00 GHz".to_string(),
                                        165.0,
                                        format!("Actual: {live_ghz:.2} GHz"),
                                        p.cpu,
                                        smooth_area_chart(
                                            freq_series,
                                            6.0,
                                            p.cpu,
                                            p.grid_line,
                                            self.settings.show_chart_grid,
                                            1.7,
                                            scroll_phase,
                                            true,
                                        ),
                                        p,
                                    )),
                                ),
                        ),
                )
                .child(
                    v_flex()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded(px(8.))
                        .bg(p.surface.alpha(0.68))
                        .border_1()
                        .border_color(p.border_subtle)
                        .gap_2p5()
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child("Sensores internos"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_features(tabular_nums())
                                        .text_color(p.text_muted)
                                        .child(format!(
                                            "Temperatura {} · Frecuencia {:.2} GHz · Núcleo {:.1}%",
                                            sens.cpu_temp_c
                                                .map(|t| format!("{t:.0} °C"))
                                                .unwrap_or_else(|| "—".to_string()),
                                            live_ghz,
                                            sens.cpu_kernel_percent
                                        )),
                                ),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .gap_6()
                                .items_start()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_2p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.text_primary)
                                                .child("Frecuencia y voltaje"),
                                        )
                                        .child(sensor_kv("Frecuencia actual", format!("{live_ghz:.2} GHz"), p))
                                        .child(sensor_kv("Velocidad de base", format!("{base_ghz:.2} GHz"), p))
                                        .when_some(sens.cpu_p_core_freq_mhz, |col, m| {
                                            col.child(sensor_kv(
                                                "Frecuencia núcleos P",
                                                format!("{:.2} GHz", m as f32 / 1000.0),
                                                p,
                                            ))
                                        })
                                        .when_some(sens.cpu_e_core_freq_mhz, |col, m| {
                                            col.child(sensor_kv(
                                                "Frecuencia núcleos E",
                                                format!("{:.2} GHz", m as f32 / 1000.0),
                                                p,
                                            ))
                                        })
                                        .when_some(sens.cpu_core_voltage_v, |col, v| {
                                            col.child(sensor_kv(
                                                "Voltaje (VID)",
                                                format!("{v:.3} V"),
                                                p,
                                            ))
                                        }),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_2p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.text_primary)
                                                .child(if sens.cpu_package_power_watts.is_some()
                                                    || sens.cpu_pl1_watts.is_some()
                                                {
                                                    "Potencia (RAPL)"
                                                } else {
                                                    "Caché y topología"
                                                }),
                                        )
                                        .when(
                                            sens.cpu_package_power_watts.is_some()
                                                || sens.cpu_pl1_watts.is_some(),
                                            |col| {
                                                col.when_some(sens.cpu_package_power_watts, |c, w| {
                                                    c.child(sensor_kv("Paquete CPU", format!("{w:.1} W"), p))
                                                })
                                                .when_some(sens.cpu_cores_power_watts, |c, w| {
                                                    c.child(sensor_kv("Núcleos IA", format!("{w:.1} W"), p))
                                                })
                                                .when_some(sens.cpu_pl1_watts, |c, w| {
                                                    c.child(sensor_kv("Límite PL1", format!("{w:.0} W"), p))
                                                })
                                                .when_some(sens.cpu_pl2_watts, |c, w| {
                                                    c.child(sensor_kv("Límite PL2", format!("{w:.0} W"), p))
                                                })
                                            },
                                        )
                                        .when(
                                            sens.cpu_package_power_watts.is_none()
                                                && sens.cpu_pl1_watts.is_none(),
                                            |col| {
                                                col.child(sensor_kv("Caché L1", format_bytes(hw.l1_cache_bytes), p))
                                                    .child(sensor_kv("Caché L2", format_bytes(hw.l2_cache_bytes), p))
                                                    .child(sensor_kv("Caché L3", format_bytes(hw.l3_cache_bytes), p))
                                                    .child(sensor_kv("Sockets", hw.sockets.max(1).to_string(), p))
                                            },
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_2p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.text_primary)
                                                .child("Actividad del sistema"),
                                        )
                                        .child(sensor_kv("Uso total", format_percent(snap.cpu_total_percent), p))
                                        .child(sensor_kv(
                                            "Tiempo del núcleo",
                                            format!("{:.1}%", sens.cpu_kernel_percent),
                                            p,
                                        ))
                                        .child(sensor_kv("Subprocesos", threads_total.to_string(), p))
                                        .child(sensor_kv("Identificadores", handles_total.to_string(), p)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_2p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.text_primary)
                                                .child("Temperatura"),
                                        )
                                        .when_some(sens.cpu_temp_c, |col, t| {
                                            col.child(sensor_kv("Paquete CPU", format!("{t:.0} °C"), p))
                                        })
                                        .when_some(sens.cpu_tjmax_c, |col, tj| {
                                            col.child(sensor_kv("Límite (TjMax)", format!("{tj:.0} °C"), p))
                                        })
                                        .when_some(sens.pch_temp_c, |col, pch| {
                                            col.child(sensor_kv("Chipset / Placa base", format!("{pch:.0} °C"), p))
                                        })
                                        .when(
                                            sens.cpu_temp_c.is_none() && owned_zones.is_empty(),
                                            |col| {
                                                col.child(sensor_kv("Thermal Zone", "No expuesta".to_string(), p))
                                            },
                                        )
                                        .children(owned_zones.into_iter().map(|(zname, zval)| {
                                            v_flex()
                                                .gap(px(2.))
                                                .child(
                                                    div()
                                                        .text_size(px(11.))
                                                        .text_color(p.text_muted)
                                                        .truncate()
                                                        .child(zname),
                                                )
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .font_features(tabular_nums())
                                                        .text_color(p.text_primary)
                                                        .child(zval),
                                                )
                                        })),
                                ),
                        ),
                )
                .child(
                    v_flex()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded(px(8.))
                        .bg(p.surface.alpha(0.68))
                        .border_1()
                        .border_color(p.border_subtle)
                        .gap_3()
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child("Estados inactivos"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_features(tabular_nums())
                                        .text_color(p.text_muted)
                                        .child(format!(
                                            "Windows: C1 {:.1}% · C2 {:.1}% · C3 {:.1}%",
                                            sens.cpu_c1_percent,
                                            sens.cpu_c2_percent,
                                            sens.cpu_c3_percent
                                        )),
                                ),
                        )
                        .child(
                            v_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_secondary)
                                        .child("Estados inactivos (Windows)"),
                                )
                                .child(
                                    h_flex()
                                        .w_full()
                                        .gap_8()
                                        .child(
                                            div().flex_1().child(flat_kpi(
                                                "C1",
                                                format!("{:.1}%", sens.cpu_c1_percent),
                                                None,
                                                p,
                                            )),
                                        )
                                        .child(
                                            div().flex_1().child(flat_kpi(
                                                "C2",
                                                format!("{:.1}%", sens.cpu_c2_percent),
                                                None,
                                                p,
                                            )),
                                        )
                                        .child(
                                            div().flex_1().child(flat_kpi(
                                                "C3",
                                                format!("{:.1}%", sens.cpu_c3_percent),
                                                None,
                                                p,
                                            )),
                                        ),
                                ),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_secondary)
                                        .pb_1()
                                        .child("Estados inactivos por núcleo"),
                                )
                                .child(
                                    h_flex()
                                        .w_full()
                                        .px_1()
                                        .pb_1p5()
                                        .border_b_1()
                                        .border_color(p.border_subtle.alpha(0.5))
                                        .text_size(px(11.))
                                        .text_color(p.text_muted)
                                        .child(div().flex_1().min_w_0().child("Núcleo"))
                                        .child(
                                            div()
                                                .w(px(90.))
                                                .flex_shrink_0()
                                                .flex()
                                                .justify_end()
                                                .child("Uso %"),
                                        )
                                        .child(
                                            div()
                                                .w(px(86.))
                                                .flex_shrink_0()
                                                .flex()
                                                .justify_end()
                                                .child("Temp."),
                                        )
                                        .child(
                                            div()
                                                .w(px(120.))
                                                .flex_shrink_0()
                                                .flex()
                                                .justify_end()
                                                .child("C1 (Windows) %"),
                                        )
                                        .child(
                                            div()
                                                .w(px(120.))
                                                .flex_shrink_0()
                                                .flex()
                                                .justify_end()
                                                .child("C2 (Windows) %"),
                                        )
                                        .child(
                                            div()
                                                .w(px(120.))
                                                .flex_shrink_0()
                                                .flex()
                                                .justify_end()
                                                .child("C3 (Windows) %"),
                                        ),
                                )
                                .children(cstate_rows),
                        ),
                )
                .into_any_element();
        }

        v_flex()
            .size_full()
            .gap_3()
            .child(header)
            .child(perf_plot_box_flex(
                "% de utilización",
                "100%".to_string(),
                220.0,
                "Total · Tiempo del núcleo".to_string(),
                p.cpu,
                smooth_dual_area_chart(
                    series,
                    kernel_series,
                    100.0,
                    p.cpu,
                    p.cpu.alpha(0.72),
                    p.grid_line,
                    self.settings.show_chart_grid,
                    1.8,
                    scroll_phase,
                    true,
                    Some(DualChartHover {
                        primary_label: "Total",
                        secondary_label: "Núcleo",
                        unit: ChartHoverUnit::Percent,
                        bg: p.popup_bg,
                        border: p.border_strong,
                        text_primary: p.text_primary,
                        text_secondary: p.text_secondary,
                    }),
                ),
                p,
            ))
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .justify_between()
                    .gap_8()
                    .pt_1()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_3()
                            .child(
                                h_flex()
                                    .gap_6()
                                    .flex_wrap()
                                    .child(flat_kpi("Uso", format_percent(snap.cpu_total_percent), None, p))
                                    .child(flat_kpi("Velocidad", format!("{live_ghz:.2} GHz"), None, p))
                                    .when_some(sens.cpu_p_core_freq_mhz, |row, m| {
                                        row.child(flat_kpi(
                                            "Frecuencia núcleos P",
                                            format!("{:.2} GHz", m as f32 / 1000.0),
                                            None,
                                            p,
                                        ))
                                    })
                                    .when_some(sens.cpu_e_core_freq_mhz, |row, m| {
                                        row.child(flat_kpi(
                                            "Frecuencia núcleos E",
                                            format!("{:.2} GHz", m as f32 / 1000.0),
                                            None,
                                            p,
                                        ))
                                    })
                                    .child(flat_kpi(
                                        "Temperatura",
                                        sens.cpu_temp_c
                                            .map(|t| format!("{t:.0} °C"))
                                            .unwrap_or_else(|| "—".to_string()),
                                        None,
                                        p,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .gap_6()
                                    .flex_wrap()
                                    .when_some(sens.cpu_package_power_watts, |row, w| {
                                        row.child(flat_kpi("Potencia", format!("{w:.0} W"), None, p))
                                    })
                                    .child(flat_kpi("Procesos", proc_total.to_string(), None, p))
                                    .child(flat_kpi("Subprocesos", threads_total.to_string(), None, p))
                                    .child(flat_kpi("Identificadores", handles_total.to_string(), None, p))
                                    .child(flat_kpi("Tiempo activo", format_uptime(snap.uptime_secs), None, p)),
                            ),
                    )
                    .child(
                        v_flex()
                            .w(px(310.))
                            .flex_shrink_0()
                            .gap_1p5()
                            .child(flat_spec("Velocidad de base", format!("{base_ghz:.2} GHz"), p))
                            .child(flat_spec("Sockets", hw.sockets.max(1).to_string(), p))
                            .child(flat_spec("Núcleos", physical, p))
                            .child(flat_spec("Procesadores lógicos", snap.logical_cores.to_string(), p))
                            .child(flat_spec(
                                "Virtualización",
                                if hw.virtualization_enabled {
                                    "Habilitado"
                                } else {
                                    "Deshabilitado"
                                }
                                .to_string(),
                                p,
                            ))
                            .child(flat_spec(
                                "Caché L1",
                                if hw.l1_cache_bytes > 0 {
                                    format_bytes(hw.l1_cache_bytes)
                                } else {
                                    "—".to_string()
                                },
                                p,
                            ))
                            .child(flat_spec(
                                "Caché L2",
                                if hw.l2_cache_bytes > 0 {
                                    format_bytes(hw.l2_cache_bytes)
                                } else {
                                    "—".to_string()
                                },
                                p,
                            ))
                            .child(flat_spec(
                                "Caché L3",
                                if hw.l3_cache_bytes > 0 {
                                    format_bytes(hw.l3_cache_bytes)
                                } else {
                                    "—".to_string()
                                },
                                p,
                            ))
                            .when_some(sens.cpu_tjmax_c, |col, tj| {
                                col.child(flat_spec(
                                    "Límite de temperatura",
                                    format!("{tj:.0} °C"),
                                    p,
                                ))
                            }),
                    ),
            )
            .into_any_element()
    }

    fn render_perf_memory(
        &self,
        series: Vec<f32>,
        scroll_phase: f32,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let snap = &self.snapshot;
        let mem = &snap.memory;
        let perf = &snap.perf;
        let hw = &snap.hardware.memory;

        let total_gb = (mem.total_bytes as f64 / (1024.0 * 1024.0 * 1024.0)).round() as u64;
        let mem_title_model = if hw.memory_type.is_empty() {
            format!("{total_gb} GB")
        } else {
            format!("{total_gb} GB {}", hw.memory_type)
        };
        let header = self.perf_section_header(
            "Memoria".to_string(),
            mem_title_model,
            true,
            false,
            p,
            cx,
        );

        if self.perf_detail_view {
            let eff_mts = hw.configured_speed_mts;
            let mem_clock_mhz = eff_mts / 2;
            let period_ns = if mem_clock_mhz > 0 {
                1000.0 / mem_clock_mhz as f64
            } else {
                0.0
            };
            let dram = snap.sensors.dram_timings.as_ref();
            let timing_sub = match (eff_mts > 0, dram) {
                (true, Some(dt)) => format!(
                    "CL{}-{}-{}-{} · Velocidad {eff_mts} MT/s · Reloj real {mem_clock_mhz} MHz · Período {period_ns:.2} ns · IMC (PawnIO)",
                    dt.t_cl, dt.t_rcd, dt.t_rp, dt.t_ras
                ),
                (true, None) => format!(
                    "Velocidad {eff_mts} MT/s · Reloj real {mem_clock_mhz} MHz · Período {period_ns:.2} ns · {} canal(es) activos",
                    hw.used_slots
                ),
                (false, Some(dt)) => format!(
                    "CL{}-{}-{}-{} · IMC (PawnIO)",
                    dt.t_cl, dt.t_rcd, dt.t_rp, dt.t_ras
                ),
                (false, None) => "Reloj de memoria no expuesto por SMBIOS".to_string(),
            };

            let dimm_headers: Vec<AnyElement> = hw
                .slots
                .iter()
                .map(|s| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_primary)
                        .truncate()
                        .child(s.locator.clone())
                        .into_any_element()
                })
                .collect();

            return v_flex()
                .gap_3p5()
                .child(header)
                .child(
                    v_flex()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded(px(8.))
                        .bg(p.surface.alpha(0.68))
                        .border_1()
                        .border_color(p.border_subtle)
                        .gap_2p5()
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child("Temporizaciones de memoria"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(p.text_muted)
                                        .child("Ciclos de reloj"),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_features(tabular_nums())
                                .text_color(p.text_muted)
                                .child(timing_sub),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .gap_4()
                                .pt_1()
                                .child(timing_cell(
                                    "tCL",
                                    dram.map(|d| d.t_cl.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                ))
                                .child(timing_cell(
                                    "tRCD",
                                    dram.map(|d| d.t_rcd.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                ))
                                .child(timing_cell(
                                    "tRP",
                                    dram.map(|d| d.t_rp.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                ))
                                .child(timing_cell(
                                    "tRAS",
                                    dram.map(|d| d.t_ras.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                ))
                                .child(timing_cell(
                                    "tCWL",
                                    dram.and_then(|d| d.t_cwl).map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                ))
                                .child(timing_cell(
                                    "tRFC",
                                    dram.and_then(|d| d.t_rfc).map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                ))
                                .child(timing_cell(
                                    "tFAW",
                                    dram.and_then(|d| d.t_faw).map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                ))
                                .child(timing_cell(
                                    "tRRD_S",
                                    dram.and_then(|d| d.t_rrd_s).map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                ))
                                .child(timing_cell(
                                    "tRRD_L",
                                    dram.and_then(|d| d.t_rrd_l).map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                ))
                                .child(timing_cell(
                                    "tREFI",
                                    dram.and_then(|d| d.t_refi).map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                                    p,
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(p.text_muted)
                                .child(if dram.is_some() {
                                    "Leído en vivo desde los registros MCHBAR del controlador de memoria (PawnIO)."
                                } else {
                                    "Las temporizaciones del controlador DRAM requieren PawnIO activado en Configuración → Permisos."
                                }),
                        ),
                )
                .child(
                    v_flex()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded(px(8.))
                        .bg(p.surface.alpha(0.68))
                        .border_1()
                        .border_color(p.border_subtle)
                        .gap_2()
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child("Ranuras de memoria"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(p.text_muted)
                                        .child("SMBIOS"),
                                ),
                        )
                        .child(if hw.slots.is_empty() {
                            div()
                                .text_xs()
                                .text_color(p.text_muted)
                                .child("El firmware SMBIOS no expuso detalles individuales de módulos.")
                                .into_any_element()
                        } else {
                            v_flex()
                                .w_full()
                                .gap_1p5()
                                .child(
                                    h_flex()
                                        .w_full()
                                        .py_1()
                                        .border_b_1()
                                        .border_color(p.border_subtle.alpha(0.5))
                                        .gap_4()
                                        .child(
                                            div()
                                                .w(px(180.))
                                                .flex_shrink_0()
                                                .text_xs()
                                                .text_color(p.text_muted)
                                                .child("Nombre"),
                                        )
                                        .children(dimm_headers),
                                )
                                .child(memory_matrix_row(
                                    "Capacidad",
                                    hw.slots.iter().map(|s| format_bytes(s.capacity_bytes)).collect(),
                                    p,
                                ))
                                .child(memory_matrix_row(
                                    "Velocidad configurada",
                                    hw.slots
                                        .iter()
                                        .map(|s| {
                                            if s.configured_speed_mts > 0 {
                                                format!("{} MT/s", s.configured_speed_mts)
                                            } else {
                                                "—".to_string()
                                            }
                                        })
                                        .collect(),
                                    p,
                                ))
                                .child(memory_matrix_row(
                                    "Velocidad máxima",
                                    hw.slots
                                        .iter()
                                        .map(|s| {
                                            if s.speed_mts > 0 {
                                                format!("{} MT/s", s.speed_mts)
                                            } else {
                                                "—".to_string()
                                            }
                                        })
                                        .collect(),
                                    p,
                                ))
                                .child(memory_matrix_row(
                                    "Rangos",
                                    hw.slots
                                        .iter()
                                        .map(|s| {
                                            if s.ranks > 0 {
                                                s.ranks.to_string()
                                            } else {
                                                "—".to_string()
                                            }
                                        })
                                        .collect(),
                                    p,
                                ))
                                .child(memory_matrix_row(
                                    "Ancho de datos / total",
                                    hw.slots
                                        .iter()
                                        .map(|s| format!("{} / {} bit", s.data_width_bits, s.total_width_bits))
                                        .collect(),
                                    p,
                                ))
                                .child(memory_matrix_row(
                                    "Voltaje configurado",
                                    hw.slots
                                        .iter()
                                        .map(|s| {
                                            if s.voltage_mv > 0 {
                                                format!("{:.1} V", s.voltage_mv as f32 / 1000.0)
                                            } else {
                                                "—".to_string()
                                            }
                                        })
                                        .collect(),
                                    p,
                                ))
                                .child(memory_matrix_row(
                                    "Fabricante",
                                    hw.slots.iter().map(|s| s.manufacturer.clone()).collect(),
                                    p,
                                ))
                                .child(memory_matrix_row(
                                    "Número de parte",
                                    hw.slots.iter().map(|s| s.part_number.clone()).collect(),
                                    p,
                                ))
                                .into_any_element()
                        }),
                )
                .into_any_element();
        }

        let total_f = mem.total_bytes.max(1) as f32;
        let used_frac = (mem.used_bytes as f32 / total_f).clamp(0.0, 1.0);
        let cache_bytes = perf.system_cache_bytes.min(mem.available_bytes);
        let standby_frac = (cache_bytes as f32 / total_f).clamp(0.0, (1.0 - used_frac).max(0.0));
        let free_frac = (1.0 - used_frac - standby_frac).max(0.0);

        let hw_reserved = hw.total_installed_bytes.saturating_sub(mem.total_bytes);

        v_flex()
            .size_full()
            .gap_3()
            .child(header)
            .child(perf_plot_box_flex(
                "Uso de memoria",
                format_bytes(mem.total_bytes),
                220.0,
                String::new(),
                p.memory,
                smooth_area_chart(
                    series,
                    100.0,
                    p.memory,
                    p.grid_line,
                    self.settings.show_chart_grid,
                    1.8,
                    scroll_phase,
                    true,
                ),
                p,
            ))
            .child(
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .w_full()
                            .h(px(14.))
                            .rounded(px(4.))
                            .overflow_hidden()
                            .bg(p.surface.alpha(0.55))
                            .border_1()
                            .border_color(p.border_subtle)
                            .child(div().h_full().w(relative(used_frac)).bg(p.memory))
                            .child(div().h_full().w(relative(standby_frac)).bg(p.memory.alpha(0.38)))
                            .child(div().h_full().w(relative(free_frac)).bg(gpui_kit::transparent_black())),
                    )
                    .child(
                        h_flex()
                            .gap_4()
                            .text_size(px(11.))
                            .text_color(p.text_muted)
                            .font_features(tabular_nums())
                            .child(legend_dot(p.memory, format!("En uso {}", format_bytes(mem.used_bytes))))
                            .child(legend_dot(p.memory.alpha(0.45), format!("En caché {}", format_bytes(cache_bytes))))
                            .child(legend_dot(p.border_strong, format!("Libre {}", format_bytes(mem.available_bytes.saturating_sub(cache_bytes))))),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .justify_between()
                    .gap_8()
                    .pt_1()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_3()
                            .child(
                                h_flex()
                                    .gap_6()
                                    .flex_wrap()
                                    .child(flat_kpi("En uso", format_bytes(mem.used_bytes), None, p))
                                    .child(flat_kpi("Disponible", format_bytes(mem.available_bytes), None, p))
                                    .child(flat_kpi(
                                        "Confirmada",
                                        format!(
                                            "{} / {}",
                                            format_bytes(perf.commit_total_bytes),
                                            format_bytes(perf.commit_limit_bytes)
                                        ),
                                        None,
                                        p,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .gap_6()
                                    .flex_wrap()
                                    .child(flat_kpi("En caché", format_bytes(perf.system_cache_bytes), None, p))
                                    .child(flat_kpi("Bloque paginado", format_bytes(perf.kernel_paged_bytes), None, p))
                                    .child(flat_kpi("Bloque no paginado", format_bytes(perf.kernel_nonpaged_bytes), None, p)),
                            ),
                    )
                    .child(
                        v_flex()
                            .w(px(310.))
                            .flex_shrink_0()
                            .gap_1p5()
                            .child(flat_spec(
                                "Velocidad configurada",
                                if hw.configured_speed_mts > 0 {
                                    format!("{} MT/s", hw.configured_speed_mts)
                                } else {
                                    "—".to_string()
                                },
                                p,
                            ))
                            .child(flat_spec(
                                "Ranuras usadas",
                                if hw.total_slots > 0 {
                                    format!("{} / {}", hw.used_slots, hw.total_slots)
                                } else {
                                    "—".to_string()
                                },
                                p,
                            ))
                            .child(flat_spec(
                                "Factor de forma",
                                if hw.form_factor.is_empty() {
                                    "—".to_string()
                                } else {
                                    hw.form_factor.clone()
                                },
                                p,
                            ))
                            .child(flat_spec(
                                "Tipo",
                                if hw.memory_type.is_empty() {
                                    "—".to_string()
                                } else {
                                    hw.memory_type.clone()
                                },
                                p,
                            ))
                            .child(flat_spec(
                                "Reservada para hardware",
                                if hw_reserved > 0 {
                                    format_bytes(hw_reserved)
                                } else {
                                    "—".to_string()
                                },
                                p,
                            )),
                    ),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_perf_disks(
        &self,
        activity_series: Vec<f32>,
        read_series: Vec<f32>,
        write_series: Vec<f32>,
        peak_rate: f64,
        rw_peak: f64,
        scroll_phase: f32,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let snap = &self.snapshot;
        let sens = &snap.sensors;
        let storage_hw = snap.hardware.storage.as_ref();
        let primary_disk = snap.disks.first();

        let disk_title = primary_disk
            .map(|d| format!("Disco 0 ({})", d.mount_point.trim_end_matches('\\')))
            .unwrap_or_else(|| "Disco 0".to_string());
        let disk_model = storage_hw
            .map(|s| s.model.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| primary_disk.map(|d| d.name.clone()))
            .unwrap_or_else(|| "Almacenamiento local".to_string());
        let header = self.perf_section_header(
            disk_title,
            disk_model.clone(),
            true,
            self.perf_detail_view,
            p,
            cx,
        );

        let disk_kind = primary_disk
            .map(|d| {
                if let Some(st) = storage_hw {
                    format!("{} ({})", d.kind, st.bus_type)
                } else {
                    d.kind.clone()
                }
            })
            .unwrap_or_else(|| "Disco".to_string());
        let volumes_str = snap
            .disks
            .iter()
            .map(|d| d.mount_point.trim_end_matches('\\'))
            .collect::<Vec<_>>()
            .join(", ");
        let total_cap: u64 = storage_hw
            .map(|s| s.capacity_bytes)
            .filter(|&c| c > 0)
            .unwrap_or_else(|| snap.disks.iter().map(|d| d.total_bytes).sum());

        if self.perf_detail_view {
            let smart = self.disk_smart.as_ref();
            let temp_c = smart
                .and_then(|s| s.composite_temp_c())
                .or(sens.disk_temp_c);
            let temp_frac = temp_c.map(|c| (c / 100.0).clamp(0.0, 1.0)).unwrap_or(0.0);
            let temp_color = match (temp_c, sens.disk_warn_temp_c, sens.disk_crit_temp_c) {
                (Some(t), _, Some(c)) if t >= c => p.danger,
                (Some(t), Some(w), _) if t >= w => p.warning,
                _ => p.success,
            };
            let health_ok = smart.map(|s| s.critical_warning == 0).unwrap_or(true);
            let life_left = smart.map(|s| s.life_remaining_percent()).unwrap_or(100);
            let spare_pct = smart.map(|s| s.available_spare).unwrap_or(100);
            let spare_thresh = smart.map(|s| s.available_spare_threshold).unwrap_or(10);
            let hex = self.disk_smart_hex;

            let serial_text = storage_hw
                .map(|s| s.serial.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("");
            let serial_display = if serial_text.is_empty() {
                "—".to_string()
            } else if self.disk_show_serial {
                serial_text.to_string()
            } else {
                "••••••••••••".to_string()
            };
            let sector_str = storage_hw
                .map(|s| {
                    let phys_kb = s.physical_sector_bytes / 1024;
                    if phys_kb >= 1 && s.physical_sector_bytes % 1024 == 0 {
                        format!("{} B lógico, {} KB físico", s.logical_sector_bytes, phys_kb)
                    } else {
                        format!(
                            "{} B lógico, {} B físico",
                            s.logical_sector_bytes, s.physical_sector_bytes
                        )
                    }
                })
                .unwrap_or_else(|| "512 B lógico, 4 KB físico".to_string());
            let total_gb = total_cap / (1024 * 1024 * 1024);

            return v_flex()
                .gap_3p5()
                .child(header)
                .child(
                    v_flex()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded(px(8.))
                        .bg(p.surface.alpha(0.68))
                        .border_1()
                        .border_color(p.border_subtle)
                        .gap_3()
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child("Estado"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_features(tabular_nums())
                                        .text_color(p.text_muted)
                                        .child(
                                            smart
                                                .map(|s| format!("Lectura: {}", s.read_time_hms))
                                                .unwrap_or_else(|| "Lectura en vivo".to_string()),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .gap_6()
                                .items_start()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1p5()
                                        .child(div().text_xs().text_color(p.text_muted).child("Estado"))
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(div().size(px(7.)).rounded_full().bg(if health_ok {
                                                    p.success
                                                } else {
                                                    p.warning
                                                }))
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(p.text_primary)
                                                        .child(if health_ok { "Bueno" } else { "Aviso" }),
                                                ),
                                        )
                                        .child(thin_bar(
                                            life_left as f32,
                                            if health_ok { p.success } else { p.warning },
                                            p.grid_line,
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .font_features(tabular_nums())
                                                .text_color(p.text_muted)
                                                .child(format!("{life_left} % de vida restante")),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(p.text_muted)
                                                .child("Temperatura"),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .font_features(tabular_nums())
                                                .text_color(p.text_primary)
                                                .child(
                                                    temp_c
                                                        .map(|t| format!("{t:.0} °C"))
                                                        .unwrap_or_else(|| "—".to_string()),
                                                ),
                                        )
                                        .child(thin_bar(temp_frac * 100.0, temp_color, p.border_subtle))
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .font_features(tabular_nums())
                                                .text_color(p.text_muted)
                                                .child(format!(
                                                    "Advertencia {} · Crítico {}",
                                                    sens.disk_warn_temp_c
                                                        .map(|t| format!("{t:.0} °C"))
                                                        .unwrap_or_else(|| "—".to_string()),
                                                    sens.disk_crit_temp_c
                                                        .map(|t| format!("{t:.0} °C"))
                                                        .unwrap_or_else(|| "—".to_string())
                                                )),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(p.text_muted)
                                                .child("Reserva disponible"),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .font_features(tabular_nums())
                                                .text_color(p.text_primary)
                                                .child(format!("{spare_pct} %")),
                                        )
                                        .child(thin_bar(spare_pct as f32, p.success, p.border_subtle))
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .font_features(tabular_nums())
                                                .text_color(p.text_muted)
                                                .child(format!("Umbral {spare_thresh} %")),
                                        ),
                                ),
                        )
                        .when_some(smart, |card, s| {
                            card.child(
                                h_flex()
                                    .w_full()
                                    .pt_2p5()
                                    .border_t_1()
                                    .border_color(p.border_subtle.alpha(0.5))
                                    .gap_6()
                                    .flex_wrap()
                                    .child(flat_kpi(
                                        "Lectura total",
                                        format_bytes(s.total_bytes_read()),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Total escrito",
                                        format_bytes(s.total_bytes_written()),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Tiempo de encendido",
                                        format!("{} h", s.power_on_hours),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Ciclos de encendido",
                                        s.power_cycles.to_string(),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Paradas inseguras",
                                        s.unsafe_shutdowns.to_string(),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Errores de medios",
                                        s.media_errors.to_string(),
                                        None,
                                        p,
                                    )),
                            )
                        }),
                )
                .child(soft_card(
                    "Información del dispositivo",
                    p,
                    h_flex()
                        .w_full()
                        .gap_8()
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1p5()
                                .child(flat_spec("Modelo", disk_model, p))
                                .child(flat_spec(
                                    "Firmware",
                                    storage_hw
                                        .map(|s| s.firmware.clone())
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or_else(|| "—".to_string()),
                                    p,
                                ))
                                .child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .gap_3()
                                        .text_xs()
                                        .font_features(tabular_nums())
                                        .child(
                                            div()
                                                .w(px(160.))
                                                .flex_shrink_0()
                                                .text_color(p.text_muted)
                                                .child("Número de serie"),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(p.text_primary)
                                                        .truncate()
                                                        .child(serial_display),
                                                )
                                                .when(!serial_text.is_empty(), |r| {
                                                    r.child(
                                                        div()
                                                            .id("disk-serial-toggle")
                                                            .cursor_pointer()
                                                            .text_size(px(11.))
                                                            .text_color(p.accent)
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                this.disk_show_serial =
                                                                    !this.disk_show_serial;
                                                                cx.notify();
                                                            }))
                                                            .child(if self.disk_show_serial {
                                                                "Ocultar"
                                                            } else {
                                                                "Mostrar"
                                                            }),
                                                    )
                                                }),
                                        ),
                                )
                                .child(flat_spec(
                                    "Capacidad",
                                    format!("{total_gb} GB ({total_cap} bytes)"),
                                    p,
                                ))
                                .child(flat_spec("Volúmenes", volumes_str, p)),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1p5()
                                .child(flat_spec(
                                    "Interfaz",
                                    storage_hw
                                        .map(|s| s.bus_type.clone())
                                        .unwrap_or_else(|| "Estándar".to_string()),
                                    p,
                                ))
                                .child(flat_spec("Tipo", disk_kind, p))
                                .child(flat_spec("Tamaño del sector", sector_str, p))
                                .child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .gap_3()
                                        .text_xs()
                                        .child(
                                            div()
                                                .w(px(160.))
                                                .flex_shrink_0()
                                                .text_color(p.text_muted)
                                                .child("Características"),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_1p5()
                                                .flex_wrap()
                                                .child(disk_feature_pill("SMART", smart.is_some(), p))
                                                .child(disk_feature_pill(
                                                    "TRIM",
                                                    storage_hw.map(|s| s.trim_enabled).unwrap_or(false),
                                                    p,
                                                ))
                                                .child(disk_feature_pill(
                                                    "Caché de escritura",
                                                    storage_hw
                                                        .map(|s| s.write_cache_enabled)
                                                        .unwrap_or(false),
                                                    p,
                                                )),
                                        ),
                                ),
                        ),
                ))
                .child(
                    v_flex()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded(px(8.))
                        .bg(p.surface.alpha(0.68))
                        .border_1()
                        .border_color(p.border_subtle)
                        .gap_2p5()
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    h_flex()
                                        .items_baseline()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.text_primary)
                                                .child("Atributos de SMART"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(p.text_muted)
                                                .child("Registro de estado NVMe"),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .p(px(2.))
                                        .rounded(px(6.))
                                        .bg(p.canvas_bg.alpha(0.65))
                                        .border_1()
                                        .border_color(p.border_subtle)
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .id("smart-fmt-dec")
                                                .px_2()
                                                .py_0p5()
                                                .rounded(px(4.))
                                                .bg(if !hex {
                                                    p.surface_elevated
                                                } else {
                                                    gpui_kit::transparent_black()
                                                })
                                                .cursor_pointer()
                                                .text_xs()
                                                .text_color(if !hex {
                                                    p.text_primary
                                                } else {
                                                    p.text_secondary
                                                })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.disk_smart_hex = false;
                                                    cx.notify();
                                                }))
                                                .child("Decimal"),
                                        )
                                        .child(
                                            div()
                                                .id("smart-fmt-hex")
                                                .px_2()
                                                .py_0p5()
                                                .rounded(px(4.))
                                                .bg(if hex {
                                                    p.surface_elevated
                                                } else {
                                                    gpui_kit::transparent_black()
                                                })
                                                .cursor_pointer()
                                                .text_xs()
                                                .text_color(if hex {
                                                    p.text_primary
                                                } else {
                                                    p.text_secondary
                                                })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.disk_smart_hex = true;
                                                    cx.notify();
                                                }))
                                                .child("Hexadecimal"),
                                        ),
                                ),
                        )
                        .child(if let Some(s) = smart {
                            let s1_str = s
                                .sensor_temp_c(0)
                                .map(|c| format!("{c:.0} °C"))
                                .unwrap_or_else(|| "—".to_string());
                            h_flex()
                                .w_full()
                                .gap_6()
                                .items_start()
                                .child(smart_column(
                                    "Estado",
                                    vec![
                                        (
                                            "Advertencia crítica",
                                            if s.critical_warning == 0 {
                                                "Ninguno".to_string()
                                            } else {
                                                format!("0x{:02X}", s.critical_warning)
                                            },
                                            fmt_raw(u128::from(s.critical_warning), hex),
                                        ),
                                        (
                                            "Reserva disponible",
                                            format!("{}%", s.available_spare),
                                            fmt_raw(u128::from(s.available_spare), hex),
                                        ),
                                        (
                                            "Umbral de reserva disponible",
                                            format!("{}%", s.available_spare_threshold),
                                            fmt_raw(u128::from(s.available_spare_threshold), hex),
                                        ),
                                        (
                                            "Porcentaje utilizado",
                                            format!("{}%", s.percentage_used),
                                            fmt_raw(u128::from(s.percentage_used), hex),
                                        ),
                                        (
                                            "Errores de integridad y medios",
                                            s.media_errors.to_string(),
                                            fmt_raw(s.media_errors, hex),
                                        ),
                                    ],
                                    p,
                                ))
                                .child(smart_column(
                                    "Uso",
                                    vec![
                                        (
                                            "Unidades de datos leídas",
                                            format_bytes(s.total_bytes_read()),
                                            fmt_raw(s.data_units_read, hex),
                                        ),
                                        (
                                            "Unidades de datos escritas",
                                            format_bytes(s.total_bytes_written()),
                                            fmt_raw(s.data_units_written, hex),
                                        ),
                                        (
                                            "Comandos de lectura del host",
                                            s.host_read_commands.to_string(),
                                            fmt_raw(s.host_read_commands, hex),
                                        ),
                                        (
                                            "Comandos de escritura del host",
                                            s.host_write_commands.to_string(),
                                            fmt_raw(s.host_write_commands, hex),
                                        ),
                                        (
                                            "Ocupación del controlador",
                                            format!("{} min", s.controller_busy_time_mins),
                                            fmt_raw(s.controller_busy_time_mins, hex),
                                        ),
                                        (
                                            "Ciclos de encendido",
                                            s.power_cycles.to_string(),
                                            fmt_raw(s.power_cycles, hex),
                                        ),
                                        (
                                            "Horas de encendido",
                                            format!("{} h", s.power_on_hours),
                                            fmt_raw(s.power_on_hours, hex),
                                        ),
                                        (
                                            "Paradas inseguras",
                                            s.unsafe_shutdowns.to_string(),
                                            fmt_raw(s.unsafe_shutdowns, hex),
                                        ),
                                        (
                                            "Entradas de registro de errores",
                                            s.num_err_log_entries.to_string(),
                                            fmt_raw(s.num_err_log_entries, hex),
                                        ),
                                    ],
                                    p,
                                ))
                                .child(smart_column(
                                    "Temperatura",
                                    vec![
                                        (
                                            "Temperatura compuesta",
                                            s.composite_temp_c()
                                                .map(|c| format!("{c:.0} °C"))
                                                .unwrap_or_else(|| "—".to_string()),
                                            fmt_raw(u128::from(s.composite_temp_k), hex),
                                        ),
                                        (
                                            "Sensor de temperatura 1",
                                            s1_str,
                                            fmt_raw(u128::from(s.temp_sensors_k[0]), hex),
                                        ),
                                        (
                                            "Tiempo temp. advertencia",
                                            format!("{} min", s.warning_temp_time_mins),
                                            fmt_raw(u128::from(s.warning_temp_time_mins), hex),
                                        ),
                                        (
                                            "Tiempo temp. crítica",
                                            format!("{} min", s.critical_temp_time_mins),
                                            fmt_raw(u128::from(s.critical_temp_time_mins), hex),
                                        ),
                                        (
                                            "Transiciones gestión térmica 1",
                                            s.thermal_mgmt_t1_transitions.to_string(),
                                            fmt_raw(u128::from(s.thermal_mgmt_t1_transitions), hex),
                                        ),
                                        (
                                            "Transiciones gestión térmica 2",
                                            s.thermal_mgmt_t2_transitions.to_string(),
                                            fmt_raw(u128::from(s.thermal_mgmt_t2_transitions), hex),
                                        ),
                                        (
                                            "Tiempo gestión térmica 1",
                                            format!("{} s", s.thermal_mgmt_t1_total_secs),
                                            fmt_raw(u128::from(s.thermal_mgmt_t1_total_secs), hex),
                                        ),
                                        (
                                            "Tiempo gestión térmica 2",
                                            format!("{} s", s.thermal_mgmt_t2_total_secs),
                                            fmt_raw(u128::from(s.thermal_mgmt_t2_total_secs), hex),
                                        ),
                                    ],
                                    p,
                                ))
                                .into_any_element()
                        } else {
                            div()
                                .text_xs()
                                .text_color(p.text_muted)
                                .child("La unidad física no expuso la página de registro NVMe SMART 0x02 mediante Win32 IOCTL.")
                                .into_any_element()
                        }),
                )
                .into_any_element();
        }

        v_flex()
            .size_full()
            .gap_3()
            .child(header)
            .child(perf_plot_box_flex(
                "Actividad de E/S",
                format!("Pico {}", format_rate(peak_rate)),
                130.0,
                String::new(),
                p.disk,
                smooth_area_chart(
                    activity_series,
                    100.0,
                    p.disk,
                    p.grid_line,
                    self.settings.show_chart_grid,
                    1.7,
                    scroll_phase,
                    true,
                ),
                p,
            ))
            .child(perf_plot_box_flex(
                "Tasa de transferencia de disco",
                format_rate(rw_peak),
                130.0,
                "Lectura · Escritura".to_string(),
                p.disk,
                smooth_dual_area_chart(
                    read_series,
                    write_series,
                    100.0,
                    p.disk,
                    p.disk.alpha(0.72),
                    p.grid_line,
                    self.settings.show_chart_grid,
                    1.7,
                    scroll_phase,
                    true,
                    Some(DualChartHover {
                        primary_label: "Lectura",
                        secondary_label: "Escritura",
                        unit: ChartHoverUnit::Rate(rw_peak),
                        bg: p.popup_bg,
                        border: p.border_strong,
                        text_primary: p.text_primary,
                        text_secondary: p.text_secondary,
                    }),
                ),
                p,
            ))
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .justify_between()
                    .gap_8()
                    .pt_1()
                    .child(
                        h_flex()
                            .flex_1()
                            .gap_6()
                            .flex_wrap()
                            .child(flat_kpi(
                                "Velocidad de lectura",
                                format_rate(snap.total_disk_read_bytes_per_sec),
                                None,
                                p,
                            ))
                            .child(flat_kpi(
                                "Velocidad de escritura",
                                format_rate(snap.total_disk_write_bytes_per_sec),
                                None,
                                p,
                            ))
                            .child(flat_kpi(
                                "Temperatura",
                                sens.disk_temp_c
                                    .map(|t| format!("{t:.0} °C"))
                                    .unwrap_or_else(|| "—".to_string()),
                                None,
                                p,
                            )),
                    )
                    .child(
                        v_flex()
                            .w(px(310.))
                            .flex_shrink_0()
                            .gap_1p5()
                            .child(flat_spec("Capacidad", format_bytes(total_cap), p))
                            .child(flat_spec("Tipo", disk_kind, p))
                            .child(flat_spec("Volúmenes", volumes_str, p))
                            .child(flat_spec(
                                "Temperatura de advertencia",
                                sens.disk_warn_temp_c
                                    .map(|t| format!("{t:.0} °C"))
                                    .unwrap_or_else(|| "—".to_string()),
                                p,
                            )),
                    ),
            )
            .into_any_element()
    }

    fn render_perf_network(
        &self,
        rx_series: Vec<f32>,
        tx_series: Vec<f32>,
        peak_rate: f64,
        scroll_phase: f32,
        p: UiPalette,
    ) -> impl IntoElement {
        let snap = &self.snapshot;
        let primary = snap.hardware.network_adapters.first();
        let title = primary
            .map(|a| a.friendly_name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Red".to_string());
        let model = primary
            .map(|a| a.description.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{} adaptador(es)", snap.networks.len()));

        let ipv4 = primary
            .and_then(|a| a.ipv4_addrs.first().cloned())
            .unwrap_or_else(|| "—".to_string());
        let ipv6 = primary
            .and_then(|a| a.ipv6_addrs.first().cloned())
            .unwrap_or_else(|| "—".to_string());
        let mac = primary
            .map(|a| a.mac_address.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "—".to_string());

        v_flex()
            .size_full()
            .gap_3()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(model),
                    ),
            )
            .child(perf_plot_box_flex(
                "Rendimiento",
                format_rate(peak_rate),
                220.0,
                "Recepción · Envío".to_string(),
                p.network,
                smooth_dual_area_chart(
                    rx_series,
                    tx_series,
                    100.0,
                    p.network,
                    p.network.alpha(0.72),
                    p.grid_line,
                    self.settings.show_chart_grid,
                    1.8,
                    scroll_phase,
                    true,
                    Some(DualChartHover {
                        primary_label: "Recepción",
                        secondary_label: "Envío",
                        unit: ChartHoverUnit::Rate(peak_rate),
                        bg: p.popup_bg,
                        border: p.border_strong,
                        text_primary: p.text_primary,
                        text_secondary: p.text_secondary,
                    }),
                ),
                p,
            ))
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .justify_between()
                    .gap_8()
                    .pt_1()
                    .child(
                        h_flex()
                            .flex_1()
                            .gap_8()
                            .child(flat_kpi(
                                "Recepción",
                                format_rate(snap.total_rx_bytes_per_sec),
                                Some(format_kbps(snap.total_rx_bytes_per_sec)),
                                p,
                            ))
                            .child(flat_kpi(
                                "Envío",
                                format_rate(snap.total_tx_bytes_per_sec),
                                Some(format_kbps(snap.total_tx_bytes_per_sec)),
                                p,
                            )),
                    )
                    .child(
                        v_flex()
                            .w(px(330.))
                            .flex_shrink_0()
                            .gap_1p5()
                            .child(flat_spec(
                                "Tipo de conexión",
                                primary
                                    .map(|a| a.connection_type.clone())
                                    .unwrap_or_else(|| "Ethernet".to_string()),
                                p,
                            ))
                            .child(flat_spec(
                                "Velocidad de enlace",
                                primary
                                    .map(|a| format_link_speed(a.link_speed_bps))
                                    .unwrap_or_else(|| "—".to_string()),
                                p,
                            ))
                            .child(flat_spec("Dirección IPv4", ipv4, p))
                            .child(flat_spec("Dirección IPv6", ipv6, p))
                            .child(flat_spec("Dirección física", mac, p)),
                    ),
            )
            .into_any_element()
    }

    fn render_perf_gpu(
        &self,
        util_series: Vec<f32>,
        temp_series: Vec<f32>,
        vram_series: Vec<f32>,
        scroll_phase: f32,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let gpus = &self.snapshot.gpus;
        let primary = gpus.first();
        let sens = &self.snapshot.sensors;
        let model_name = primary
            .map(|g| g.name.clone())
            .unwrap_or_else(|| "Sin adaptador hardware DXGI".to_string());
        let header = self.perf_section_header("GPU 0".to_string(), model_name, true, false, p, cx);

        let pcie_label = match (sens.gpu_pcie_gen, sens.gpu_pcie_width) {
            (Some(g), Some(w)) => format!("Gen {g} ×{w}"),
            _ => "—".to_string(),
        };

        if self.perf_detail_view {
            return v_flex()
                .gap_3p5()
                .child(header)
                .child(soft_card(
                    "Enlace PCIe",
                    p,
                    h_flex()
                        .w_full()
                        .gap_8()
                        .child(flat_kpi("Enlace actual", pcie_label, None, p))
                        .child(flat_kpi(
                            "Envío",
                            sens.gpu_pcie_tx_kbps
                                .map(|k| format!("{k} KB/s"))
                                .unwrap_or_else(|| "—".to_string()),
                            None,
                            p,
                        ))
                        .child(flat_kpi(
                            "Recepción",
                            sens.gpu_pcie_rx_kbps
                                .map(|k| format!("{k} KB/s"))
                                .unwrap_or_else(|| "—".to_string()),
                            None,
                            p,
                        )),
                ))
                .child(soft_card(
                    "Límites térmicos y de energía",
                    p,
                    h_flex()
                        .w_full()
                        .gap_8()
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1p5()
                                .child(flat_spec(
                                    "Temperatura actual",
                                    sens.gpu_temp_c
                                        .map(|t| format!("{t:.0} °C"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    p,
                                ))
                                .child(flat_spec(
                                    "Temperatura máxima",
                                    sens.gpu_temp_max_c
                                        .map(|t| format!("{t} °C"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    p,
                                )),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1p5()
                                .child(flat_spec(
                                    "Potencia actual",
                                    sens.gpu_power_watts
                                        .map(|w| format!("{w:.1} W"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    p,
                                ))
                                .child(flat_spec(
                                    "Límite de potencia",
                                    sens.gpu_power_limit_watts
                                        .map(|w| format!("{w:.0} W"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    p,
                                )),
                        ),
                ))
                .child(
                    v_flex()
                        .gap_2()
                        .children(gpus.iter().map(|gpu| {
                            v_flex()
                                .px_3p5()
                                .py_2p5()
                                .rounded(px(8.))
                                .bg(p.surface.alpha(0.68))
                                .border_1()
                                .border_color(p.border_subtle)
                                .gap_1p5()
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .items_center()
                                                .child(
                                                    Icon::new(IconName::Gauge)
                                                        .size(px(14.))
                                                        .text_color(p.gpu),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(p.text_primary)
                                                        .child(format!("{} · {}", gpu.vendor, gpu.name)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_features(tabular_nums())
                                                .text_color(p.text_secondary)
                                                .child(format!(
                                                    "VRAM {} / {} · Compartida {}",
                                                    format_bytes(gpu.vram_used_bytes),
                                                    format_bytes(gpu.dedicated_vram_bytes),
                                                    format_bytes(gpu.shared_memory_bytes),
                                                )),
                                        ),
                                )
                                .child(thin_bar(gpu.vram_usage_percent(), p.gpu, p.border_subtle))
                        })),
                )
                .into_any_element();
        }

        let shared_pct_series = vec![0.0_f32, 0.0_f32];

        v_flex()
            .size_full()
            .gap_3()
            .child(header)
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h(px(130.))
                    .gap_3()
                    .child(
                        v_flex().flex_1().h_full().min_w_0().child(perf_plot_box_flex(
                            "Utilización del motor (3D)",
                            "100%".to_string(),
                            120.0,
                            String::new(),
                            p.gpu,
                            smooth_area_chart(
                                util_series,
                                100.0,
                                p.gpu,
                                p.grid_line,
                                self.settings.show_chart_grid,
                                1.6,
                                scroll_phase,
                                true,
                            ),
                            p,
                        )),
                    )
                    .child(
                        v_flex().flex_1().h_full().min_w_0().child(perf_plot_box_flex(
                            "Temperatura de GPU",
                            "100 °C".to_string(),
                            120.0,
                            String::new(),
                            p.gpu,
                            smooth_area_chart(
                                temp_series,
                                100.0,
                                p.gpu,
                                p.grid_line,
                                self.settings.show_chart_grid,
                                1.6,
                                scroll_phase,
                                true,
                            ),
                            p,
                        )),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h(px(130.))
                    .gap_3()
                    .child(
                        v_flex().flex_1().h_full().min_w_0().child(perf_plot_box_flex(
                            "Memoria dedicada de GPU",
                            primary
                                .map(|g| format_bytes(g.dedicated_vram_bytes))
                                .unwrap_or_else(|| "0 B".to_string()),
                            120.0,
                            String::new(),
                            p.gpu,
                            smooth_area_chart(
                                vram_series,
                                100.0,
                                p.gpu,
                                p.grid_line,
                                self.settings.show_chart_grid,
                                1.6,
                                scroll_phase,
                                true,
                            ),
                            p,
                        )),
                    )
                    .child(
                        v_flex().flex_1().h_full().min_w_0().child(perf_plot_box_flex(
                            "Memoria compartida de GPU",
                            primary
                                .map(|g| format_bytes(g.shared_memory_bytes))
                                .unwrap_or_else(|| "0 B".to_string()),
                            120.0,
                            String::new(),
                            p.gpu,
                            smooth_area_chart(
                                shared_pct_series,
                                100.0,
                                p.gpu,
                                p.grid_line,
                                self.settings.show_chart_grid,
                                1.4,
                                scroll_phase,
                                false,
                            ),
                            p,
                        )),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .justify_between()
                    .gap_8()
                    .pt_1()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_3()
                            .child(
                                h_flex()
                                    .gap_5()
                                    .flex_wrap()
                                    .child(flat_kpi(
                                        "Uso",
                                        sens.gpu_util_percent
                                            .map(|u| format!("{u}%"))
                                            .unwrap_or_else(|| "—".to_string()),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Memoria dedicada",
                                        primary
                                            .map(|g| {
                                                format!(
                                                    "{} / {}",
                                                    format_bytes(g.vram_used_bytes),
                                                    format_bytes(g.dedicated_vram_bytes)
                                                )
                                            })
                                            .unwrap_or_else(|| "—".to_string()),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Memoria compartida",
                                        primary
                                            .map(|g| format_bytes(g.shared_memory_bytes))
                                            .unwrap_or_else(|| "—".to_string()),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Temperatura GPU",
                                        sens.gpu_temp_c
                                            .map(|t| format!("{t:.0} °C"))
                                            .unwrap_or_else(|| "—".to_string()),
                                        None,
                                        p,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .gap_5()
                                    .flex_wrap()
                                    .child(flat_kpi(
                                        "Ventilador",
                                        sens.gpu_fan_percent
                                            .map(|f| format!("{f}%"))
                                            .unwrap_or_else(|| "—".to_string()),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Frecuencia núcleo",
                                        sens.gpu_clock_mhz
                                            .map(|m| format!("{m} MHz"))
                                            .unwrap_or_else(|| "—".to_string()),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Frecuencia memoria",
                                        sens.gpu_mem_clock_mhz
                                            .map(|m| format!("{m} MHz"))
                                            .unwrap_or_else(|| "—".to_string()),
                                        None,
                                        p,
                                    ))
                                    .child(flat_kpi(
                                        "Potencia",
                                        sens.gpu_power_watts
                                            .map(|w| format!("{w:.1} W"))
                                            .unwrap_or_else(|| "—".to_string()),
                                        None,
                                        p,
                                    )),
                            ),
                    )
                    .child(
                        v_flex()
                            .w(px(310.))
                            .flex_shrink_0()
                            .gap_1p5()
                            .child(flat_spec(
                                "Fabricante",
                                primary
                                    .map(|g| g.vendor.clone())
                                    .unwrap_or_else(|| "—".to_string()),
                                p,
                            ))
                            .child(flat_spec(
                                "Versión del controlador",
                                sens.gpu_driver_version
                                    .clone()
                                    .unwrap_or_else(|| "—".to_string()),
                                p,
                            ))
                            .child(flat_spec(
                                "Límite de potencia",
                                sens.gpu_power_limit_watts
                                    .map(|w| format!("{w:.0} W"))
                                    .unwrap_or_else(|| "—".to_string()),
                                p,
                            ))
                            .child(flat_spec(
                                "Temperatura máxima",
                                sens.gpu_temp_max_c
                                    .map(|t| format!("{t} °C"))
                                    .unwrap_or_else(|| "—".to_string()),
                                p,
                            ))
                            .child(flat_spec(
                                "Frecuencia máx. núcleo",
                                sens.gpu_max_clock_mhz
                                    .map(|m| format!("{m} MHz"))
                                    .unwrap_or_else(|| "—".to_string()),
                                p,
                            ))
                            .child(flat_spec("Enlace PCIe", pcie_label, p)),
                    ),
            )
            .into_any_element()
    }
}

fn perf_plot_box_flex(
    left_label: &'static str,
    right_max: String,
    min_height_px: f32,
    bottom_note: String,
    accent: Hsla,
    chart: impl IntoElement,
    p: UiPalette,
) -> impl IntoElement {
    v_flex()
        .w_full()
        .h_full()
        .flex_1()
        .min_h(px(min_height_px))
        .gap_1()
        .child(
            h_flex()
                .justify_between()
                .text_size(px(11.))
                .font_features(tabular_nums())
                .child(div().text_color(p.text_muted).child(left_label))
                .child(div().text_color(p.text_muted).child(right_max)),
        )
        .child(
            v_flex()
                .w_full()
                .flex_1()
                .min_h(px((min_height_px - 36.0).max(80.0)))
                .rounded(px(6.))
                .bg(p.plot_bg)
                .border_1()
                .border_color(p.plot_border)
                .p(px(1.))
                .child(chart),
        )
        .child(
            h_flex()
                .justify_between()
                .text_size(px(11.))
                .text_color(p.text_muted)
                .child("60 segundos")
                .child(if bottom_note.is_empty() {
                    div().child("0").into_any_element()
                } else if let Some((l1, l2)) = bottom_note.split_once(" · ") {
                    h_flex()
                        .items_center()
                        .gap_3()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(div().w(px(10.)).h(px(2.)).rounded_full().bg(accent))
                                .child(div().text_color(p.text_secondary).child(l1.to_string())),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    h_flex()
                                        .gap(px(2.))
                                        .child(div().w(px(4.)).h(px(2.)).rounded_full().bg(accent.alpha(0.72)))
                                        .child(div().w(px(4.)).h(px(2.)).rounded_full().bg(accent.alpha(0.72))),
                                )
                                .child(div().text_color(p.text_muted).child(l2.to_string())),
                        )
                        .into_any_element()
                } else {
                    div().child(bottom_note).into_any_element()
                }),
        )
}

fn perf_plot_box(
    left_label: &'static str,
    right_max: String,
    height_px: f32,
    bottom_note: String,
    _accent: Hsla,
    chart: impl IntoElement,
    p: UiPalette,
) -> impl IntoElement {
    v_flex()
        .w_full()
        .gap_1()
        .child(
            h_flex()
                .justify_between()
                .text_size(px(11.))
                .font_features(tabular_nums())
                .child(div().text_color(p.text_muted).child(left_label))
                .child(div().text_color(p.text_muted).child(right_max)),
        )
        .child(
            div()
                .w_full()
                .h(px(height_px))
                .rounded(px(6.))
                .bg(p.plot_bg)
                .border_1()
                .border_color(p.plot_border)
                .p(px(1.))
                .child(chart),
        )
        .child(
            h_flex()
                .justify_between()
                .text_size(px(11.))
                .text_color(p.text_muted)
                .child("60 segundos")
                .child(if bottom_note.is_empty() {
                    "0".to_string()
                } else {
                    bottom_note
                }),
        )
}

fn flat_kpi(
    label: &'static str,
    value: String,
    sub: Option<String>,
    p: UiPalette,
) -> impl IntoElement {
    let (num_part, unit_part) = split_value_unit(&value);
    let num_owned = num_part.to_string();
    let unit_owned = unit_part.map(|u| u.to_string());

    v_flex()
        .min_w(px(90.))
        .gap(px(2.))
        .child(div().text_size(px(11.)).text_color(p.text_muted).child(label))
        .child(
            h_flex()
                .items_baseline()
                .gap_1()
                .font_features(tabular_nums())
                .child(
                    div()
                        .text_size(px(22.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.text_primary)
                        .child(num_owned),
                )
                .when_some(unit_owned, |row, u| {
                    row.child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_secondary)
                            .child(u),
                    )
                }),
        )
        .when_some(sub, |col, s| {
            col.child(
                div()
                    .text_size(px(11.))
                    .font_features(tabular_nums())
                    .text_color(p.text_muted)
                    .child(s),
            )
        })
}

fn flat_spec(label: &'static str, value: String, p: UiPalette) -> impl IntoElement {
    h_flex()
        .w_full()
        .items_center()
        .gap_3()
        .text_xs()
        .font_features(tabular_nums())
        .child(
            div()
                .w(px(160.))
                .flex_shrink_0()
                .text_color(p.text_muted)
                .truncate()
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_primary)
                .truncate()
                .child(value),
        )
}

fn soft_card(title: &'static str, p: UiPalette, body: impl IntoElement) -> impl IntoElement {
    v_flex()
        .w_full()
        .px_4()
        .py_3p5()
        .rounded(px(8.))
        .bg(p.card_bg)
        .border_1()
        .border_color(p.card_border)
        .gap_2p5()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .child(title),
        )
        .child(body)
}

fn legend_dot(color: Hsla, label: String) -> impl IntoElement {
    h_flex()
        .items_center()
        .gap_1p5()
        .child(div().size(px(7.)).rounded(px(2.)).bg(color))
        .child(label)
}

fn thin_bar(percent: f32, fill: Hsla, track: Hsla) -> impl IntoElement {
    let clamped = percent.clamp(0.0, 100.0) / 100.0;
    div()
        .w_full()
        .h(px(5.))
        .rounded_full()
        .bg(track)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(clamped))
                .rounded_full()
                .bg(fill),
        )
}

fn fmt_raw(val: u128, hex: bool) -> String {
    if hex {
        format!("0x{:X}", val)
    } else {
        val.to_string()
    }
}

fn disk_feature_pill(label: &'static str, supported: bool, p: UiPalette) -> impl IntoElement {
    div()
        .px_2()
        .py_0p5()
        .rounded(px(4.))
        .bg(if supported {
            p.surface_elevated
        } else {
            p.canvas_bg.alpha(0.4)
        })
        .border_1()
        .border_color(p.border_subtle)
        .text_size(px(10.))
        .text_color(if supported {
            p.text_primary
        } else {
            p.text_muted
        })
        .child(label)
}

fn smart_column(
    title: &'static str,
    rows: Vec<(&'static str, String, String)>,
    p: UiPalette,
) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            h_flex()
                .w_full()
                .pb_1()
                .border_b_1()
                .border_color(p.border_subtle.alpha(0.5))
                .text_size(px(11.))
                .text_color(p.text_muted)
                .child(div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().w(px(74.)).flex_shrink_0().flex().justify_end().child("Valor"))
                .child(div().w(px(76.)).flex_shrink_0().flex().justify_end().child("Sin proc.")),
        )
        .children(rows.into_iter().map(|(label, val, raw)| {
            h_flex()
                .w_full()
                .py_0p5()
                .items_center()
                .text_size(px(11.))
                .font_features(tabular_nums())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(p.text_secondary)
                        .truncate()
                        .child(label),
                )
                .child(
                    div()
                        .w(px(74.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_primary)
                        .child(val),
                )
                .child(
                    div()
                        .w(px(76.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .text_color(p.text_muted)
                        .truncate()
                        .child(raw),
                )
        }))
}

fn sensor_kv(label: &'static str, value: String, p: UiPalette) -> impl IntoElement {
    v_flex()
        .gap(px(2.))
        .child(div().text_size(px(11.)).text_color(p.text_muted).child(label))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tabular_nums())
                .text_color(p.text_primary)
                .child(value),
        )
}

fn timing_cell(
    label: &'static str,
    value: impl Into<SharedString>,
    p: UiPalette,
) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(div().text_size(px(11.)).text_color(p.text_muted).child(label))
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tabular_nums())
                .text_color(p.text_primary)
                .child(value.into()),
        )
}

fn memory_matrix_row(
    label: &'static str,
    values: Vec<String>,
    p: UiPalette,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .py_1()
        .gap_4()
        .items_center()
        .text_xs()
        .font_features(tabular_nums())
        .child(
            div()
                .w(px(180.))
                .flex_shrink_0()
                .text_color(p.text_muted)
                .child(label),
        )
        .children(values.into_iter().map(|v| {
            div()
                .flex_1()
                .min_w_0()
                .text_color(p.text_primary)
                .truncate()
                .child(v)
        }))
}
