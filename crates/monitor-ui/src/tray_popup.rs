use std::sync::{Arc, Mutex};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::format::{format_percent, format_rate};
use monitor_core::{TrayWorkArea, show_main_window};

use crate::charts::smooth_area_chart;
use crate::palette::{UiPalette, process_avatar_hue, tabular_nums};
use crate::{MonitorTab, MonitorView};

#[derive(Clone)]
pub(crate) struct TraySharedState {
    pub cpu_pct: f32,
    pub cpu_temp_c: Option<f32>,
    pub mem_pct: f32,
    pub mem_used_bytes: u64,
    pub mem_total_bytes: u64,
    pub gpu_pct: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub disk_io_bps: f64,
    pub taskbar_style: String,
    pub warn_cpu: f32,
    pub crit_cpu: f32,
    pub warn_mem: f32,
    pub crit_mem: f32,
    pub warn_gpu: f32,
    pub crit_gpu: f32,
    pub cpu_series: Vec<f32>,
    pub mem_series: Vec<f32>,
    pub gpu_series: Vec<f32>,
    pub net_series: Vec<f32>,
    pub top_processes: Vec<(String, f32)>,
    pub paused: bool,
    pub palette: UiPalette,
}

impl Default for TraySharedState {
    fn default() -> Self {
        Self {
            cpu_pct: 0.0,
            cpu_temp_c: None,
            mem_pct: 0.0,
            mem_used_bytes: 0,
            mem_total_bytes: 0,
            gpu_pct: None,
            gpu_temp_c: None,
            net_rx_bps: 0.0,
            net_tx_bps: 0.0,
            disk_io_bps: 0.0,
            taskbar_style: "compact".to_string(),
            warn_cpu: 80.0,
            crit_cpu: 95.0,
            warn_mem: 80.0,
            crit_mem: 95.0,
            warn_gpu: 80.0,
            crit_gpu: 95.0,
            cpu_series: vec![0.0, 0.0],
            mem_series: vec![0.0, 0.0],
            gpu_series: vec![0.0, 0.0],
            net_series: vec![0.0, 0.0],
            top_processes: Vec::new(),
            paused: false,
            palette: UiPalette::for_mode(
                true,
                crate::palette::BackdropMode::MicaAlt,
                crate::palette::AccentPreset::Cyan,
            ),
        }
    }
}

pub(crate) fn popup_bounds_above_taskbar(
    anchor_x: f32,
    work: TrayWorkArea,
    w: f32,
    h: f32,
) -> Bounds<Pixels> {
    let margin = 10.0;
    let x = (anchor_x - w * 0.5)
        .max(work.left + margin)
        .min((work.right - w - margin).max(work.left + margin));
    let y = (work.bottom - h - margin).max(work.top + margin);
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}

pub(crate) struct TrayHoverView {
    pub shared: Arc<Mutex<TraySharedState>>,
}

impl Render for TrayHoverView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let st = self.shared.lock().map(|g| g.clone()).unwrap_or_default();
        let p = st.palette;
        let card_bg = p.popup_bg;
        let track_bg = p.track_bg;

        v_flex()
            .size_full()
            .p_3()
            .bg(card_bg)
            .border_1()
            .border_color(p.border_strong)
            .rounded(px(10.))
            .gap_2()
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(tray_brand_badge(p))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("TaskPulse"),
                    ),
            )
            .child(
                v_flex()
                    .gap_1p5()
                    .child(hover_bar_row(
                        "CPU",
                        st.cpu_pct,
                        st.cpu_temp_c,
                        p.cpu,
                        track_bg,
                        p,
                    ))
                    .child(hover_bar_row(
                        "Memoria",
                        st.mem_pct,
                        None,
                        p.memory,
                        track_bg,
                        p,
                    ))
                    .child(hover_bar_row(
                        "GPU",
                        st.gpu_pct.unwrap_or(0.0),
                        st.gpu_temp_c,
                        p.gpu,
                        track_bg,
                        p,
                    ))
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .font_features(tabular_nums())
                            .child(div().text_color(p.text_secondary).child("Red"))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(format!(
                                        "↓ {}  ↑ {}",
                                        format_rate(st.net_rx_bps),
                                        format_rate(st.net_tx_bps)
                                    )),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .pt_1p5()
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .gap(px(2.))
                    .text_size(px(11.))
                    .text_color(p.text_muted)
                    .child("Clic: mostrar u ocultar la ventana")
                    .child("Clic derecho: abrir el panel rápido"),
            )
    }
}

pub(crate) struct TrayQuickPanelView {
    pub shared: Arc<Mutex<TraySharedState>>,
    pub main_view: WeakEntity<MonitorView>,
    _activation_sub: Subscription,
}

impl TrayQuickPanelView {
    pub fn new(
        shared: Arc<Mutex<TraySharedState>>,
        main_view: WeakEntity<MonitorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sub = cx.observe_window_activation(window, |_, window, _| {
            if !window.is_window_active() {
                window.remove_window();
            }
        });
        Self {
            shared,
            main_view,
            _activation_sub: sub,
        }
    }
}

impl Render for TrayQuickPanelView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.shared.lock().map(|g| g.clone()).unwrap_or_default();
        let p = st.palette;
        let card_bg = p.popup_bg;
        let tile_bg = if p.is_dark { p.card_bg } else { p.surface };

        let mut proc_rows: Vec<AnyElement> = Vec::with_capacity(3);
        for (idx, (name, cpu)) in st.top_processes.iter().take(3).enumerate() {
            let hue = process_avatar_hue(name);
            let avatar_bg = hsla(hue, 0.58, if p.is_dark { 0.48 } else { 0.52 }, 0.24);
            let avatar_fg = hsla(hue, 0.65, if p.is_dark { 0.72 } else { 0.36 }, 1.0);
            let ch = name
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase().to_string())
                .unwrap_or_else(|| "?".to_string());

            proc_rows.push(
                h_flex()
                    .id(("tray-proc", idx))
                    .w_full()
                    .h(px(24.))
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
                                    .size(px(18.))
                                    .flex_shrink_0()
                                    .rounded(px(4.))
                                    .bg(avatar_bg)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(avatar_fg)
                                    .child(ch),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_primary)
                                    .truncate()
                                    .child(name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(tabular_nums())
                            .text_color(p.text_primary)
                            .child(format_percent(*cpu)),
                    )
                    .into_any_element(),
            );
        }

        let used_gb = st.mem_used_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        let total_gb = st.mem_total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);

        v_flex()
            .size_full()
            .p_3()
            .bg(card_bg)
            .border_1()
            .border_color(p.border_strong)
            .rounded(px(12.))
            .justify_between()
            .gap_2()
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(tray_brand_badge(p))
                            .child(
                                v_flex()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child("TaskPulse"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(p.text_muted)
                                            .child(format!("v{}", monitor_core::CURRENT_VERSION)),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(quick_metric_tile(
                                IconName::Cpu,
                                "CPU",
                                st.cpu_temp_c.map(|t| format!("{t:.0} °C")),
                                format_percent(st.cpu_pct),
                                st.cpu_series,
                                p.cpu,
                                tile_bg,
                                p,
                            ))
                            .child(quick_metric_tile(
                                IconName::MemoryStick,
                                "Memoria",
                                Some(format!("{used_gb:.1} / {total_gb:.1} GB")),
                                format_percent(st.mem_pct),
                                st.mem_series,
                                p.memory,
                                tile_bg,
                                p,
                            )),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(quick_metric_tile(
                                IconName::Gauge,
                                "GPU",
                                st.gpu_temp_c.map(|t| format!("{t:.0} °C")),
                                st.gpu_pct
                                    .map(format_percent)
                                    .unwrap_or_else(|| "—".to_string()),
                                st.gpu_series,
                                p.gpu,
                                tile_bg,
                                p,
                            ))
                            .child(quick_metric_tile(
                                IconName::Network,
                                "Red",
                                Some(format!("↑ {}", format_rate(st.net_tx_bps))),
                                format!("↓ {}", format_rate(st.net_rx_bps)),
                                st.net_series,
                                p.network,
                                tile_bg,
                                p,
                            )),
                    )
                    .child(
                        v_flex()
                            .pt_1()
                            .gap_1()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .text_size(px(11.))
                                    .text_color(p.text_muted)
                                    .child("Más activos")
                                    .child("CPU"),
                            )
                            .children(proc_rows),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .pt_2()
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        Button::new("tray-open-btn")
                            .small()
                            .primary()
                            .cursor_pointer()
                            .icon(Icon::new(IconName::PanelTop))
                            .label("Abrir TaskPulse")
                            .on_click(cx.listener(|this, _, window, cx| {
                                show_main_window();
                                let _ = this.main_view.update(cx, |v, cx| {
                                    v.apply_tray_reopen_tab(cx);
                                });
                                window.remove_window();
                            })),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("tray-pause-btn")
                                    .small()
                                    .ghost()
                                    .cursor_pointer()
                                    .icon(Icon::new(if st.paused {
                                        IconName::Play
                                    } else {
                                        IconName::Pause
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let _ = this.main_view.update(cx, |v, cx| {
                                            v.toggle_pause(cx);
                                        });
                                    })),
                            )
                            .child(
                                Button::new("tray-settings-btn")
                                    .small()
                                    .ghost()
                                    .cursor_pointer()
                                    .icon(Icon::new(IconName::Settings))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        show_main_window();
                                        let _ = this.main_view.update(cx, |v, cx| {
                                            v.set_tab(MonitorTab::Settings, cx);
                                        });
                                        window.remove_window();
                                    })),
                            )
                            .child(
                                Button::new("tray-exit-btn")
                                    .small()
                                    .ghost()
                                    .cursor_pointer()
                                    .icon(Icon::new(IconName::LogOut))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        window.remove_window();
                                        let _ = this.main_view.update(cx, |v, cx| {
                                            v.quit_app(cx);
                                        });
                                    })),
                            ),
                    ),
            )
    }
}

fn tray_brand_badge(p: UiPalette) -> impl IntoElement {
    div()
        .size(px(22.))
        .flex_shrink_0()
        .rounded(px(6.))
        .bg(p.accent.alpha(0.16))
        .border_1()
        .border_color(p.accent.alpha(0.45))
        .flex()
        .items_center()
        .justify_center()
        .child(
            Icon::new(IconName::Activity)
                .size(px(13.))
                .text_color(p.accent),
        )
}

fn hover_bar_row(
    label: &'static str,
    pct: f32,
    temp_c: Option<f32>,
    fill_color: Hsla,
    track_bg: Hsla,
    p: UiPalette,
) -> impl IntoElement {
    let clamped = pct.clamp(0.0, 100.0) / 100.0;
    let right_text = match temp_c {
        Some(t) => format!("{pct:.0}% · {t:.0}°C"),
        None => format!("{pct:.0}%"),
    };
    h_flex()
        .w_full()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(54.))
                .flex_shrink_0()
                .text_xs()
                .text_color(p.text_secondary)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .h(px(4.))
                .rounded_full()
                .bg(track_bg)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(clamped))
                        .rounded_full()
                        .bg(fill_color),
                ),
        )
        .child(
            div()
                .w(px(68.))
                .flex_shrink_0()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tabular_nums())
                .text_color(p.text_primary)
                .flex()
                .justify_end()
                .child(right_text),
        )
}

#[allow(clippy::too_many_arguments)]
fn quick_metric_tile(
    icon: IconName,
    title: &'static str,
    top_right: Option<String>,
    big_val: String,
    series: Vec<f32>,
    accent: Hsla,
    bg: Hsla,
    p: UiPalette,
) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w_0()
        .h(px(86.))
        .pt_2()
        .px_2p5()
        .pb_0()
        .rounded(px(8.))
        .bg(bg)
        .border_1()
        .border_color(p.border_subtle)
        .justify_between()
        .overflow_hidden()
        .child(
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .child(Icon::new(icon).size(px(12.)).text_color(accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_secondary)
                                        .child(title),
                                ),
                        )
                        .when_some(top_right, |r, text| {
                            r.child(
                                div()
                                    .text_size(px(10.))
                                    .font_features(tabular_nums())
                                    .text_color(p.text_muted)
                                    .truncate()
                                    .child(text),
                            )
                        }),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .font_features(tabular_nums())
                        .text_color(p.text_primary)
                        .truncate()
                        .child(big_val),
                ),
        )
        .child(
            div()
                .h(px(24.))
                .w_full()
                .child(smooth_area_chart(
                    series,
                    100.0,
                    accent,
                    p.border_subtle,
                    false,
                    1.35,
                    -1.0,
                    false,
                )),
        )
}
