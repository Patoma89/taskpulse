use std::sync::{Arc, Mutex};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::format::{format_bytes, format_percent, format_rate};
use monitor_core::show_main_window;

use crate::MonitorView;
use crate::charts::mini_sparkline;
use crate::palette::{UiPalette, tabular_nums};
use crate::tray_popup::TraySharedState;

pub(crate) struct DesktopHudView {
    pub shared: Arc<Mutex<TraySharedState>>,
    pub main_weak: WeakEntity<MonitorView>,
}

impl Render for DesktopHudView {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.shared.lock().map(|g| g.clone()).unwrap_or_default();
        let p = st.palette;
        let bg = p.shell_bg;
        let main_weak_close = self.main_weak.clone();

        v_flex()
            .size_full()
            .p_2p5()
            .bg(bg)
            .border_1()
            .border_color(p.card_border)
            .rounded(px(8.))
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .h(px(22.))
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .flex_1()
                            .h_full()
                            .items_center()
                            .gap_1p5()
                            .window_control_area(WindowControlArea::Drag)
                            .child(div().size(px(6.)).rounded_full().bg(p.accent))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("TaskPulse HUD"),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id("hud-open-main")
                                    .size(px(20.))
                                    .rounded(px(5.))
                                    .hover(move |s| s.bg(p.surface_hover))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(|_, _, _| {
                                        show_main_window();
                                    })
                                    .child(
                                        Icon::new(IconName::ExternalLink)
                                            .size(px(11.))
                                            .text_color(p.text_secondary),
                                    ),
                            )
                            .child(
                                div()
                                    .id("hud-close")
                                    .size(px(20.))
                                    .rounded(px(5.))
                                    .hover(move |s| s.bg(p.danger.alpha(0.24)))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(move |_, _, cx| {
                                        let weak = main_weak_close.clone();
                                        cx.spawn(async move |cx| {
                                            cx.background_executor()
                                                .timer(std::time::Duration::from_millis(16))
                                                .await;
                                            let _ = weak.update(cx, |view, cx| {
                                                view.disable_desktop_hud(cx);
                                            });
                                        })
                                        .detach();
                                    })
                                    .child(
                                        Icon::new(IconName::X)
                                            .size(px(11.))
                                            .text_color(p.text_secondary),
                                    ),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .w_full()
                    .gap_1p5()
                    .child(hud_tile(
                        "CPU",
                        format_percent(st.cpu_pct),
                        st.cpu_temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_default(),
                        p.cpu,
                        st.cpu_series,
                        p,
                    ))
                    .child(hud_tile(
                        "RAM",
                        format_percent(st.mem_pct),
                        format_bytes(st.mem_used_bytes),
                        p.memory,
                        st.mem_series,
                        p,
                    )),
            )
            .child(
                h_flex()
                    .flex_1()
                    .w_full()
                    .gap_1p5()
                    .child(hud_tile(
                        "GPU",
                        format_percent(st.gpu_pct.unwrap_or(0.0)),
                        st.gpu_temp_c.map(|t| format!("{t:.0}°C")).unwrap_or_default(),
                        p.gpu,
                        st.gpu_series,
                        p,
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .p_2()
                            .rounded(px(8.))
                            .bg(p.card_bg)
                            .border_1()
                            .border_color(p.border_subtle)
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.network)
                                    .child("RED / DISCO"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_features(tabular_nums())
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .truncate()
                                    .child(format!("↓ {}", format_rate(st.net_rx_bps))),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_features(tabular_nums())
                                    .text_color(p.text_secondary)
                                    .truncate()
                                    .child(format!("↑ {} · {}", format_rate(st.net_tx_bps), format_rate(st.disk_io_bps))),
                            ),
                    ),
            )
    }
}

fn hud_tile(
    label: &'static str,
    value: String,
    extra: String,
    color: Hsla,
    series: Vec<f32>,
    p: UiPalette,
) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .p_2()
        .rounded(px(8.))
        .bg(p.card_bg)
        .border_1()
        .border_color(p.border_subtle)
        .justify_between()
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(label),
                )
                .when(!extra.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(9.5))
                            .font_features(tabular_nums())
                            .text_color(p.text_muted)
                            .child(extra),
                    )
                }),
        )
        .child(
            h_flex()
                .w_full()
                .items_end()
                .justify_between()
                .gap_1()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .font_features(tabular_nums())
                        .text_color(p.text_primary)
                        .child(value),
                )
                .child(
                    div()
                        .w(px(48.))
                        .h(px(18.))
                        .child(mini_sparkline(series, 100.0, color)),
                ),
        )
}

pub(crate) struct TaskbarMiniBarView {
    pub shared: Arc<Mutex<TraySharedState>>,
    pub main_weak: WeakEntity<MonitorView>,
}

impl Render for TaskbarMiniBarView {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.shared.lock().map(|g| g.clone()).unwrap_or_default();
        let p = st.palette;
        let bg = p.shell_bg;
        let main_weak_close = self.main_weak.clone();
        let style = st.taskbar_style.as_str();

        h_flex()
            .size_full()
            .px_2p5()
            .bg(bg)
            .border_1()
            .border_color(p.card_border)
            .rounded(px(8.))
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                h_flex()
                    .flex_1()
                    .h_full()
                    .items_center()
                    .gap_2p5()
                    .window_control_area(WindowControlArea::Drag)
                    .font_features(tabular_nums())
                    .on_mouse_down(MouseButton::Left, |ev, _, _| {
                        if ev.click_count >= 2 {
                            show_main_window();
                        }
                    })
                    .when(style == "curves_2row", |row| {
                        let cpu_col = threshold_color(st.cpu_pct, st.warn_cpu, st.crit_cpu, p.cpu, p);
                        let mem_col = threshold_color(st.mem_pct, st.warn_mem, st.crit_mem, p.memory, p);
                        let gpu_pct = st.gpu_pct.unwrap_or(0.0);
                        let gpu_col = threshold_color(gpu_pct, st.warn_gpu, st.crit_gpu, p.gpu, p);
                        row.gap_1p5()
                            .child(two_row_curve_chip("CPU", format_percent(st.cpu_pct), st.cpu_series, cpu_col, p))
                            .child(two_row_curve_chip("RAM", format_percent(st.mem_pct), st.mem_series, mem_col, p))
                            .child(two_row_curve_chip("GPU", format_percent(gpu_pct), st.gpu_series, gpu_col, p))
                            .child(two_row_curve_chip("RED", format_rate(st.net_rx_bps), st.net_series, p.network, p))
                    })
                    .when(style == "bars", |row| {
                        row.child(mini_bar_chip("CPU", st.cpu_pct, p.cpu, p))
                            .child(mini_bar_chip("RAM", st.mem_pct, p.memory, p))
                            .child(mini_bar_chip("GPU", st.gpu_pct.unwrap_or(0.0), p.gpu, p))
                    })
                    .when(style != "bars" && style != "curves_2row", |row| {
                        row.child(metric_pill_text("CPU", format_percent(st.cpu_pct), p.cpu, p))
                            .child(metric_pill_text("RAM", format_percent(st.mem_pct), p.memory, p))
                            .child(metric_pill_text(
                                "GPU",
                                format_percent(st.gpu_pct.unwrap_or(0.0)),
                                p.gpu,
                                p,
                            ))
                            .when(style == "detailed", |r| {
                                r.child(metric_pill_text(
                                    "T",
                                    st.cpu_temp_c
                                        .map(|t| format!("{t:.0}°"))
                                        .unwrap_or_else(|| "—".to_string()),
                                    p.warning,
                                    p,
                                ))
                            })
                            .child(metric_pill_text(
                                "↓",
                                format_rate(st.net_rx_bps),
                                p.network,
                                p,
                            ))
                    }),
            )
            .child(
                div()
                    .id("tb-mini-close")
                    .size(px(18.))
                    .flex_shrink_0()
                    .rounded_full()
                    .hover(move |s| s.bg(p.danger.alpha(0.24)))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(move |_, _, cx| {
                        let weak = main_weak_close.clone();
                        cx.spawn(async move |cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(16))
                                .await;
                            let _ = weak.update(cx, |view, cx| {
                                view.disable_taskbar_bar(cx);
                            });
                        })
                        .detach();
                    })
                    .child(
                        Icon::new(IconName::X)
                            .size(px(10.))
                            .text_color(p.text_muted),
                    ),
            )
    }
}

fn metric_pill_text(label: &'static str, val: String, color: Hsla, p: UiPalette) -> impl IntoElement {
    h_flex()
        .items_center()
        .gap_1()
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(color)
                .child(label),
        )
        .child(
            div()
                .text_size(px(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .child(val),
        )
}

fn threshold_color(val: f32, warn: f32, crit: f32, base: Hsla, p: UiPalette) -> Hsla {
    if val >= crit {
        p.danger
    } else if val >= warn {
        p.warning
    } else {
        base
    }
}

fn two_row_curve_chip(
    label: &'static str,
    val: String,
    series: Vec<f32>,
    color: Hsla,
    p: UiPalette,
) -> impl IntoElement {
    div()
        .relative()
        .flex_1()
        .min_w(px(64.))
        .h(px(30.))
        .rounded(px(5.))
        .bg(p.card_bg)
        .border_1()
        .border_color(p.border_subtle)
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .inset_0()
                .opacity(0.45)
                .child(mini_sparkline(series, 100.0, color)),
        )
        .child(
            v_flex()
                .relative()
                .size_full()
                .px_1p5()
                .py(px(2.))
                .justify_center()
                .child(
                    div()
                        .text_size(px(9.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color)
                        .whitespace_nowrap()
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_primary)
                        .whitespace_nowrap()
                        .child(val),
                ),
        )
}

fn mini_bar_chip(label: &'static str, pct: f32, color: Hsla, p: UiPalette) -> impl IntoElement {
    let clamped = pct.clamp(0.0, 100.0) / 100.0;
    h_flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(color)
                .child(label),
        )
        .child(
            div()
                .w(px(46.))
                .h(px(6.))
                .rounded_full()
                .bg(p.track_bg)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(clamped))
                        .rounded_full()
                        .bg(color),
                ),
        )
}
