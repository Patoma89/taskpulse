use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::PawnIoState;
use monitor_core::format::{format_bytes, format_percent, format_rate};

use crate::palette::{UiPalette, card_shadow, render_toggle_switch, tabular_nums};
use crate::{ComponentsSection, MonitorTab, MonitorView};

impl MonitorView {
    pub(crate) fn render_components(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.components_query.trim().to_lowercase();

        let content: AnyElement = if !query.is_empty() {
            self.render_components_search_results(&query, p, cx)
                .into_any_element()
        } else {
            match self.components_section {
                ComponentsSection::SystemTray => self.render_comp_tray(p, cx).into_any_element(),
                ComponentsSection::DesktopMonitor => {
                    self.render_comp_desktop(p, cx).into_any_element()
                }
                ComponentsSection::TaskbarMonitor => {
                    self.render_comp_taskbar(p, cx).into_any_element()
                }
                ComponentsSection::Thresholds => {
                    self.render_comp_thresholds(p, cx).into_any_element()
                }
                ComponentsSection::MoreComponents => self.render_comp_more(p, cx).into_any_element(),
            }
        };

        h_flex()
            .size_full()
            .child(
                v_flex()
                    .w(px(244.))
                    .h_full()
                    .flex_shrink_0()
                    .p_3()
                    .gap_2()
                    .child(Input::new(&self.components_search_input))
                    .child(
                        v_flex()
                            .gap_1()
                            .pt_1()
                            .child(self.comp_nav_item(
                                "comp-tray",
                                ComponentsSection::SystemTray,
                                IconName::Eye,
                                "Bandeja del sistema",
                                p,
                                cx,
                            ))
                            .child(self.comp_nav_item(
                                "comp-desk",
                                ComponentsSection::DesktopMonitor,
                                IconName::Monitor,
                                "Monitor de escritorio",
                                p,
                                cx,
                            ))
                            .child(self.comp_nav_item(
                                "comp-bar",
                                ComponentsSection::TaskbarMonitor,
                                IconName::Gauge,
                                "Monitor en la barra de tareas",
                                p,
                                cx,
                            ))
                            .child(self.comp_nav_item(
                                "comp-thr",
                                ComponentsSection::Thresholds,
                                IconName::TriangleAlert,
                                "Umbrales",
                                p,
                                cx,
                            ))
                            .child(self.comp_nav_item(
                                "comp-more",
                                ComponentsSection::MoreComponents,
                                IconName::LayoutGrid,
                                "Más componentes",
                                p,
                                cx,
                            )),
                    ),
            )
            .child(
                v_flex()
                    .id("components-scroll")
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .mr_2()
                    .mb_1p5()
                    .rounded(px(10.))
                    .bg(p.layer_bg)
                    .border_1()
                    .border_color(p.card_border)
                    .overflow_y_scroll()
                    .p_6()
                    .gap_3()
                    .child(content),
            )
    }

    fn comp_nav_item(
        &self,
        id: &'static str,
        section: ComponentsSection,
        icon: IconName,
        label: &'static str,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.components_section == section && self.components_query.trim().is_empty();

        h_flex()
            .id(id)
            .h(px(36.))
            .px_2p5()
            .rounded(px(8.))
            .bg(if active {
                p.surface
            } else {
                gpui_kit::transparent_black()
            })
            .border_1()
            .border_color(if active {
                p.border_subtle
            } else {
                gpui_kit::transparent_black()
            })
            .hover(move |s| s.bg(p.surface_hover))
            .cursor_pointer()
            .items_center()
            .gap_2p5()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.components_section = section;
                cx.notify();
            }))
            .child(
                div()
                    .w(px(3.))
                    .h(px(16.))
                    .rounded_full()
                    .bg(if active {
                        p.accent
                    } else {
                        gpui_kit::transparent_black()
                    }),
            )
            .child(
                Icon::new(icon)
                    .size(px(15.))
                    .text_color(if active { p.accent } else { p.text_muted }),
            )
            .child(
                div()
                    .text_sm()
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
                    .truncate()
                    .child(label),
            )
    }

    fn render_comp_tray(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.settings;

        v_flex()
            .gap_2p5()
            .max_w(px(860.))
            .child(comp_section_title("Bandeja del sistema", p))
            .child(comp_card(
                IconName::Eye,
                "Mostrar el icono de la bandeja",
                "Muestra un acceso directo en el área de notificación con lecturas rápidas del equipo.",
                p,
                render_toggle_switch(
                    "cp-tray-show",
                    s.tray_show_icon,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| st.tray_show_icon = !st.tray_show_icon);
                    }),
                ),
            ))
            .child(comp_card(
                IconName::Activity,
                "Icono de la bandeja",
                "Elige si mostrar el icono de TaskPulse o un indicador visual de carga en tiempo real.",
                p,
                self.comp_segmented_string(
                    "cp-tray-style",
                    &s.tray_icon_style,
                    &[
                        ("app", "Icono de la aplicación"),
                        ("trend", "Tendencia"),
                        ("ratio", "Proporción"),
                        ("digit", "Cifra"),
                    ],
                    p,
                    cx,
                    |st, val| st.tray_icon_style = val,
                ),
            ))
            .child(comp_card(
                IconName::Info,
                "Tarjeta al pasar el puntero",
                "Muestra las lecturas en tiempo real de CPU, memoria, GPU y red al posar el puntero sobre el icono.",
                p,
                render_toggle_switch(
                    "cp-tray-hover",
                    s.tray_hover_card,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| st.tray_hover_card = !st.tray_hover_card);
                    }),
                ),
            ))
            .child(comp_card(
                IconName::LayoutGrid,
                "Clic derecho en el icono",
                "El panel rápido muestra lecturas y procesos más activos; el menú solo acciones habituales.",
                p,
                self.comp_segmented_string(
                    "cp-tray-rclick",
                    &s.tray_right_click_mode,
                    &[("quick_panel", "Panel rápido"), ("menu", "Menú")],
                    p,
                    cx,
                    |st, val| st.tray_right_click_mode = val,
                ),
            ))
            .child(comp_card(
                IconName::X,
                "Seguir en segundo plano al cerrar la ventana",
                "Al cerrar la ventana principal conserva la sesión de monitoreo e historial en segundo plano.",
                p,
                render_toggle_switch(
                    "cp-tray-keep",
                    s.tray_keep_on_close,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| st.tray_keep_on_close = !st.tray_keep_on_close);
                    }),
                ),
            ))
            .child(comp_card(
                IconName::ExternalLink,
                "Reabrir desde la bandeja",
                "Página que se abre automáticamente al restaurar la ventana desde el área de notificación.",
                p,
                self.comp_segmented_string(
                    "cp-tray-reopen",
                    &s.tray_reopen_mode,
                    &[
                        ("current", "Página actual"),
                        ("processes", "Procesos"),
                        ("performance", "Rendimiento"),
                    ],
                    p,
                    cx,
                    |st, val| st.tray_reopen_mode = val,
                ),
            ))
            .child(comp_card(
                IconName::Clock,
                "Actualización en la bandeja",
                "Define el intervalo de refresco cuando la aplicación permanece minimizada en segundo plano.",
                p,
                self.comp_segmented_u64(
                    "cp-tray-int",
                    s.tray_bg_interval_secs,
                    &[(1, "Cada 1 s"), (2, "Cada 2 s"), (5, "Cada 5 s")],
                    p,
                    cx,
                    |st, val| st.tray_bg_interval_secs = val,
                ),
            ))
    }

    fn render_comp_desktop(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.settings;
        let snap = &self.snapshot;

        v_flex()
            .gap_2p5()
            .max_w(px(860.))
            .child(comp_section_title("Monitor de escritorio", p))
            .child(comp_card(
                IconName::Monitor,
                "Monitor de escritorio",
                "Muestra las lecturas elegidas en una mini ventana flotante sobre el escritorio.",
                p,
                render_toggle_switch(
                    "cp-desk-en",
                    s.desktop_widget_enabled,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.desktop_widget_enabled = !st.desktop_widget_enabled
                        });
                        this.sync_tray_metrics(cx);
                        this.sync_desktop_hud_window(cx);
                    }),
                ),
            ))
            .child(comp_card(
                IconName::Pin,
                "Siempre visible encima",
                "Mantiene la tarjeta del monitor de escritorio por delante de otras ventanas abiertas.",
                p,
                render_toggle_switch(
                    "cp-desk-top",
                    s.desktop_widget_always_on_top,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.desktop_widget_always_on_top = !st.desktop_widget_always_on_top
                        });
                        this.sync_desktop_hud_window(cx);
                    }),
                ),
            ))
            .child(comp_card(
                IconName::Layers,
                "Opacidad de la tarjeta",
                "Ajusta la transparencia del fondo del monitor flotante sobre el escritorio.",
                p,
                self.comp_segmented_u64(
                    "cp-desk-op",
                    s.desktop_widget_opacity as u64,
                    &[(80, "80%"), (90, "90%"), (100, "100%")],
                    p,
                    cx,
                    |st, val| st.desktop_widget_opacity = val as u8,
                ),
            ))
            .child(
                v_flex()
                    .w_full()
                    .p_4()
                    .rounded(px(10.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_muted)
                            .child("VISTA PREVIA EN VIVO DEL EQUIPO"),
                    )
                    .child(
                        h_flex()
                            .gap_4()
                            .font_features(tabular_nums())
                            .child(preview_stat(
                                "CPU",
                                format_percent(snap.cpu_total_percent),
                                p.cpu,
                                p,
                            ))
                            .child(preview_stat(
                                "Memoria",
                                format_bytes(snap.memory.used_bytes),
                                p.memory,
                                p,
                            ))
                            .child(preview_stat(
                                "Disco",
                                format_rate(snap.total_disk_io_bytes_per_sec),
                                p.disk,
                                p,
                            ))
                            .child(preview_stat(
                                "Red",
                                format_rate(
                                    snap.total_rx_bytes_per_sec + snap.total_tx_bytes_per_sec,
                                ),
                                p.network,
                                p,
                            )),
                    ),
            )
    }

    fn render_comp_taskbar(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.settings;

        v_flex()
            .gap_2p5()
            .max_w(px(860.))
            .child(comp_section_title("Monitor en la barra de tareas", p))
            .child(comp_card(
                IconName::Gauge,
                "Monitor en la barra de tareas",
                "Muestra métricas compactas junto al área de notificación para supervisar CPU y RAM al instante.",
                p,
                render_toggle_switch(
                    "cp-tb-en",
                    s.taskbar_monitor_enabled,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.taskbar_monitor_enabled = !st.taskbar_monitor_enabled
                        });
                        this.sync_tray_metrics(cx);
                        this.sync_taskbar_bar_window(cx);
                    }),
                ),
            ))
            .child(comp_card(
                IconName::SlidersHorizontal,
                "Estilo de lectura",
                "Define el formato visual de las métricas mostradas en la barra de tareas.",
                p,
                self.comp_segmented_string(
                    "cp-tb-style",
                    &s.taskbar_monitor_style,
                    &[
                        ("compact", "Compacto"),
                        ("detailed", "Detallado"),
                        ("bars", "Solo barras"),
                        ("curves_2row", "Curvas en dos filas"),
                    ],
                    p,
                    cx,
                    |st, val| st.taskbar_monitor_style = val,
                ),
            ))
    }

    fn render_comp_thresholds(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.settings;
        let snap = &self.snapshot;
        let sens = &snap.sensors;

        let cpu_pct = snap.cpu_total_percent;
        let mem_pct = snap.memory.usage_percent();
        let gpu_pct = sens.gpu_util_percent.map(|v| v as f32);
        let gpu_vram_pct = snap.gpus.first().and_then(|g| {
            if g.dedicated_vram_bytes > 0 {
                Some((g.vram_used_bytes as f32 / g.dedicated_vram_bytes as f32) * 100.0)
            } else {
                None
            }
        });
        let gpu_mem_display_pct = sens.gpu_mem_util_percent.map(|v| v as f32).or(gpu_vram_pct);

        let duration_label = match s.threshold_duration_secs {
            0 => "Al instante".to_string(),
            sec => format!("{sec} s"),
        };

        let mut rows: Vec<AnyElement> = Vec::with_capacity(14);

        // 1. CPU Uso (editable)
        rows.push(self.render_threshold_editable_row(
            0,
            p.cpu,
            "CPU",
            "Uso",
            format_percent(cpu_pct),
            Some(cpu_pct),
            false,
            s.threshold_cpu_warn,
            s.threshold_cpu_crit,
            "%",
            5,
            10,
            99,
            &duration_label,
            p,
            cx,
            |st| &mut st.threshold_cpu_warn,
            |st| &mut st.threshold_cpu_crit,
        ));

        // 2. CPU Temperatura (editable)
        rows.push(self.render_threshold_editable_row(
            1,
            p.cpu,
            "CPU",
            "Temperatura",
            sens.cpu_temp_c
                .map(|c| format!("{c:.0} °C"))
                .unwrap_or_else(|| "—".to_string()),
            sens.cpu_temp_c,
            false,
            s.threshold_cpu_temp_warn,
            s.threshold_cpu_temp_crit,
            "°C",
            5,
            40,
            115,
            &duration_label,
            p,
            cx,
            |st| &mut st.threshold_cpu_temp_warn,
            |st| &mut st.threshold_cpu_temp_crit,
        ));

        // 3. CPU Frecuencia (telemetría)
        rows.push(self.render_threshold_readonly_row(
            2,
            p.cpu,
            "CPU",
            "Frecuencia",
            if snap.cpu_frequency_mhz > 0 {
                format!("{:.2} GHz", snap.cpu_frequency_mhz as f32 / 1000.0)
            } else {
                "—".to_string()
            },
            p.text_primary,
            "4,5",
            "5,2",
            "GHz",
            &duration_label,
            p,
            cx,
        ));

        // 4. Memoria Porcentaje (editable)
        rows.push(self.render_threshold_editable_row(
            3,
            p.memory,
            "Memoria",
            "Porcentaje",
            format_percent(mem_pct),
            Some(mem_pct),
            false,
            s.threshold_mem_warn,
            s.threshold_mem_crit,
            "%",
            5,
            20,
            99,
            &duration_label,
            p,
            cx,
            |st| &mut st.threshold_mem_warn,
            |st| &mut st.threshold_mem_crit,
        ));

        // 5. GPU Uso (editable)
        rows.push(self.render_threshold_editable_row(
            4,
            p.gpu,
            "GPU",
            "Uso",
            gpu_pct
                .map(format_percent)
                .unwrap_or_else(|| "—".to_string()),
            gpu_pct,
            false,
            s.threshold_gpu_warn,
            s.threshold_gpu_crit,
            "%",
            5,
            10,
            99,
            &duration_label,
            p,
            cx,
            |st| &mut st.threshold_gpu_warn,
            |st| &mut st.threshold_gpu_crit,
        ));

        // 6. GPU Temperatura (editable)
        rows.push(self.render_threshold_editable_row(
            5,
            p.gpu,
            "GPU",
            "Temperatura",
            sens.gpu_temp_c
                .map(|c| format!("{c:.0} °C"))
                .unwrap_or_else(|| "—".to_string()),
            sens.gpu_temp_c,
            false,
            s.threshold_gpu_temp_warn,
            s.threshold_gpu_temp_crit,
            "°C",
            5,
            40,
            110,
            &duration_label,
            p,
            cx,
            |st| &mut st.threshold_gpu_temp_warn,
            |st| &mut st.threshold_gpu_temp_crit,
        ));

        // 7. GPU Memoria (referencia)
        let gpu_mem_color = match gpu_mem_display_pct {
            Some(v) if v >= 95.0 => p.danger,
            Some(v) if v >= 80.0 => p.warning,
            Some(_) => p.text_primary,
            None => p.text_muted,
        };
        rows.push(self.render_threshold_readonly_row(
            6,
            p.gpu,
            "GPU",
            "Memoria",
            gpu_mem_display_pct
                .map(format_percent)
                .unwrap_or_else(|| "—".to_string()),
            gpu_mem_color,
            "80",
            "95",
            "%",
            &duration_label,
            p,
            cx,
        ));

        // 8. GPU Frecuencia (telemetría)
        rows.push(self.render_threshold_readonly_row(
            7,
            p.gpu,
            "GPU",
            "Frecuencia",
            sens.gpu_clock_mhz
                .map(|mhz| format!("{:.2} GHz", mhz as f32 / 1000.0))
                .unwrap_or_else(|| "—".to_string()),
            if sens.gpu_clock_mhz.is_some() {
                p.text_primary
            } else {
                p.text_muted
            },
            "2,2",
            "2,6",
            "GHz",
            &duration_label,
            p,
            cx,
        ));

        // 9. GPU Potencia (telemetría)
        rows.push(self.render_threshold_readonly_row(
            8,
            p.gpu,
            "GPU",
            "Potencia",
            sens.gpu_power_watts
                .map(|w| format!("{w:.1} W"))
                .unwrap_or_else(|| "—".to_string()),
            if sens.gpu_power_watts.is_some() {
                p.text_primary
            } else {
                p.text_muted
            },
            "Auto",
            "—",
            "W",
            &duration_label,
            p,
            cx,
        ));

        // 10. GPU Ventilador (telemetría)
        rows.push(self.render_threshold_readonly_row(
            9,
            p.gpu,
            "GPU",
            "Ventilador",
            sens.gpu_fan_percent
                .map(|f| format!("{f}%"))
                .unwrap_or_else(|| "—".to_string()),
            if sens.gpu_fan_percent.is_some() {
                p.text_primary
            } else {
                p.text_muted
            },
            "80",
            "95",
            "%",
            &duration_label,
            p,
            cx,
        ));

        // 11. Disco Lectura/escritura (telemetría)
        rows.push(self.render_threshold_readonly_row(
            10,
            p.disk,
            "Disco",
            "Lectura/escritura",
            format_rate(snap.total_disk_io_bytes_per_sec),
            p.text_primary,
            "50",
            "200",
            "MB/s",
            &duration_label,
            p,
            cx,
        ));

        // 12. Disco Temperatura (editable)
        rows.push(self.render_threshold_editable_row(
            11,
            p.disk,
            "Disco",
            "Temperatura",
            sens.disk_temp_c
                .map(|c| format!("{c:.0} °C"))
                .unwrap_or_else(|| "—".to_string()),
            sens.disk_temp_c,
            false,
            s.threshold_disk_temp_warn,
            s.threshold_disk_temp_crit,
            "°C",
            5,
            35,
            100,
            &duration_label,
            p,
            cx,
            |st| &mut st.threshold_disk_temp_warn,
            |st| &mut st.threshold_disk_temp_crit,
        ));

        // 13. Red Recepción/envío (telemetría)
        let net_total = snap.total_rx_bytes_per_sec + snap.total_tx_bytes_per_sec;
        rows.push(self.render_threshold_readonly_row(
            12,
            p.network,
            "Red",
            "Recepción/envío",
            format!("↕ {}", format_rate(net_total)),
            p.text_primary,
            "5",
            "20",
            "MB/s",
            &duration_label,
            p,
            cx,
        ));

        // 14. Batería Nivel de carga (telemetría baja carga)
        let bat_color = match sens.battery_percent {
            Some(b) if !sens.on_ac_power && b <= 10 => p.danger,
            Some(b) if !sens.on_ac_power && b <= 20 => p.warning,
            Some(_) => p.text_primary,
            None => p.text_muted,
        };
        rows.push(self.render_threshold_readonly_row(
            13,
            p.success,
            "Batería",
            "Nivel de carga",
            sens.battery_percent
                .map(|b| {
                    if sens.on_ac_power {
                        format!("{b}% (CA)")
                    } else {
                        format!("{b}%")
                    }
                })
                .unwrap_or_else(|| "—".to_string()),
            bat_color,
            "≤ 20",
            "≤ 10",
            "%",
            &duration_label,
            p,
            cx,
        ));

        v_flex()
            .gap_3()
            .max_w(px(920.))
            .child(
                v_flex()
                    .w_full()
                    .p_4()
                    .rounded(px(12.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .shadow(card_shadow(p.is_dark))
                    .gap_3()
                    .child(
                        h_flex()
                            .items_start()
                            .justify_between()
                            .gap_4()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_start()
                                    .gap_3()
                                    .child(
                                        div()
                                            .size(px(30.))
                                            .flex_shrink_0()
                                            .rounded(px(8.))
                                            .bg(p.surface_elevated)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(IconName::TriangleAlert)
                                                    .size(px(15.))
                                                    .text_color(p.warning),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(p.text_primary)
                                                    .child("Alto y crítico"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(p.text_muted)
                                                    .child("Los valores se vuelven ámbar en «Alto» y rojos en «Crítico»; «Duración» indica cuánto tiempo deben superar el umbral antes del cambio."),
                                            ),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_secondary)
                                            .child("Resaltado en tablas"),
                                    )
                                    .child(render_toggle_switch(
                                        "cp-thr-heat",
                                        s.heat_highlighting_enabled,
                                        true,
                                        p,
                                        cx.listener(|this, _, _, cx| {
                                            this.update_setting(cx, |st| {
                                                st.heat_highlighting_enabled =
                                                    !st.heat_highlighting_enabled
                                            });
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .px_2()
                            .py_1p5()
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_muted)
                            .child(div().flex_1().min_w(px(180.)).child("Lectura"))
                            .child(div().w(px(96.)).flex_shrink_0().child("Actual"))
                            .child(
                                h_flex()
                                    .w(px(124.))
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(div().size(px(6.)).rounded_full().bg(p.warning))
                                    .child("Alto"),
                            )
                            .child(
                                h_flex()
                                    .w(px(124.))
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(div().size(px(6.)).rounded_full().bg(p.danger))
                                    .child("Crítico"),
                            )
                            .child(div().w(px(110.)).flex_shrink_0().child("Duración")),
                    )
                    .child(v_flex().w_full().children(rows))
                    .child(
                        h_flex()
                            .pt_2()
                            .border_t_1()
                            .border_color(p.border_subtle)
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child(
                                        if self.snapshot.sensors.pawnio_status.state
                                            == PawnIoState::Connected
                                        {
                                            "Lectura en tiempo real vía PawnIO (MSR/DTS), Windows PDH, NVIDIA NVML e IOCTL NVMe/SATA; la batería solo aplica sin alimentación externa."
                                        } else {
                                            "Lectura en tiempo real vía Windows PDH, NVIDIA NVML e IOCTL NVMe/SATA; la batería solo aplica sin alimentación externa."
                                        },
                                    ),
                            )
                            .child(
                                Button::new("cp-thr-reset")
                                    .small()
                                    .secondary()
                                    .label("Restablecer todo")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let def = monitor_core::AppSettings::default();
                                        this.update_setting(cx, |st| {
                                            st.heat_highlighting_enabled = def.heat_highlighting_enabled;
                                            st.threshold_cpu_warn = def.threshold_cpu_warn;
                                            st.threshold_cpu_crit = def.threshold_cpu_crit;
                                            st.threshold_cpu_temp_warn = def.threshold_cpu_temp_warn;
                                            st.threshold_cpu_temp_crit = def.threshold_cpu_temp_crit;
                                            st.threshold_mem_warn = def.threshold_mem_warn;
                                            st.threshold_mem_crit = def.threshold_mem_crit;
                                            st.threshold_gpu_warn = def.threshold_gpu_warn;
                                            st.threshold_gpu_crit = def.threshold_gpu_crit;
                                            st.threshold_gpu_temp_warn = def.threshold_gpu_temp_warn;
                                            st.threshold_gpu_temp_crit = def.threshold_gpu_temp_crit;
                                            st.threshold_disk_temp_warn = def.threshold_disk_temp_warn;
                                            st.threshold_disk_temp_crit = def.threshold_disk_temp_crit;
                                            st.threshold_duration_secs = def.threshold_duration_secs;
                                        });
                                    })),
                            ),
                    ),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_threshold_editable_row(
        &self,
        row_idx: usize,
        dot_color: Hsla,
        category: &'static str,
        metric: &'static str,
        actual_text: String,
        actual_val: Option<f32>,
        lower_is_worse: bool,
        warn_val: u32,
        crit_val: u32,
        unit: &'static str,
        step: u32,
        min_bound: u32,
        max_bound: u32,
        duration_label: &str,
        p: UiPalette,
        cx: &mut Context<Self>,
        warn_field: fn(&mut monitor_core::AppSettings) -> &mut u32,
        crit_field: fn(&mut monitor_core::AppSettings) -> &mut u32,
    ) -> AnyElement {
        let actual_color = match actual_val {
            Some(v) => {
                let is_crit = if lower_is_worse {
                    v <= crit_val as f32
                } else {
                    v >= crit_val as f32
                };
                let is_warn = if lower_is_worse {
                    v <= warn_val as f32
                } else {
                    v >= warn_val as f32
                };
                if is_crit {
                    p.danger
                } else if is_warn {
                    p.warning
                } else {
                    p.text_primary
                }
            }
            None => p.text_muted,
        };

        h_flex()
            .w_full()
            .px_2()
            .py_1p5()
            .rounded(px(6.))
            .hover(move |s| s.bg(p.surface_hover.alpha(0.55)))
            .items_center()
            .child(threshold_label_cell(dot_color, category, metric, p))
            .child(
                div()
                    .w(px(96.))
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(tabular_nums())
                    .text_color(actual_color)
                    .child(actual_text),
            )
            .child(self.threshold_stepper_cell(
                row_idx * 2,
                warn_val,
                unit,
                step,
                min_bound,
                crit_val.saturating_sub(step).max(min_bound),
                p,
                cx,
                warn_field,
            ))
            .child(self.threshold_stepper_cell(
                row_idx * 2 + 1,
                crit_val,
                unit,
                step,
                warn_val.saturating_add(step).min(max_bound),
                max_bound,
                p,
                cx,
                crit_field,
            ))
            .child(self.threshold_duration_cell(row_idx, duration_label, p, cx))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_threshold_readonly_row(
        &self,
        row_idx: usize,
        dot_color: Hsla,
        category: &'static str,
        metric: &'static str,
        actual_text: String,
        actual_color: Hsla,
        warn_text: &'static str,
        crit_text: &'static str,
        unit: &'static str,
        duration_label: &str,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        h_flex()
            .w_full()
            .px_2()
            .py_1p5()
            .rounded(px(6.))
            .hover(move |s| s.bg(p.surface_hover.alpha(0.55)))
            .items_center()
            .child(threshold_label_cell(dot_color, category, metric, p))
            .child(
                div()
                    .w(px(96.))
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(tabular_nums())
                    .text_color(actual_color)
                    .child(actual_text),
            )
            .child(threshold_static_pill_cell(warn_text, unit, p))
            .child(threshold_static_pill_cell(crit_text, unit, p))
            .child(self.threshold_duration_cell(row_idx, duration_label, p, cx))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn threshold_stepper_cell(
        &self,
        cell_id: usize,
        value: u32,
        unit: &'static str,
        step: u32,
        min_val: u32,
        max_val: u32,
        p: UiPalette,
        cx: &mut Context<Self>,
        field: fn(&mut monitor_core::AppSettings) -> &mut u32,
    ) -> impl IntoElement {
        h_flex()
            .w(px(124.))
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .child(
                h_flex()
                    .h(px(26.))
                    .rounded(px(5.))
                    .bg(p.canvas_bg.alpha(0.75))
                    .border_1()
                    .border_color(p.border_subtle)
                    .items_center()
                    .child(
                        div()
                            .id(("cp-thr-dec", cell_id))
                            .w(px(20.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.surface_hover))
                            .text_xs()
                            .text_color(p.text_secondary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.update_setting(cx, |st| {
                                    let target = field(st);
                                    *target = target.saturating_sub(step).max(min_val);
                                });
                            }))
                            .child("−"),
                    )
                    .child(
                        div()
                            .w(px(34.))
                            .text_center()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(p.text_primary)
                            .child(value.to_string()),
                    )
                    .child(
                        div()
                            .id(("cp-thr-inc", cell_id))
                            .w(px(20.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.surface_hover))
                            .text_xs()
                            .text_color(p.text_secondary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.update_setting(cx, |st| {
                                    let target = field(st);
                                    *target = target.saturating_add(step).min(max_bound_clamp(max_val));
                                });
                            }))
                            .child("+"),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child(unit),
            )
    }

    fn threshold_duration_cell(
        &self,
        row_idx: usize,
        label: &str,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let text = label.to_string();
        h_flex()
            .w(px(110.))
            .flex_shrink_0()
            .child(
                h_flex()
                    .id(("cp-thr-dur", row_idx))
                    .h(px(26.))
                    .px_2p5()
                    .rounded(px(5.))
                    .bg(p.canvas_bg.alpha(0.75))
                    .border_1()
                    .border_color(p.border_subtle)
                    .hover(move |s| s.bg(p.surface_hover))
                    .cursor_pointer()
                    .items_center()
                    .gap_1p5()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.threshold_duration_secs = match st.threshold_duration_secs {
                                0 => 5,
                                5 => 15,
                                15 => 30,
                                _ => 0,
                            };
                        });
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(text),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(px(11.))
                            .text_color(p.text_muted),
                    ),
            )
    }

    fn render_comp_more(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.settings;

        v_flex()
            .gap_2p5()
            .max_w(px(860.))
            .child(comp_section_title("Más componentes", p))
            .child(comp_card(
                IconName::Activity,
                "Tira superior de gráficos en Procesos",
                "Muestra los 5 mini gráficos en vivo de CPU, Memoria, Disco, Red y GPU arriba de la tabla.",
                p,
                render_toggle_switch(
                    "cp-more-strip",
                    s.show_process_strip,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.show_process_strip = !st.show_process_strip
                        });
                    }),
                ),
            ))
            .child(comp_card(
                IconName::PanelRight,
                "Panel lateral \"Este PC\" e Inspector",
                "Muestra el resumen de hardware e inspector detallado de procesos en el lateral derecho.",
                p,
                render_toggle_switch(
                    "cp-more-panel",
                    self.show_pc_panel,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_pc_panel(cx);
                    }),
                ),
            ))
            .child(comp_card(
                IconName::Layers,
                "Barra de estado inferior",
                "Muestra subprocesos, identificadores, caché del sistema, bloque paginado y estado de muestreo.",
                p,
                render_toggle_switch(
                    "cp-more-sb",
                    s.show_status_bar,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| st.show_status_bar = !st.show_status_bar);
                    }),
                ),
            ))
            .child(comp_card(
                IconName::Lock,
                "Analizador de archivos bloqueados",
                "Detecta procesos que bloquean un archivo mediante Windows Restart Manager API.",
                p,
                Button::new("cp-open-filelocks")
                    .small()
                    .secondary()
                    .label("Abrir Archivos en uso")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_tab(MonitorTab::FileLocks, cx);
                    })),
            ))
    }

    fn render_components_search_results(
        &self,
        needle: &str,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut matches: Vec<AnyElement> = Vec::new();
        let sections: &[(&str, &str, ComponentsSection)] = &[
            (
                "bandeja icono puntero cerrar reabrir panel rápido",
                "Bandeja del sistema",
                ComponentsSection::SystemTray,
            ),
            (
                "escritorio flotante opacidad siempre visible",
                "Monitor de escritorio",
                ComponentsSection::DesktopMonitor,
            ),
            (
                "barra de tareas compacto detallado barras",
                "Monitor en la barra de tareas",
                ComponentsSection::TaskbarMonitor,
            ),
            (
                "umbral umbrales cpu memoria advertencia crítico térmico resaltado",
                "Umbrales",
                ComponentsSection::Thresholds,
            ),
            (
                "tira panel lateral este pc barra estado archivos bloqueados componentes",
                "Más componentes",
                ComponentsSection::MoreComponents,
            ),
        ];

        for &(keywords, label, sec) in sections {
            if keywords.contains(needle) || label.to_lowercase().contains(needle) {
                matches.push(match sec {
                    ComponentsSection::SystemTray => self.render_comp_tray(p, cx).into_any_element(),
                    ComponentsSection::DesktopMonitor => {
                        self.render_comp_desktop(p, cx).into_any_element()
                    }
                    ComponentsSection::TaskbarMonitor => {
                        self.render_comp_taskbar(p, cx).into_any_element()
                    }
                    ComponentsSection::Thresholds => {
                        self.render_comp_thresholds(p, cx).into_any_element()
                    }
                    ComponentsSection::MoreComponents => {
                        self.render_comp_more(p, cx).into_any_element()
                    }
                });
            }
        }

        v_flex()
            .gap_5()
            .max_w(px(860.))
            .when(matches.is_empty(), |col| {
                col.child(
                    div()
                        .p_4()
                        .rounded(px(10.))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border_subtle)
                        .text_sm()
                        .text_color(p.text_muted)
                        .child("No hay componentes que coincidan con la búsqueda."),
                )
            })
            .children(matches)
    }

    #[allow(clippy::too_many_arguments)]
    fn comp_segmented_string(
        &self,
        id: &'static str,
        current: &str,
        options: &[(&'static str, &'static str)],
        p: UiPalette,
        cx: &mut Context<Self>,
        apply: fn(&mut monitor_core::AppSettings, String),
    ) -> impl IntoElement {
        let mut pills: Vec<AnyElement> = Vec::with_capacity(options.len());
        for (idx, &(key, label)) in options.iter().enumerate() {
            let active = current == key;
            pills.push(
                div()
                    .id((id, idx))
                    .px_2p5()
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
                        p.text_secondary
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.update_setting(cx, |st| apply(st, key.to_string()));
                    }))
                    .child(label)
                    .into_any_element(),
            );
        }

        h_flex()
            .p(px(2.))
            .rounded(px(7.))
            .bg(p.canvas_bg)
            .border_1()
            .border_color(p.border_subtle)
            .gap(px(2.))
            .children(pills)
    }

    #[allow(clippy::too_many_arguments)]
    fn comp_segmented_u64(
        &self,
        id: &'static str,
        current: u64,
        options: &[(u64, &'static str)],
        p: UiPalette,
        cx: &mut Context<Self>,
        apply: fn(&mut monitor_core::AppSettings, u64),
    ) -> impl IntoElement {
        let mut pills: Vec<AnyElement> = Vec::with_capacity(options.len());
        for &(val, label) in options {
            let active = current == val;
            pills.push(
                div()
                    .id((id, val as usize))
                    .px_2p5()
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
                        p.text_secondary
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.update_setting(cx, |st| apply(st, val));
                    }))
                    .child(label)
                    .into_any_element(),
            );
        }

        h_flex()
            .p(px(2.))
            .rounded(px(7.))
            .bg(p.canvas_bg)
            .border_1()
            .border_color(p.border_subtle)
            .gap(px(2.))
            .children(pills)
    }
}

fn comp_section_title(title: &'static str, p: UiPalette) -> impl IntoElement {
    div()
        .text_base()
        .font_weight(FontWeight::BOLD)
        .text_color(p.text_primary)
        .pb_1()
        .child(title)
}

fn comp_card(
    icon: IconName,
    title: &'static str,
    description: &'static str,
    p: UiPalette,
    control: impl IntoElement,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .p_3p5()
        .rounded(px(10.))
        .bg(p.surface)
        .border_1()
        .border_color(p.border_subtle)
        .shadow(card_shadow(p.is_dark))
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .size(px(30.))
                        .flex_shrink_0()
                        .rounded(px(8.))
                        .bg(p.surface_elevated)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(icon).size(px(15.)).text_color(p.text_secondary)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.text_muted)
                                .child(description),
                        ),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}

fn preview_stat(
    label: &'static str,
    val: String,
    accent: Hsla,
    p: UiPalette,
) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w_0()
        .p_2()
        .rounded(px(8.))
        .bg(p.canvas_bg.alpha(0.55))
        .border_1()
        .border_color(p.border_subtle)
        .gap_0p5()
        .child(div().text_xs().text_color(accent).child(label))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(p.text_primary)
                .truncate()
                .child(val),
        )
}

fn max_bound_clamp(v: u32) -> u32 {
    v
}

fn threshold_label_cell(
    dot_color: Hsla,
    category: &'static str,
    metric: &'static str,
    p: UiPalette,
) -> impl IntoElement {
    h_flex()
        .flex_1()
        .min_w(px(180.))
        .items_center()
        .gap_2()
        .child(div().size(px(6.)).rounded_full().bg(dot_color).flex_shrink_0())
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .child(category),
        )
        .child(
            div()
                .text_xs()
                .text_color(p.text_muted)
                .child(metric),
        )
}

fn threshold_static_pill_cell(
    value_text: &'static str,
    unit: &'static str,
    p: UiPalette,
) -> impl IntoElement {
    h_flex()
        .w(px(124.))
        .flex_shrink_0()
        .items_center()
        .gap_1()
        .child(
            div()
                .w(px(74.))
                .h(px(26.))
                .rounded(px(5.))
                .bg(p.canvas_bg.alpha(0.45))
                .border_1()
                .border_color(p.border_subtle.alpha(0.65))
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_features(tabular_nums())
                .text_color(p.text_muted)
                .child(value_text),
        )
        .child(
            div()
                .text_xs()
                .text_color(p.text_muted)
                .child(unit),
        )
}
