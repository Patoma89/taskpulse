use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::format::{format_bytes, format_percent, format_rate, format_uptime};

use crate::charts::{normalize_rates, smooth_area_chart};
use crate::palette::{UiPalette, card_shadow, tabular_nums};
use crate::{MonitorView, PerfSection};

fn tail_60_f32(deque: &std::collections::VecDeque<f32>) -> Vec<f32> {
    let skip = deque.len().saturating_sub(60);
    deque.iter().skip(skip).copied().collect()
}

fn tail_60_f64(deque: &std::collections::VecDeque<f64>) -> Vec<f64> {
    let skip = deque.len().saturating_sub(60);
    deque.iter().skip(skip).copied().collect()
}

impl MonitorView {
    pub(crate) fn render_performance(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = &self.snapshot;
        let phase = self.scroll_phase();

        let cpu_series = tail_60_f32(&snap.history.cpu_percent);
        let mem_series = tail_60_f32(&snap.history.memory_percent);
        let disk_rates = tail_60_f64(&snap.history.disk_io_bytes_per_sec);
        let (disk_series, disk_peak) = normalize_rates(&disk_rates, 64.0 * 1024.0);
        let rx_tail = tail_60_f64(&snap.history.net_rx_bytes_per_sec);
        let tx_tail = tail_60_f64(&snap.history.net_tx_bytes_per_sec);
        let net_rates: Vec<f64> = rx_tail.into_iter().zip(tx_tail).map(|(r, t)| r + t).collect();
        let (net_series, net_peak) = normalize_rates(&net_rates, 32.0 * 1024.0);
        let gpu_series = tail_60_f32(&snap.history.gpu_vram_percent);

        h_flex()
            .size_full()
            .child(
                v_flex()
                    .w(px(244.))
                    .h_full()
                    .flex_shrink_0()
                    .p_3()
                    .gap_2()
                    .bg(p.shell_bg.alpha(0.45))
                    .border_r_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .px_1()
                            .pb_1()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_muted)
                            .child("DISPOSITIVOS"),
                    )
                    .child(self.perf_rail_card(
                        "rail-cpu",
                        PerfSection::Cpu,
                        IconName::Cpu,
                        "CPU",
                        format_percent(snap.cpu_total_percent),
                        format!("{} MHz", snap.cpu_frequency_mhz),
                        cpu_series.clone(),
                        p.cpu,
                        phase,
                        p,
                        cx,
                    ))
                    .child(self.perf_rail_card(
                        "rail-mem",
                        PerfSection::Memory,
                        IconName::MemoryStick,
                        "Memoria",
                        format_percent(snap.memory.usage_percent()),
                        format!(
                            "{} / {}",
                            format_bytes(snap.memory.used_bytes),
                            format_bytes(snap.memory.total_bytes),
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
                        IconName::HardDrive,
                        "Discos",
                        format_rate(snap.total_disk_io_bytes_per_sec),
                        format!("{} volumen(es)", snap.disks.len()),
                        disk_series.clone(),
                        p.disk,
                        phase,
                        p,
                        cx,
                    ))
                    .child(self.perf_rail_card(
                        "rail-net",
                        PerfSection::Network,
                        IconName::Network,
                        "Red",
                        format_rate(snap.total_rx_bytes_per_sec + snap.total_tx_bytes_per_sec),
                        format!(
                            "↓ {} · ↑ {}",
                            format_rate(snap.total_rx_bytes_per_sec),
                            format_rate(snap.total_tx_bytes_per_sec)
                        ),
                        net_series.clone(),
                        p.network,
                        phase,
                        p,
                        cx,
                    ))
                    .when_some(snap.gpus.first(), |rail, gpu| {
                        rail.child(self.perf_rail_card(
                            "rail-gpu",
                            PerfSection::Gpu,
                            IconName::Gauge,
                            "GPU",
                            format_percent(gpu.vram_usage_percent()),
                            gpu.name.clone(),
                            gpu_series.clone(),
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
                    .overflow_y_scroll()
                    .p_5()
                    .gap_4()
                    .child(match self.perf_section {
                        PerfSection::Cpu => self
                            .render_perf_cpu(cpu_series, phase, p)
                            .into_any_element(),
                        PerfSection::Memory => self
                            .render_perf_memory(mem_series, phase, p)
                            .into_any_element(),
                        PerfSection::Disks => self
                            .render_perf_disks(disk_series, disk_peak, phase, p)
                            .into_any_element(),
                        PerfSection::Network => self
                            .render_perf_network(net_series, net_peak, phase, p)
                            .into_any_element(),
                        PerfSection::Gpu => self
                            .render_perf_gpu(gpu_series, phase, p)
                            .into_any_element(),
                    }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn perf_rail_card(
        &self,
        id: &'static str,
        section: PerfSection,
        icon: IconName,
        title: &'static str,
        metric: String,
        subtitle: String,
        series: Vec<f32>,
        accent: Hsla,
        scroll_phase: f32,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.perf_section == section;
        let bg = if active { p.surface_elevated } else { p.surface };
        let border = if active { p.border_strong } else { p.border_subtle };

        h_flex()
            .id(id)
            .p_2p5()
            .rounded(px(8.))
            .bg(bg)
            .hover(move |s| s.bg(p.surface_elevated))
            .border_1()
            .border_color(border)
            .when(active, |el| el.shadow(card_shadow(p.is_dark)))
            .cursor_pointer()
            .items_center()
            .gap_2p5()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_perf_section(section, cx);
            }))
            .child(
                div()
                    .w(px(3.))
                    .h(px(32.))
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
                    .gap_0p5()
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .items_center()
                                    .child(Icon::new(icon).size(px(13.)).text_color(accent))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child(title),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .font_features(tabular_nums())
                                    .text_color(accent)
                                    .child(metric),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(p.text_muted)
                            .truncate()
                            .child(subtitle),
                    )
                    .child(div().h(px(28.)).pt_1().child(smooth_area_chart(
                        series,
                        100.0,
                        accent,
                        p.border_subtle,
                        false,
                        1.3,
                        scroll_phase,
                        false,
                    ))),
            )
    }

    fn render_perf_cpu(
        &self,
        series: Vec<f32>,
        scroll_phase: f32,
        p: UiPalette,
    ) -> impl IntoElement {
        let snap = &self.snapshot;
        let perf = &snap.perf;
        let physical = snap
            .physical_cores
            .map(|c| c.to_string())
            .unwrap_or_else(|| "—".to_string());

        v_flex()
            .gap_4()
            .child(hero_header(
                "CPU",
                snap.cpu_brand.clone(),
                format_percent(snap.cpu_total_percent),
                p.cpu,
                p,
            ))
            .child(hero_chart_card(
                "Utilización en los últimos 60 segundos (pasa el cursor para inspeccionar)",
                "100%".to_string(),
                series,
                p.cpu,
                scroll_phase,
                p,
            ))
            .child(
                // 2-column hardware detail matrix matching the requested telemetry layout
                h_flex()
                    .w_full()
                    .gap_6()
                    .p_4()
                    .rounded(px(10.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .shadow(card_shadow(p.is_dark))
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_3()
                            .child(
                                h_flex()
                                    .gap_5()
                                    .child(big_kpi("Uso", format_percent(snap.cpu_total_percent), p))
                                    .child(big_kpi(
                                        "Velocidad",
                                        format!("{:.2} GHz", snap.cpu_frequency_mhz as f64 / 1000.0),
                                        p,
                                    ))
                                    .child(big_kpi(
                                        "Procesos",
                                        snap.processes.len().to_string(),
                                        p,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .gap_5()
                                    .child(big_kpi(
                                        "Subprocesos",
                                        perf.thread_count.to_string(),
                                        p,
                                    ))
                                    .child(big_kpi(
                                        "Identificadores",
                                        perf.handle_count.to_string(),
                                        p,
                                    ))
                                    .child(big_kpi(
                                        "Tiempo activo",
                                        format_uptime(snap.uptime_secs),
                                        p,
                                    )),
                            ),
                    )
                    .child(
                        v_flex()
                            .w(px(280.))
                            .flex_shrink_0()
                            .gap_1p5()
                            .child(spec_row("Velocidad base", format!("{} MHz", snap.cpu_frequency_mhz), p))
                            .child(spec_row("Núcleos físicos", physical, p))
                            .child(spec_row("Procesadores lógicos", snap.logical_cores.to_string(), p))
                            .child(spec_row("En caché", format_bytes(perf.system_cache_bytes), p))
                            .child(spec_row("Bloque paginado", format_bytes(perf.kernel_paged_bytes), p))
                            .child(spec_row("Bloque no paginado", format_bytes(perf.kernel_nonpaged_bytes), p)),
                    ),
            )
            .child(
                v_flex()
                    .p_3p5()
                    .rounded(px(10.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .shadow(card_shadow(p.is_dark))
                    .gap_2p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(format!("Carga por procesador lógico ({})", snap.cores.len())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .children(snap.cores.iter().map(|core| {
                                let core_series: Vec<f32> = snap
                                    .history
                                    .per_core_percent
                                    .get(core.index)
                                    .map(|q| q.iter().copied().collect())
                                    .unwrap_or_else(|| vec![core.usage_percent]);
                                v_flex()
                                    .w(px(132.))
                                    .p_2()
                                    .rounded(px(8.))
                                    .bg(p.canvas_bg)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .text_xs()
                                            .font_features(tabular_nums())
                                            .child(
                                                div()
                                                    .text_color(p.text_muted)
                                                    .child(format!("#{}", core.index)),
                                            )
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text_primary)
                                                    .child(format_percent(core.usage_percent)),
                                            ),
                                    )
                                    .child(div().h(px(28.)).child(smooth_area_chart(
                                        core_series,
                                        100.0,
                                        p.cpu,
                                        p.border_subtle,
                                        false,
                                        1.2,
                                        scroll_phase,
                                        false,
                                    )))
                            })),
                    ),
            )
    }

    fn render_perf_memory(
        &self,
        series: Vec<f32>,
        scroll_phase: f32,
        p: UiPalette,
    ) -> impl IntoElement {
        let mem = &self.snapshot.memory;
        let perf = &self.snapshot.perf;

        v_flex()
            .gap_4()
            .child(hero_header(
                "Memoria RAM",
                format!(
                    "{} en uso de {} instalados",
                    format_bytes(mem.used_bytes),
                    format_bytes(mem.total_bytes)
                ),
                format_percent(mem.usage_percent()),
                p.memory,
                p,
            ))
            .child(hero_chart_card(
                "Uso de memoria (últimos 60 segundos)",
                format_bytes(mem.total_bytes),
                series,
                p.memory,
                scroll_phase,
                p,
            ))
            .child(
                v_flex()
                    .p_3p5()
                    .rounded(px(10.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .shadow(card_shadow(p.is_dark))
                    .gap_2()
                    .child(
                        h_flex()
                            .justify_between()
                            .text_xs()
                            .font_features(tabular_nums())
                            .child(div().text_color(p.text_secondary).child("Composición de memoria"))
                            .child(
                                div()
                                    .text_color(p.text_muted)
                                    .child(format_percent(mem.usage_percent())),
                            ),
                    )
                    .child(thin_bar(mem.usage_percent(), p.memory, p.border_subtle)),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(stat_tile("En uso", format_bytes(mem.used_bytes), p))
                    .child(stat_tile("Disponible", format_bytes(mem.available_bytes), p))
                    .child(stat_tile(
                        "Confirmada",
                        format!(
                            "{} / {}",
                            format_bytes(perf.commit_total_bytes),
                            format_bytes(perf.commit_limit_bytes)
                        ),
                        p,
                    ))
                    .child(stat_tile("En caché", format_bytes(perf.system_cache_bytes), p)),
            )
    }

    fn render_perf_disks(
        &self,
        series: Vec<f32>,
        peak_rate: f64,
        scroll_phase: f32,
        p: UiPalette,
    ) -> impl IntoElement {
        let snap = &self.snapshot;

        v_flex()
            .gap_4()
            .child(hero_header(
                "Discos y almacenamiento",
                format!("{} volumen(es) montados", snap.disks.len()),
                format_rate(snap.total_disk_io_bytes_per_sec),
                p.disk,
                p,
            ))
            .child(hero_chart_card(
                "Actividad de lectura/escritura por procesos (últimos 60 s)",
                format!("Pico {}", format_rate(peak_rate)),
                series,
                p.disk,
                scroll_phase,
                p,
            ))
            .child(
                v_flex()
                    .gap_2p5()
                    .children(snap.disks.iter().map(|disk| {
                        v_flex()
                            .p_3p5()
                            .rounded(px(10.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .shadow(card_shadow(p.is_dark))
                            .gap_2()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(
                                                Icon::new(IconName::HardDrive)
                                                    .size(px(15.))
                                                    .text_color(p.disk),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text_primary)
                                                    .child(format!(
                                                        "{} · {}",
                                                        disk.mount_point,
                                                        if disk.name.is_empty() {
                                                            "Volumen local".to_string()
                                                        } else {
                                                            disk.name.clone()
                                                        }
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded(px(4.))
                                                    .bg(p.surface_elevated)
                                                    .text_xs()
                                                    .text_color(p.text_secondary)
                                                    .child(format!("{} · {}", disk.kind, disk.file_system)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_features(tabular_nums())
                                            .text_color(p.text_secondary)
                                            .child(format!(
                                                "{} usados de {} ({} libres)",
                                                format_bytes(disk.used_bytes()),
                                                format_bytes(disk.total_bytes),
                                                format_bytes(disk.available_bytes),
                                            )),
                                    ),
                            )
                            .child(thin_bar(disk.usage_percent(), p.disk, p.border_subtle))
                    })),
            )
    }

    fn render_perf_network(
        &self,
        series: Vec<f32>,
        peak_rate: f64,
        scroll_phase: f32,
        p: UiPalette,
    ) -> impl IntoElement {
        let snap = &self.snapshot;

        v_flex()
            .gap_4()
            .child(hero_header(
                "Red",
                format!("{} adaptador(es) detectados", snap.networks.len()),
                format!("↓ {}", format_rate(snap.total_rx_bytes_per_sec)),
                p.network,
                p,
            ))
            .child(hero_chart_card(
                "Tráfico combinado (últimos 60 segundos)",
                format!("Pico {}", format_rate(peak_rate)),
                series,
                p.network,
                scroll_phase,
                p,
            ))
            .child(
                h_flex()
                    .gap_3()
                    .child(stat_tile(
                        "Descarga actual",
                        format_rate(snap.total_rx_bytes_per_sec),
                        p,
                    ))
                    .child(stat_tile(
                        "Subida actual",
                        format_rate(snap.total_tx_bytes_per_sec),
                        p,
                    )),
            )
            .child(
                v_flex()
                    .gap_2()
                    .children(snap.networks.iter().map(|net| {
                        h_flex()
                            .p_3()
                            .rounded(px(10.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .shadow(card_shadow(p.is_dark))
                            .justify_between()
                            .items_center()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .min_w_0()
                                    .child(
                                        Icon::new(IconName::Wifi)
                                            .size(px(14.))
                                            .text_color(p.network),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_primary)
                                            .truncate()
                                            .child(net.interface_name.clone()),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_4()
                                    .text_xs()
                                    .font_features(tabular_nums())
                                    .child(
                                        div()
                                            .text_color(p.text_secondary)
                                            .child(format!("↓ {}", format_rate(net.rx_bytes_per_sec))),
                                    )
                                    .child(
                                        div()
                                            .text_color(p.text_secondary)
                                            .child(format!("↑ {}", format_rate(net.tx_bytes_per_sec))),
                                    )
                                    .child(
                                        div()
                                            .text_color(p.text_muted)
                                            .child(format!("Total ↓ {}", format_bytes(net.total_rx_bytes))),
                                    ),
                            )
                    })),
            )
    }

    fn render_perf_gpu(
        &self,
        series: Vec<f32>,
        scroll_phase: f32,
        p: UiPalette,
    ) -> impl IntoElement {
        let gpus = &self.snapshot.gpus;
        let primary = gpus.first();

        v_flex()
            .gap_4()
            .child(hero_header(
                "GPU y memoria de video",
                primary
                    .map(|g| format!("{} · {}", g.vendor, g.name))
                    .unwrap_or_else(|| "Sin adaptador hardware DXGI".to_string()),
                primary
                    .map(|g| format_percent(g.vram_usage_percent()))
                    .unwrap_or_else(|| "—".to_string()),
                p.gpu,
                p,
            ))
            .child(hero_chart_card(
                "Uso de VRAM dedicada en los últimos 60 segundos",
                primary
                    .map(|g| format_bytes(g.dedicated_vram_bytes))
                    .unwrap_or_else(|| "0 B".to_string()),
                series,
                p.gpu,
                scroll_phase,
                p,
            ))
            .child(
                v_flex()
                    .gap_2p5()
                    .children(gpus.iter().map(|gpu| {
                        v_flex()
                            .p_3p5()
                            .rounded(px(10.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .shadow(card_shadow(p.is_dark))
                            .gap_2()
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
                                                    .size(px(15.))
                                                    .text_color(p.gpu),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text_primary)
                                                    .child(gpu.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded(px(4.))
                                                    .bg(p.gpu.alpha(0.14))
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.gpu)
                                                    .child(gpu.vendor.clone()),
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
    }
}

fn hero_header(
    title: &'static str,
    subtitle: String,
    value: String,
    accent: Hsla,
    p: UiPalette,
) -> impl IntoElement {
    h_flex()
        .items_end()
        .justify_between()
        .gap_3()
        .child(
            v_flex()
                .gap_0p5()
                .min_w_0()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .truncate()
                        .child(subtitle),
                ),
        )
        .child(
            div()
                .text_2xl()
                .font_weight(FontWeight::BOLD)
                .font_features(tabular_nums())
                .text_color(accent)
                .child(value),
        )
}

fn hero_chart_card(
    title: &'static str,
    top_label: String,
    series: Vec<f32>,
    accent: Hsla,
    scroll_phase: f32,
    p: UiPalette,
) -> impl IntoElement {
    v_flex()
        .p_3p5()
        .rounded(px(10.))
        .bg(p.surface)
        .border_1()
        .border_color(p.border_subtle)
        .shadow(card_shadow(p.is_dark))
        .gap_2()
        .child(
            h_flex()
                .justify_between()
                .text_xs()
                .font_features(tabular_nums())
                .child(div().text_color(p.text_secondary).child(title))
                .child(div().text_color(p.text_muted).child(top_label)),
        )
        .child(
            div()
                .h(px(210.))
                .w_full()
                .rounded(px(6.))
                .bg(p.canvas_bg)
                .border_1()
                .border_color(p.border_subtle)
                .p_1()
                .child(smooth_area_chart(
                    series,
                    100.0,
                    accent,
                    p.border_subtle,
                    true,
                    2.1,
                    scroll_phase,
                    true,
                )),
        )
        .child(
            h_flex()
                .justify_between()
                .text_xs()
                .text_color(p.text_muted)
                .child("-60 segundos")
                .child("Tiempo real · 60 FPS"),
        )
}

fn big_kpi(label: &'static str, value: String, p: UiPalette) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(div().text_xs().text_color(p.text_muted).child(label))
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .font_features(tabular_nums())
                .text_color(p.text_primary)
                .truncate()
                .child(value),
        )
}

fn spec_row(label: &'static str, value: String, p: UiPalette) -> impl IntoElement {
    h_flex()
        .w_full()
        .justify_between()
        .text_xs()
        .font_features(tabular_nums())
        .child(div().text_color(p.text_muted).child(label))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_primary)
                .child(value),
        )
}

fn stat_tile(label: &'static str, value: String, p: UiPalette) -> impl IntoElement {
    v_flex()
        .flex_1()
        .p_3()
        .rounded(px(10.))
        .bg(p.surface)
        .border_1()
        .border_color(p.border_subtle)
        .shadow(card_shadow(p.is_dark))
        .gap_1()
        .child(div().text_xs().text_color(p.text_muted).child(label))
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tabular_nums())
                .text_color(p.text_primary)
                .truncate()
                .child(value),
        )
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
