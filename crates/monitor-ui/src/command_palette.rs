use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::PowerPlanPreset;
use monitor_core::format::{format_bytes, format_percent};

use crate::palette::{BackdropMode, UiPalette, card_shadow, tabular_nums};
use crate::{MonitorTab, MonitorView};

#[derive(Debug, Clone)]
pub(crate) enum CommandPaletteItem {
    NavigateTab(MonitorTab),
    ToggleTheme,
    SetBackdrop(BackdropMode),
    ToggleDesktopHud,
    ToggleTaskbarBar,
    TogglePause,
    TrimRam,
    SetPowerPlan(PowerPlanPreset),
    ExportReport { csv: bool },
    InspectProcess { pid: u32 },
    KillProcess { pid: u32 },
}

struct PaletteEntry {
    label: String,
    subtitle: String,
    category: &'static str,
    icon: IconName,
    danger: bool,
    action: CommandPaletteItem,
}

impl MonitorView {
    pub(crate) fn open_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cmd_palette_open = true;
        self.cmd_palette_query.clear();
        self.cmd_palette_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_command_palette(&mut self, cx: &mut Context<Self>) {
        self.cmd_palette_open = false;
        self.cmd_palette_query.clear();
        cx.notify();
    }

    pub(crate) fn execute_command_item(
        &mut self,
        item: CommandPaletteItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cmd_palette_open = false;
        self.cmd_palette_query.clear();
        match item {
            CommandPaletteItem::NavigateTab(tab) => self.set_tab(tab, cx),
            CommandPaletteItem::ToggleTheme => self.toggle_theme(window, cx),
            CommandPaletteItem::SetBackdrop(mode) => self.set_backdrop(mode, window, cx),
            CommandPaletteItem::ToggleDesktopHud => self.toggle_desktop_hud(cx),
            CommandPaletteItem::ToggleTaskbarBar => self.toggle_taskbar_bar(cx),
            CommandPaletteItem::TogglePause => self.toggle_pause(cx),
            CommandPaletteItem::TrimRam => self.run_ram_trim(cx),
            CommandPaletteItem::SetPowerPlan(plan) => self.apply_power_plan(plan, cx),
            CommandPaletteItem::ExportReport { csv } => self.export_diagnostics(csv, cx),
            CommandPaletteItem::InspectProcess { pid } => {
                self.active_tab = MonitorTab::Processes;
                self.select_process(pid, cx);
            }
            CommandPaletteItem::KillProcess { pid } => {
                self.request_terminate_pid(pid, false, cx);
            }
        }
    }

    pub(crate) fn render_command_palette(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let needle = self.cmd_palette_query.trim().to_lowercase();
        let mut entries: Vec<PaletteEntry> = Vec::new();

        for tab in MonitorTab::all() {
            entries.push(PaletteEntry {
                label: format!("Ir a {}", tab.label()),
                subtitle: "Navegar a esta sección".to_string(),
                category: "Navegación",
                icon: match tab {
                    MonitorTab::Overview => IconName::LayoutGrid,
                    MonitorTab::Processes => IconName::Activity,
                    MonitorTab::Performance => IconName::Gauge,
                    MonitorTab::History => IconName::Clock,
                    MonitorTab::Services => IconName::Zap,
                    MonitorTab::Startup => IconName::Rocket,
                    MonitorTab::Connections => IconName::Network,
                    MonitorTab::FileLocks => IconName::Lock,
                    MonitorTab::Components => IconName::Layers,
                    MonitorTab::Settings => IconName::Settings,
                    MonitorTab::About => IconName::Info,
                },
                danger: false,
                action: CommandPaletteItem::NavigateTab(tab),
            });
        }

        entries.push(PaletteEntry {
            label: if self.is_dark {
                "Cambiar a tema claro".to_string()
            } else {
                "Cambiar a tema oscuro".to_string()
            },
            subtitle: "Alterna la apariencia general".to_string(),
            category: "Acción",
            icon: if self.is_dark {
                IconName::Sun
            } else {
                IconName::Moon
            },
            danger: false,
            action: CommandPaletteItem::ToggleTheme,
        });

        for mode in BackdropMode::all() {
            entries.push(PaletteEntry {
                label: format!("Material de fondo: {}", mode.label()),
                subtitle: "Cambiar translucidez nativa DWM".to_string(),
                category: "Acción",
                icon: IconName::Layers,
                danger: false,
                action: CommandPaletteItem::SetBackdrop(mode),
            });
        }

        entries.push(PaletteEntry {
            label: if self.settings.desktop_widget_enabled {
                "Ocultar HUD flotante de escritorio".to_string()
            } else {
                "Mostrar HUD flotante de escritorio".to_string()
            },
            subtitle: "Mini monitor translúcido siempre encima".to_string(),
            category: "Acción",
            icon: IconName::Monitor,
            danger: false,
            action: CommandPaletteItem::ToggleDesktopHud,
        });

        entries.push(PaletteEntry {
            label: if self.settings.taskbar_monitor_enabled {
                "Ocultar barra compacta".to_string()
            } else {
                "Mostrar barra compacta".to_string()
            },
            subtitle: "Franja horizontal de telemetría rápida".to_string(),
            category: "Acción",
            icon: IconName::PanelTop,
            danger: false,
            action: CommandPaletteItem::ToggleTaskbarBar,
        });

        entries.push(PaletteEntry {
            label: if self.paused {
                "Reanudar monitoreo en vivo".to_string()
            } else {
                "Pausar monitoreo en vivo".to_string()
            },
            subtitle: "Congelar o reactivar las gráficas".to_string(),
            category: "Acción",
            icon: if self.paused {
                IconName::Play
            } else {
                IconName::Pause
            },
            danger: false,
            action: CommandPaletteItem::TogglePause,
        });

        entries.push(PaletteEntry {
            label: "Optimizar memoria RAM".to_string(),
            subtitle: "Libera working sets de procesos accesibles".to_string(),
            category: "Acción",
            icon: IconName::Zap,
            danger: false,
            action: CommandPaletteItem::TrimRam,
        });

        for plan in [
            PowerPlanPreset::PowerSaver,
            PowerPlanPreset::Balanced,
            PowerPlanPreset::HighPerformance,
        ] {
            entries.push(PaletteEntry {
                label: format!("Plan de energía: {}", plan.label()),
                subtitle: "Cambiar esquema activo de Windows".to_string(),
                category: "Acción",
                icon: IconName::Gauge,
                danger: false,
                action: CommandPaletteItem::SetPowerPlan(plan),
            });
        }

        entries.push(PaletteEntry {
            label: "Exportar diagnóstico (JSON)".to_string(),
            subtitle: "Guardar instantánea completa del sistema".to_string(),
            category: "Acción",
            icon: IconName::Download,
            danger: false,
            action: CommandPaletteItem::ExportReport { csv: false },
        });
        entries.push(PaletteEntry {
            label: "Exportar procesos (CSV)".to_string(),
            subtitle: "Guardar tabla de procesos para Excel".to_string(),
            category: "Acción",
            icon: IconName::FileText,
            danger: false,
            action: CommandPaletteItem::ExportReport { csv: true },
        });

        // Filter commands first
        let mut results: Vec<PaletteEntry> = entries
            .into_iter()
            .filter(|e| {
                needle.is_empty()
                    || e.label.to_lowercase().contains(&needle)
                    || e.subtitle.to_lowercase().contains(&needle)
                    || e.category.to_lowercase().contains(&needle)
            })
            .collect();

        // Add matching live processes when searching (or top 3 when empty)
        let mut procs: Vec<&monitor_core::ProcessEntry> =
            self.snapshot.processes.iter().collect();
        procs.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent));
        for proc_item in procs {
            let display = proc_item.label();
            let matches = if needle.is_empty() {
                false
            } else {
                display.to_lowercase().contains(&needle)
                    || proc_item.name.to_lowercase().contains(&needle)
                    || proc_item.pid.to_string().contains(&needle)
            };
            if matches {
                let stats = format!(
                    "PID {} · {} · CPU {} · RAM {}",
                    proc_item.pid,
                    proc_item.name,
                    format_percent(proc_item.cpu_percent),
                    format_bytes(proc_item.memory_bytes)
                );
                results.push(PaletteEntry {
                    label: format!("Inspeccionar {display}"),
                    subtitle: stats.clone(),
                    category: "Proceso",
                    icon: IconName::Search,
                    danger: false,
                    action: CommandPaletteItem::InspectProcess { pid: proc_item.pid },
                });
                results.push(PaletteEntry {
                    label: format!("Finalizar {display}"),
                    subtitle: stats,
                    category: "Proceso",
                    icon: IconName::OctagonX,
                    danger: true,
                    action: CommandPaletteItem::KillProcess { pid: proc_item.pid },
                });
            }
            if results.len() >= 14 {
                break;
            }
        }
        results.truncate(14);

        div()
            .id("cmd-palette-scrim")
            .absolute()
            .inset_0()
            .bg(hsla(0., 0., 0., 0.42))
            .flex()
            .items_start()
            .justify_center()
            .pt(px(88.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_command_palette(cx);
                }),
            )
            .child(
                v_flex()
                    .id("cmd-palette-card")
                    .w(px(580.))
                    .max_h(px(480.))
                    .rounded(px(14.))
                    .bg(p.popup_bg)
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow(card_shadow(p.is_dark))
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .px_3p5()
                            .py_2p5()
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .items_center()
                            .gap_2p5()
                            .child(
                                Icon::new(IconName::Search)
                                    .size(px(16.))
                                    .text_color(p.accent),
                            )
                            .child(div().flex_1().child(Input::new(&self.cmd_palette_input)))
                            .child(
                                div()
                                    .px_2()
                                    .py(px(2.))
                                    .rounded(px(5.))
                                    .bg(p.card_bg)
                                    .border_1()
                                    .border_color(p.card_border)
                                    .text_size(px(10.5))
                                    .text_color(p.text_muted)
                                    .child("ESC"),
                            ),
                    )
                    .child(
                        v_flex()
                            .id("cmd-palette-list")
                            .w_full()
                            .max_h(px(400.))
                            .overflow_y_scroll()
                            .p_2()
                            .gap(px(2.))
                            .when(results.is_empty(), |el| {
                                el.child(
                                    div()
                                        .w_full()
                                        .py_8()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .text_color(p.text_muted)
                                        .child("No hay comandos ni procesos que coincidan."),
                                )
                            })
                            .children(results.into_iter().enumerate().map(|(ix, entry)| {
                                let action = entry.action;
                                let tone = if entry.danger { p.danger } else { p.accent };
                                h_flex()
                                    .id(("cmd-res", ix))
                                    .w_full()
                                    .px_2p5()
                                    .py_2()
                                    .rounded(px(8.))
                                    .hover(move |s| s.bg(p.surface_hover))
                                    .cursor_pointer()
                                    .items_center()
                                    .gap_2p5()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.execute_command_item(action.clone(), window, cx);
                                    }))
                                    .child(
                                        div()
                                            .size(px(28.))
                                            .flex_shrink_0()
                                            .rounded(px(7.))
                                            .bg(tone.alpha(0.14))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(entry.icon)
                                                    .size(px(14.))
                                                    .text_color(tone),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if entry.danger {
                                                        p.danger
                                                    } else {
                                                        p.text_primary
                                                    })
                                                    .truncate()
                                                    .child(entry.label),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .font_features(tabular_nums())
                                                    .text_color(p.text_muted)
                                                    .truncate()
                                                    .child(entry.subtitle),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py(px(2.))
                                            .rounded_full()
                                            .bg(p.card_bg)
                                            .border_1()
                                            .border_color(p.card_border)
                                            .text_size(px(10.))
                                            .text_color(p.text_secondary)
                                            .child(entry.category),
                                    )
                            })),
                    ),
            )
    }
}
