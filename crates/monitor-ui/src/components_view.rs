use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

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
                    .bg(p.shell_bg.alpha(0.45))
                    .border_r_1()
                    .border_color(p.border_subtle)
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
                "Elige si mostrar el icono de RustyTasks o un indicador visual de carga en tiempo real.",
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
                "Mantener en la bandeja al cerrar",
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
                    ],
                    p,
                    cx,
                    |st, val| st.taskbar_monitor_style = val,
                ),
            ))
    }

    fn render_comp_thresholds(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.settings;

        v_flex()
            .gap_2p5()
            .max_w(px(860.))
            .child(comp_section_title("Umbrales de alerta y resaltado térmico", p))
            .child(comp_card(
                IconName::TriangleAlert,
                "Resaltado térmico en tablas",
                "Colorea automáticamente las celdas de Procesos e Historial cuando superan los umbrales configurados.",
                p,
                render_toggle_switch(
                    "cp-thr-heat",
                    s.heat_highlighting_enabled,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.heat_highlighting_enabled = !st.heat_highlighting_enabled
                        });
                    }),
                ),
            ))
            .child(comp_card(
                IconName::Cpu,
                "Umbral de advertencia CPU",
                "Porcentaje de CPU a partir del cual una fila se marca con tono ámbar de advertencia.",
                p,
                self.comp_segmented_u64(
                    "cp-cpu-warn",
                    s.threshold_cpu_warn as u64,
                    &[(50, "50%"), (65, "65%"), (70, "70%"), (80, "80%")],
                    p,
                    cx,
                    |st, val| st.threshold_cpu_warn = val as u32,
                ),
            ))
            .child(comp_card(
                IconName::Zap,
                "Umbral crítico CPU",
                "Porcentaje de CPU a partir del cual la celda pasa a nivel crítico rojo.",
                p,
                self.comp_segmented_u64(
                    "cp-cpu-crit",
                    s.threshold_cpu_crit as u64,
                    &[(80, "80%"), (90, "90%"), (95, "95%")],
                    p,
                    cx,
                    |st, val| st.threshold_cpu_crit = val as u32,
                ),
            ))
            .child(comp_card(
                IconName::MemoryStick,
                "Umbral de advertencia Memoria",
                "Porcentaje de RAM por proceso o sistema para resaltado de advertencia.",
                p,
                self.comp_segmented_u64(
                    "cp-mem-warn",
                    s.threshold_mem_warn as u64,
                    &[(65, "65%"), (75, "75%"), (85, "85%")],
                    p,
                    cx,
                    |st, val| st.threshold_mem_warn = val as u32,
                ),
            ))
            .child(comp_card(
                IconName::Bell,
                "Umbral crítico Memoria",
                "Porcentaje de memoria para resaltar consumo elevado crítico.",
                p,
                self.comp_segmented_u64(
                    "cp-mem-crit",
                    s.threshold_mem_crit as u64,
                    &[(85, "85%"), (90, "90%"), (95, "95%")],
                    p,
                    cx,
                    |st, val| st.threshold_mem_crit = val as u32,
                ),
            ))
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
