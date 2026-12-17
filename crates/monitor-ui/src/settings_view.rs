use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::{reveal_in_explorer, settings_path};

use crate::palette::{
    AccentPreset, BackdropMode, UiPalette, card_shadow, render_toggle_switch, tabular_nums,
};
use crate::{MonitorView, SettingsSection};

impl MonitorView {
    pub(crate) fn render_settings(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.settings_query.trim().to_lowercase();

        let body: AnyElement = if !query.is_empty() {
            self.render_settings_search_results(&query, p, cx)
                .into_any_element()
        } else {
            match self.settings_section {
                SettingsSection::Appearance => {
                    self.render_settings_appearance(p, cx).into_any_element()
                }
                SettingsSection::StartupTray => {
                    self.render_settings_startup_tray(p, cx).into_any_element()
                }
                SettingsSection::Shortcuts => self.render_settings_shortcuts(p).into_any_element(),
                SettingsSection::Permissions => {
                    self.render_settings_permissions(p, cx).into_any_element()
                }
                SettingsSection::Animations => {
                    self.render_settings_animations(p, cx).into_any_element()
                }
                SettingsSection::DataHistory => {
                    self.render_settings_data_history(p, cx).into_any_element()
                }
                SettingsSection::AiAccess => self.render_settings_ai(p, cx).into_any_element(),
                SettingsSection::Rules => self.render_settings_rules(p, cx).into_any_element(),
                SettingsSection::Updates => self.render_settings_updates(p, cx).into_any_element(),
                SettingsSection::ImportExport => {
                    self.render_settings_import_export(p, cx).into_any_element()
                }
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
                    .child(Input::new(&self.settings_search_input))
                    .child(
                        v_flex()
                            .gap_0p5()
                            .pt_1()
                            .child(self.settings_nav_item(
                                "set-app",
                                SettingsSection::Appearance,
                                IconName::Globe,
                                "Idioma y apariencia",
                                p,
                                cx,
                            ))
                            .child(self.settings_nav_item(
                                "set-tray",
                                SettingsSection::StartupTray,
                                IconName::Power,
                                "Inicio y bandeja",
                                p,
                                cx,
                            ))
                            .child(self.settings_nav_item(
                                "set-keys",
                                SettingsSection::Shortcuts,
                                IconName::Keyboard,
                                "Atajos de teclado",
                                p,
                                cx,
                            ))
                            .child(self.settings_nav_item(
                                "set-perm",
                                SettingsSection::Permissions,
                                IconName::Shield,
                                "Permisos",
                                p,
                                cx,
                            ))
                            .child(self.settings_nav_item(
                                "set-anim",
                                SettingsSection::Animations,
                                IconName::Sparkles,
                                "Animaciones",
                                p,
                                cx,
                            ))
                            .child(self.settings_nav_item(
                                "set-data",
                                SettingsSection::DataHistory,
                                IconName::Database,
                                "Datos e historial",
                                p,
                                cx,
                            ))
                            .child(self.settings_nav_item(
                                "set-ai",
                                SettingsSection::AiAccess,
                                IconName::Bot,
                                "Acceso de IA",
                                p,
                                cx,
                            ))
                            .child(self.settings_nav_item(
                                "set-rules",
                                SettingsSection::Rules,
                                IconName::Zap,
                                "Reglas",
                                p,
                                cx,
                            ))
                            .child(self.settings_nav_item(
                                "set-upd",
                                SettingsSection::Updates,
                                IconName::Download,
                                "Actualizaciones",
                                p,
                                cx,
                            ))
                            .child(self.settings_nav_item(
                                "set-io",
                                SettingsSection::ImportExport,
                                IconName::Folder,
                                "Importación y exportación",
                                p,
                                cx,
                            )),
                    ),
            )
            .child(
                v_flex()
                    .id("settings-scroll")
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .overflow_y_scroll()
                    .p_6()
                    .gap_3()
                    .when_some(self.settings_feedback.as_ref(), |col, (ok, msg)| {
                        let tone = if *ok { p.success } else { p.danger };
                        col.child(
                            h_flex()
                                .max_w(px(880.))
                                .px_3()
                                .py_2()
                                .rounded(px(8.))
                                .bg(tone.alpha(0.10))
                                .border_1()
                                .border_color(tone.alpha(0.35))
                                .items_center()
                                .justify_between()
                                .text_xs()
                                .text_color(tone)
                                .child(msg.clone())
                                .child(
                                    Button::new("set-dismiss-fb")
                                        .xsmall()
                                        .ghost()
                                        .icon(Icon::new(IconName::X))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.settings_feedback = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
                    .child(body),
            )
    }

    fn settings_nav_item(
        &self,
        id: &'static str,
        section: SettingsSection,
        icon: IconName,
        label: &'static str,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.settings_section == section && self.settings_query.trim().is_empty();

        h_flex()
            .id(id)
            .h(px(34.))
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
                this.settings_section = section;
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

    fn render_settings_appearance(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let s = &self.settings;

        let mut accent_dots: Vec<AnyElement> = Vec::new();
        for preset in AccentPreset::all() {
            let active = self.accent == preset;
            let swatch = preset.color(p.is_dark);
            accent_dots.push(
                div()
                    .id(("cfg-acc", preset as usize))
                    .size(px(22.))
                    .rounded_full()
                    .bg(swatch)
                    .border_2()
                    .border_color(if active {
                        p.text_primary
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_accent(preset, cx);
                    }))
                    .when(active, |el| {
                        el.child(
                            Icon::new(IconName::Check)
                                .size(px(11.))
                                .text_color(if p.is_dark {
                                    rgb(0x0f172a)
                                } else {
                                    rgb(0xffffff)
                                }),
                        )
                    })
                    .into_any_element(),
            );
        }

        let mut backdrop_pills: Vec<AnyElement> = Vec::new();
        for mode in [BackdropMode::MicaAlt, BackdropMode::Acrylic, BackdropMode::Opaque] {
            let active = self.backdrop_mode == mode;
            backdrop_pills.push(
                div()
                    .id(("cfg-bd", mode as usize))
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
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_backdrop(mode, window, cx);
                    }))
                    .child(mode.label())
                    .into_any_element(),
            );
        }

        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Idioma y apariencia", p))
            .child(settings_card(
                IconName::Globe,
                "Idioma de la interfaz",
                "Idioma utilizado en pestañas, columnas y menús del sistema.",
                p,
                pill_tag("Español (Igual que Windows)", p),
            ))
            .child(settings_card(
                IconName::Moon,
                "Tema",
                "Alterna entre el esquema claro de alto contraste y el esquema oscuro neutro.",
                p,
                h_flex()
                    .p(px(2.))
                    .rounded(px(7.))
                    .bg(p.canvas_bg)
                    .border_1()
                    .border_color(p.border_subtle)
                    .gap(px(2.))
                    .child(theme_pill("cfg-th-light", "Claro", !self.is_dark, p, cx, false))
                    .child(theme_pill("cfg-th-dark", "Oscuro", self.is_dark, p, cx, true)),
            ))
            .child(settings_card(
                IconName::Layers,
                "Material de fondo (Windows 11)",
                "Usa Mica Alt o Acrylic nativos de DWM para dejar pasar el fondo del escritorio.",
                p,
                h_flex()
                    .p(px(2.))
                    .rounded(px(7.))
                    .bg(p.canvas_bg)
                    .border_1()
                    .border_color(p.border_subtle)
                    .gap(px(2.))
                    .children(backdrop_pills),
            ))
            .child(settings_card(
                IconName::Palette,
                "Color de acento",
                "Personaliza el color principal de pestañas activas, interruptores y selección.",
                p,
                h_flex().gap_2().items_center().children(accent_dots),
            ))
            .child(settings_card(
                IconName::SlidersHorizontal,
                "Densidad de filas en tablas",
                "Controla el espaciado vertical en Procesos y Servicios.",
                p,
                self.settings_segmented_bool(
                    "cfg-density",
                    s.compact_density,
                    ("Cómoda", "Compacta"),
                    p,
                    cx,
                    |st, val| st.compact_density = val,
                ),
            ))
            .child(settings_card(
                IconName::ZoomIn,
                "Escala de la interfaz",
                "Ajusta la preferencia de escala general guardada en el perfil (80% – 150%).",
                p,
                self.settings_segmented_u32(
                    "cfg-scale",
                    s.ui_scale_pct,
                    &[(90, "90%"), (100, "100%"), (110, "110%"), (125, "125%")],
                    p,
                    cx,
                    |st, val| st.ui_scale_pct = val,
                ),
            ))
            .child(settings_card(
                IconName::Type,
                "Tamaño de fuente base",
                "Preferencia de tamaño tipográfico de tablas e inspector (11 – 20 px).",
                p,
                self.settings_segmented_u32(
                    "cfg-fsize",
                    s.font_size_px,
                    &[(12, "12 px"), (13, "13 px"), (14, "14 px"), (16, "16 px")],
                    p,
                    cx,
                    |st, val| st.font_size_px = val,
                ),
            ))
            .child(settings_card(
                IconName::Type,
                "Fuentes del sistema",
                "Tipografía principal de interfaz y familia monoespaciada tabular.",
                p,
                h_flex()
                    .gap_1p5()
                    .child(pill_tag("Segoe UI Variable Text", p))
                    .child(pill_tag("Cascadia Mono", p)),
            ))
            .child(settings_card(
                IconName::Activity,
                "Resumen de recursos en Procesos",
                "Muestra u oculta la tira superior de 5 gráficos en vivo sobre la lista de procesos.",
                p,
                render_toggle_switch(
                    "cfg-res-strip",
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
            .child(settings_card(
                IconName::Layers,
                "Agrupar procesos por aplicación",
                "Combina múltiples instancias del mismo ejecutable en una fila expandible.",
                p,
                render_toggle_switch(
                    "cfg-grouped",
                    self.grouped_view,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_grouped_view(cx);
                    }),
                ),
            ))
            .child(settings_card(
                IconName::PanelRight,
                "Mostrar panel lateral \"Este PC\"",
                "Muestra el resumen del hardware del equipo a la derecha cuando no hay selección.",
                p,
                render_toggle_switch(
                    "cfg-pc-panel",
                    self.show_pc_panel,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_pc_panel(cx);
                    }),
                ),
            ))
            .child(settings_card(
                IconName::PanelRight,
                "Barra de estado inferior",
                "Muestra subprocesos, identificadores, caché del sistema y control de pausa.",
                p,
                render_toggle_switch(
                    "cfg-status-bar",
                    s.show_status_bar,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| st.show_status_bar = !st.show_status_bar);
                    }),
                ),
            ))
    }

    fn render_settings_startup_tray(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Inicio y bandeja", p))
            .child(settings_card(
                IconName::Power,
                "Iniciar automáticamente con Windows",
                "Registra TaskPulse en HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run para el usuario actual.",
                p,
                render_toggle_switch(
                    "cfg-autostart",
                    self.autostart_enabled,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_autostart(cx);
                    }),
                ),
            ))
            .child(settings_card(
                IconName::X,
                "Mantener en la bandeja al cerrar",
                "Conserva el muestreo y el registro de historial activo al ocultar la ventana.",
                p,
                render_toggle_switch(
                    "cfg-tray-close",
                    self.settings.tray_keep_on_close,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.tray_keep_on_close = !st.tray_keep_on_close
                        });
                    }),
                ),
            ))
            .child(settings_card(
                IconName::ExternalLink,
                "Reabrir desde la bandeja",
                "Pestaña que se muestra al restaurar TaskPulse desde la bandeja del sistema.",
                p,
                self.settings_segmented_str(
                    "cfg-tray-reopen",
                    &self.settings.tray_reopen_mode,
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
            .child(settings_card(
                IconName::Shield,
                "Confirmar antes de finalizar tarea",
                "Preferencia de seguridad para acciones de terminación rápida sobre procesos.",
                p,
                render_toggle_switch(
                    "cfg-confirm-kill",
                    self.settings.confirm_end_task,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.confirm_end_task = !st.confirm_end_task
                        });
                    }),
                ),
            ))
    }

    fn render_settings_shortcuts(&self, p: UiPalette) -> impl IntoElement {
        let rows = [
            ("Clic derecho (fila)", "Abre el menú contextual de Procesos o Servicios"),
            ("Clic izquierdo (fila)", "Inspecciona el proceso y sus metadatos en el panel derecho"),
            ("Clic en Proceso padre", "Salta directamente al proceso padre en la lista"),
            ("Clic en fila de Historial", "Abre la ficha detallada de ese proceso"),
            ("Barra inferior (En vivo)", "Pausa o reanuda el muestreo en tiempo real"),
            ("Botón + en Historial", "Superpone una segunda métrica en el eje derecho"),
        ];

        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Atajos y controles rápidos", p))
            .children(rows.into_iter().map(|(keys, desc)| {
                h_flex()
                    .w_full()
                    .px_4()
                    .py_3()
                    .rounded(px(10.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(div().text_xs().text_color(p.text_secondary).child(desc))
                    .child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded(px(6.))
                            .bg(p.surface_elevated)
                            .border_1()
                            .border_color(p.border_strong)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(keys),
                    )
            }))
    }

    fn render_settings_permissions(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let s = &self.settings;

        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Permisos", p))
            .child(
                v_flex()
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
                            .gap_4()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_3()
                                    .child(card_icon_box(IconName::Shield, p))
                                    .child(card_title_desc(
                                        "Ejecutar como administrador",
                                        "Autoriza ejecutar TaskPulse elevado desde el inicio de sesión y accesos directos para controlar todos los procesos.",
                                        p,
                                    )),
                            )
                            .child(status_badge_pill(
                                if self.is_elevated {
                                    "Administrador"
                                } else {
                                    "Estándar"
                                },
                                self.is_elevated,
                                p,
                            )),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .pt_2()
                            .border_t_1()
                            .border_color(p.border_subtle.alpha(0.65))
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child(if self.is_elevated {
                                        "Proceso actual: administrador · Control total de Win32 habilitado."
                                    } else {
                                        "Proceso actual: estándar · Reinicia elevado para gestionar servicios protegidos o IFEO."
                                    }),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2p5()
                                    .when(!self.is_elevated, |r| {
                                        r.child(
                                            Button::new("perm-relaunch")
                                                .xsmall()
                                                .primary()
                                                .label("Reiniciar como administrador")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.trigger_relaunch_admin(cx);
                                                })),
                                        )
                                    })
                                    .child(render_toggle_switch(
                                        "perm-admin-pref",
                                        s.run_as_admin_on_startup,
                                        true,
                                        p,
                                        cx.listener(|this, _, _, cx| {
                                            this.update_setting(cx, |st| {
                                                st.run_as_admin_on_startup =
                                                    !st.run_as_admin_on_startup
                                            });
                                        }),
                                    )),
                            ),
                    ),
            )
            .child(
                v_flex()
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
                            .gap_4()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_3()
                                    .child(card_icon_box(IconName::Shield, p))
                                    .child(card_title_desc(
                                        "Servicio de telemetría Win32 nativo",
                                        "TaskPulse recopila telemetría directamente mediante APIs Win32, DXGI, IP Helper, SCM y Restart Manager sin instalar servicios externos.",
                                        p,
                                    )),
                            )
                            .child(status_badge_pill("Conectado · Nativo", true, p)),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .pt_2()
                            .border_t_1()
                            .border_color(p.border_subtle.alpha(0.65))
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child("100% clean-room bajo licencia MIT, sin controladores invasivos."),
                            )
                            .child(
                                Button::new("perm-refresh-svc")
                                    .xsmall()
                                    .secondary()
                                    .label("Actualizar estado")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_permissions_status(cx);
                                    })),
                            ),
                    ),
            )
            .child(settings_card(
                IconName::Zap,
                "Sensores del kernel (PawnIO)",
                "Lectura avanzada de temperaturas y voltajes por núcleo si cuentas con el controlador PawnIO instalado en el sistema.",
                p,
                h_flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        Button::new("perm-pawnio-web")
                            .xsmall()
                            .secondary()
                            .icon(Icon::new(IconName::ExternalLink))
                            .label("Sitio web de PawnIO")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_external_link("https://pawnio.eu/", cx);
                            })),
                    )
                    .child(render_toggle_switch(
                        "perm-kernel-sens",
                        s.kernel_sensors_enabled,
                        true,
                        p,
                        cx.listener(|this, _, _, cx| {
                            this.update_setting(cx, |st| {
                                st.kernel_sensors_enabled = !st.kernel_sensors_enabled
                            });
                        }),
                    )),
            ))
            .child(
                v_flex()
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
                            .gap_4()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_3()
                                    .child(card_icon_box(IconName::Keyboard, p))
                                    .child(card_title_desc(
                                        "Sustituir el Administrador de tareas",
                                        "Hace que Ctrl+Shift+Esc y otros accesos al Administrador de tareas de Windows abran TaskPulse automáticamente.",
                                        p,
                                    )),
                            )
                            .child(status_badge_pill(
                                if self.taskmgr_replaced {
                                    "Sustituido por TaskPulse"
                                } else {
                                    "Administrador de Windows activo"
                                },
                                self.taskmgr_replaced,
                                p,
                            )),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .pt_2()
                            .border_t_1()
                            .border_color(p.border_subtle.alpha(0.65))
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("perm-tm-refresh")
                                            .xsmall()
                                            .secondary()
                                            .label("Actualizar estado")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.refresh_permissions_status(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("perm-tm-toggle")
                                            .xsmall()
                                            .with_variant(if self.taskmgr_replaced {
                                                gpui_kit::component::button::ButtonVariant::Danger
                                            } else {
                                                gpui_kit::component::button::ButtonVariant::Primary
                                            })
                                            .label(if self.taskmgr_replaced {
                                                "Desactivar sustitución"
                                            } else {
                                                "Activar sustitución"
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_taskmgr_replacement(cx);
                                            })),
                                    ),
                            )
                            .child(
                                Button::new("perm-tm-open-win")
                                    .xsmall()
                                    .ghost()
                                    .icon(Icon::new(IconName::ExternalLink))
                                    .label("Abrir temporalmente el Administrador de Windows")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.launch_windows_taskmgr(cx);
                                    })),
                            ),
                    ),
            )
    }

    fn render_settings_animations(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let s = &self.settings;

        let mut gpu_opts: Vec<(&'static str, String)> = vec![("auto", "Automático".to_string())];
        if let Some(gpu) = self.snapshot.gpus.first() {
            gpu_opts.push(("primary", gpu.name.clone()));
        }

        let mut gpu_pills: Vec<AnyElement> = Vec::new();
        for (idx, (key, label)) in gpu_opts.into_iter().enumerate() {
            let active = s.render_gpu == key;
            gpu_pills.push(
                div()
                    .id(("anim-gpu", idx))
                    .px_2p5()
                    .py_1()
                    .rounded(px(5.))
                    .max_w(px(210.))
                    .truncate()
                    .bg(if active {
                        p.surface_elevated
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(move |st| st.bg(p.surface_hover))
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
                        this.update_setting(cx, |st| st.render_gpu = key.to_string());
                    }))
                    .child(label)
                    .into_any_element(),
            );
        }

        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Animaciones", p))
            .child(settings_card(
                IconName::Monitor,
                "Transiciones de ventana",
                "Fundido suave al mostrar, ocultar, minimizar o restaurar la ventana de TaskPulse.",
                p,
                render_toggle_switch(
                    "cfg-win-trans",
                    s.window_transitions_enabled,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.window_transitions_enabled = !st.window_transitions_enabled
                        });
                    }),
                ),
            ))
            .child(settings_card(
                IconName::Sparkles,
                "Animaciones de la interfaz",
                "Transiciones de pestañas, indicador deslizante de selección y micro-animaciones.",
                p,
                render_toggle_switch(
                    "cfg-ui-anim",
                    s.ui_animations_enabled,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.ui_animations_enabled = !st.ui_animations_enabled
                        });
                    }),
                ),
            ))
            .child(settings_card(
                IconName::Activity,
                "Animaciones de los gráficos",
                "Una frecuencia de fotogramas mayor mejora la fluidez visual y utiliza más recursos de GPU.",
                p,
                self.settings_segmented_str(
                    "cfg-chart-fps",
                    &s.chart_fps_mode,
                    &[
                        ("off", "Sin interpolación"),
                        ("30", "Equilibrada (30 fps)"),
                        ("60", "Fluida (60 fps)"),
                    ],
                    p,
                    cx,
                    |st, val| {
                        st.smooth_60fps = val != "off";
                        st.chart_fps_mode = val;
                    },
                ),
            ))
            .child(settings_card(
                IconName::Gauge,
                "Aceleración por hardware",
                "Usa GPUI sobre DirectX/GPU para dibujar las curvas Bézier y tablas sin cargar la CPU.",
                p,
                render_toggle_switch(
                    "cfg-hw-accel",
                    s.hardware_acceleration,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.hardware_acceleration = !st.hardware_acceleration
                        });
                    }),
                ),
            ))
            .child(settings_card(
                IconName::Gauge,
                "GPU de renderizado",
                "Elige el adaptador gráfico preferido cuando hay múltiples GPUs DXGI disponibles.",
                p,
                h_flex()
                    .p(px(2.))
                    .rounded(px(7.))
                    .bg(p.canvas_bg)
                    .border_1()
                    .border_color(p.border_subtle)
                    .gap(px(2.))
                    .children(gpu_pills),
            ))
            .child(settings_card(
                IconName::LayoutGrid,
                "Mostrar cuadrícula en gráficos",
                "Muestra líneas de referencia horizontales y verticales en Historial y Rendimiento.",
                p,
                render_toggle_switch(
                    "cfg-chart-grid",
                    s.show_chart_grid,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| st.show_chart_grid = !st.show_chart_grid);
                    }),
                ),
            ))
    }

    fn render_settings_data_history(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let s = &self.settings;
        let recorded = self.snapshot.history.cpu_percent.len();

        let mut interval_pills: Vec<AnyElement> = Vec::new();
        for (ms, label) in [(500u64, "0.5 s"), (1000, "1 s"), (2000, "2 s"), (5000, "5 s")] {
            let active = s.sample_interval_ms == ms;
            interval_pills.push(
                div()
                    .id(("cfg-int", ms as usize))
                    .px_2p5()
                    .py_1()
                    .rounded(px(5.))
                    .bg(if active {
                        p.surface_elevated
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(move |st| st.bg(p.surface_hover))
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
                        this.set_sample_interval(ms, cx);
                    }))
                    .child(label)
                    .into_any_element(),
            );
        }

        let check_items: &[(&str, &str, bool, Option<fn(&mut monitor_core::AppSettings)>)] = &[
            (
                "Lecturas del sistema",
                "Totales de CPU, memoria, discos, red y GPU (siempre activo)",
                true,
                None,
            ),
            (
                "Procesador",
                "Frecuencia, subprocesos y detalle por núcleo lógico",
                s.rec_cpu_detail,
                Some(|st| st.rec_cpu_detail = !st.rec_cpu_detail),
            ),
            (
                "Sensores",
                "Lecturas de temperatura y límites térmicos disponibles",
                s.rec_sensors,
                Some(|st| st.rec_sensors = !st.rec_sensors),
            ),
            (
                "Detalle de memoria",
                "Confirmada, en caché, bloque paginado y no paginado",
                s.rec_memory_detail,
                Some(|st| st.rec_memory_detail = !st.rec_memory_detail),
            ),
            (
                "Recuentos del sistema",
                "Procesos, subprocesos e identificadores abiertos",
                s.rec_system_counts,
                Some(|st| st.rec_system_counts = !st.rec_system_counts),
            ),
            (
                "Cada disco",
                "Capacidad, espacio libre y actividad de volúmenes",
                s.rec_per_disk,
                Some(|st| st.rec_per_disk = !st.rec_per_disk),
            ),
            (
                "Cada adaptador de red",
                "Velocidad de recepción y envío por interfaz",
                s.rec_per_net,
                Some(|st| st.rec_per_net = !st.rec_per_net),
            ),
            (
                "Cada GPU",
                "Uso y memoria VRAM dedicada por adaptador DXGI",
                s.rec_per_gpu,
                Some(|st| st.rec_per_gpu = !st.rec_per_gpu),
            ),
            (
                "Detalle de batería",
                "Estado de energía y carga en equipos portátiles",
                s.rec_battery,
                Some(|st| st.rec_battery = !st.rec_battery),
            ),
            (
                "Procesos: disco",
                "Lectura y escritura en disco de cada proceso registrado",
                s.rec_proc_disk,
                Some(|st| st.rec_proc_disk = !st.rec_proc_disk),
            ),
            (
                "Procesos: red",
                "Correlación de sockets TCP/UDP por proceso",
                s.rec_proc_net,
                Some(|st| st.rec_proc_net = !st.rec_proc_net),
            ),
            (
                "Procesos: memoria y recuentos",
                "Subprocesos, identificadores e historial por proceso",
                s.rec_proc_gpu,
                Some(|st| st.rec_proc_gpu = !st.rec_proc_gpu),
            ),
        ];

        let mut left_checks: Vec<AnyElement> = Vec::new();
        let mut right_checks: Vec<AnyElement> = Vec::new();
        for (idx, &(title, sub, checked, toggle_fn)) in check_items.iter().enumerate() {
            let locked = toggle_fn.is_none();
            let row = h_flex()
                .id(("rec-chk", idx))
                .w_full()
                .items_start()
                .gap_2p5()
                .p_1p5()
                .rounded(px(6.))
                .when(!locked, |r| {
                    r.cursor_pointer().hover(move |st| st.bg(p.surface_hover))
                })
                .when_some(toggle_fn, |r, f| {
                    r.on_click(cx.listener(move |this, _, _, cx| {
                        this.update_setting(cx, f);
                    }))
                })
                .child(
                    div()
                        .size(px(16.))
                        .mt(px(1.))
                        .flex_shrink_0()
                        .rounded(px(4.))
                        .bg(if checked { p.accent } else { p.canvas_bg })
                        .border_1()
                        .border_color(if checked {
                            p.accent
                        } else {
                            p.border_strong
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(checked, |b| {
                            b.child(
                                Icon::new(IconName::Check)
                                    .size(px(11.))
                                    .text_color(if p.is_dark {
                                        rgb(0x0f172a)
                                    } else {
                                        rgb(0xffffff)
                                    }),
                            )
                        }),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.))
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child(title),
                                )
                                .when(locked, |h| {
                                    h.child(
                                        div()
                                            .px_1p5()
                                            .rounded(px(4.))
                                            .bg(p.surface_elevated)
                                            .text_xs()
                                            .text_color(p.text_muted)
                                            .child("Siempre se registra"),
                                    )
                                }),
                        )
                        .child(div().text_xs().text_color(p.text_muted).child(sub)),
                )
                .into_any_element();

            if idx % 2 == 0 {
                left_checks.push(row);
            } else {
                right_checks.push(row);
            }
        }

        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Datos e historial", p))
            .child(settings_card(
                IconName::Clock,
                "Frecuencia de actualización",
                "Los intervalos más cortos dan gráficos más finos pero consumen algo más de CPU.",
                p,
                h_flex()
                    .p(px(2.))
                    .rounded(px(7.))
                    .bg(p.canvas_bg)
                    .border_1()
                    .border_color(p.border_subtle)
                    .gap(px(2.))
                    .children(interval_pills),
            ))
            .child(settings_card(
                IconName::Minus,
                "Actualización al minimizar",
                "Un intervalo más largo reduce la carga en segundo plano cuando la ventana está oculta.",
                p,
                self.settings_segmented_u32(
                    "cfg-min-int",
                    s.minimized_interval_secs as u32,
                    &[(2, "Cada 2 s"), (5, "Cada 5 s"), (10, "Cada 10 s")],
                    p,
                    cx,
                    |st, val| st.minimized_interval_secs = val as u64,
                ),
            ))
            .child(settings_card(
                IconName::Database,
                "Liberar memoria al ocultar la ventana",
                "Tras permanecer minimizada este tiempo, libera cachés temporales de gráficos.",
                p,
                self.settings_segmented_u32(
                    "cfg-rel-mem",
                    s.release_mem_hidden_mins,
                    &[(0, "Nunca"), (5, "Tras 5 min"), (10, "Tras 10 min"), (30, "Tras 30 min")],
                    p,
                    cx,
                    |st, val| st.release_mem_hidden_mins = val,
                ),
            ))
            .child(settings_card(
                IconName::Database,
                "Unidades de bytes",
                "Elige múltiplos binarios tradicionales (1 MB = 1024 KB) o decimales SI.",
                p,
                self.settings_segmented_str(
                    "cfg-byte-unit",
                    &s.byte_unit_mode,
                    &[
                        ("binary", "Tradicional (1024)"),
                        ("decimal", "Decimal (1000)"),
                    ],
                    p,
                    cx,
                    |st, val| st.byte_unit_mode = val,
                ),
            ))
            .child(settings_card(
                IconName::ArrowUpDown,
                "Unidad de velocidad de red",
                "Muestra tasas de red en bytes por segundo (MB/s) o bits por segundo (Mbps) en vivo.",
                p,
                self.settings_segmented_str(
                    "cfg-net-unit",
                    &s.net_speed_unit,
                    &[("MB/s", "MB/s"), ("Mbps", "Mbps")],
                    p,
                    cx,
                    |st, val| st.net_speed_unit = val,
                ),
            ))
            .child(settings_card(
                IconName::Clock,
                "Registrar historial",
                "Almacena métricas e historial de procesos en memoria solo en este equipo (hasta 15 min).",
                p,
                render_toggle_switch(
                    "cfg-rec-hist",
                    s.record_history_enabled,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.record_history_enabled = !st.record_history_enabled
                        });
                    }),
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
                    .shadow(card_shadow(p.is_dark))
                    .gap_2p5()
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("Qué registrar"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child("Selecciona qué categorías de telemetría se conservan en el búfer de sesión."),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap_4()
                            .child(v_flex().flex_1().min_w_0().gap_1().children(left_checks))
                            .child(v_flex().flex_1().min_w_0().gap_1().children(right_checks)),
                    ),
            )
            .child(settings_card(
                IconName::Activity,
                "Procesos por fotograma",
                "Cantidad de procesos más activos almacenados en cada muestra del historial.",
                p,
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(self.settings_segmented_u32(
                        "cfg-ppf",
                        s.history_procs_per_frame as u32,
                        &[(10, "10"), (20, "20 (predet.)"), (30, "30")],
                        p,
                        cx,
                        |st, val| st.history_procs_per_frame = val as usize,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(p.text_muted)
                            .child(format!("{recorded} muestras")),
                    )
                    .child(
                        Button::new("cfg-clear-hist")
                            .xsmall()
                            .secondary()
                            .icon(Icon::new(IconName::Trash))
                            .label("Limpiar")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.clear_history_data(cx);
                            })),
                    ),
            ))
    }

    fn render_settings_ai(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Acceso de IA", p))
            .child(settings_card(
                IconName::Bot,
                "Permitir clientes de IA",
                "Habilita la exposición local de solo lectura de procesos, rendimiento, historial y servicios para asistentes MCP. Nunca permite finalizar tareas ni alterar tu configuración sin permiso.",
                p,
                h_flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        Button::new("ai-guide")
                            .xsmall()
                            .secondary()
                            .icon(Icon::new(IconName::ExternalLink))
                            .label("Guía")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_external_link("https://github.com/Patoma89/taskpulse", cx);
                            })),
                    )
                    .child(render_toggle_switch(
                        "cfg-ai-mcp",
                        self.settings.ai_mcp_enabled,
                        true,
                        p,
                        cx.listener(|this, _, _, cx| {
                            this.update_setting(cx, |st| st.ai_mcp_enabled = !st.ai_mcp_enabled);
                        }),
                    )),
            ))
    }

    fn render_settings_rules(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rule_rows: Vec<AnyElement> = Vec::new();
        for (idx, rule) in self.settings.process_rules.iter().enumerate() {
            let mode_label = if rule.efficiency_mode {
                "Modo de eficiencia"
            } else {
                match rule.priority.as_str() {
                    "low" => "Prioridad Baja",
                    "high" => "Prioridad Alta",
                    _ => "Prioridad Normal",
                }
            };
            rule_rows.push(
                h_flex()
                    .id(("rule-row", idx))
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .bg(p.canvas_bg.alpha(0.55))
                    .border_1()
                    .border_color(p.border_subtle)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap_2p5()
                            .items_center()
                            .child(Icon::new(IconName::Zap).size(px(13.)).text_color(p.accent))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(rule.process_name.clone()),
                            )
                            .child(pill_tag(mode_label, p)),
                    )
                    .child(
                        Button::new(("rule-del", idx))
                            .xsmall()
                            .ghost()
                            .icon(Icon::new(IconName::Trash))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_process_rule(idx, cx);
                            })),
                    )
                    .into_any_element(),
            );
        }

        let mut draft_pills: Vec<AnyElement> = Vec::new();
        for (idx, (key, label)) in [
            ("efficiency", "Eficiencia"),
            ("low", "Baja"),
            ("normal", "Normal"),
            ("high", "Alta"),
        ]
        .into_iter()
        .enumerate()
        {
            let active = self.rule_draft_mode == key;
            draft_pills.push(
                div()
                    .id(("rule-mode", idx))
                    .px_2()
                    .py_1()
                    .rounded(px(5.))
                    .bg(if active {
                        p.surface_elevated
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(move |st| st.bg(p.surface_hover))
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
                        this.rule_draft_mode = key.to_string();
                        cx.notify();
                    }))
                    .child(label)
                    .into_any_element(),
            );
        }

        let mut starred_pills: Vec<AnyElement> = Vec::new();
        let mut starred_list: Vec<String> = self.starred_processes.iter().cloned().collect();
        starred_list.sort();
        for name in starred_list {
            let name_rem = name.clone();
            starred_pills.push(
                h_flex()
                    .id(("cfg-unstar", starred_pills.len()))
                    .px_2p5()
                    .py_1()
                    .rounded_full()
                    .bg(p.surface_elevated)
                    .border_1()
                    .border_color(p.border_subtle)
                    .hover(move |s| s.bg(p.surface_hover))
                    .cursor_pointer()
                    .items_center()
                    .gap_1p5()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_starred_process(name_rem.clone(), cx);
                    }))
                    .child(Icon::new(IconName::Star).size(px(11.)).text_color(p.warning))
                    .child(div().text_xs().text_color(p.text_primary).child(name))
                    .child(Icon::new(IconName::X).size(px(10.)).text_color(p.text_muted))
                    .into_any_element(),
            );
        }

        let mut pinned_pills: Vec<AnyElement> = Vec::new();
        for svc in self.settings.pinned_services.clone() {
            let svc_rem = svc.clone();
            pinned_pills.push(
                h_flex()
                    .id(("cfg-unpin", pinned_pills.len()))
                    .px_2p5()
                    .py_1()
                    .rounded_full()
                    .bg(p.surface_elevated)
                    .border_1()
                    .border_color(p.border_subtle)
                    .hover(move |s| s.bg(p.surface_hover))
                    .cursor_pointer()
                    .items_center()
                    .gap_1p5()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_pin_service(svc_rem.clone(), cx);
                    }))
                    .child(Icon::new(IconName::Pin).size(px(11.)).text_color(p.accent))
                    .child(div().text_xs().text_color(p.text_primary).child(svc))
                    .child(Icon::new(IconName::X).size(px(10.)).text_color(p.text_muted))
                    .into_any_element(),
            );
        }

        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Reglas", p))
            .child(
                v_flex()
                    .w_full()
                    .p_4()
                    .rounded(px(10.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .shadow(card_shadow(p.is_dark))
                    .gap_3()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap_3()
                            .child(card_icon_box(IconName::Zap, p))
                            .child(card_title_desc(
                                "Establecer automáticamente la prioridad o el modo de eficiencia al iniciar un programa",
                                "Las reglas guardadas se aplican inmediatamente sobre los procesos en ejecución y sobre nuevas instancias.",
                                p,
                            )),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .items_center()
                            .child(div().flex_1().min_w_0().child(Input::new(&self.rule_process_input)))
                            .child(
                                h_flex()
                                    .p(px(2.))
                                    .rounded(px(7.))
                                    .bg(p.canvas_bg)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .gap(px(2.))
                                    .children(draft_pills),
                            )
                            .child(
                                Button::new("rule-add-btn")
                                    .small()
                                    .primary()
                                    .label("Añadir")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.add_process_rule(window, cx);
                                    })),
                            ),
                    )
                    .when(!rule_rows.is_empty(), |card| {
                        card.child(v_flex().w_full().gap_1p5().children(rule_rows))
                    }),
            )
            .child(settings_card(
                IconName::EyeOff,
                "Ocultar procesos inactivos por defecto",
                "Muestra únicamente los procesos con actividad de CPU o disco en curso.",
                p,
                render_toggle_switch(
                    "cfg-active-only",
                    self.active_only,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_active_only(cx);
                    }),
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
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Procesos destacados"),
                    )
                    .child(if starred_pills.is_empty() {
                        div()
                            .text_xs()
                            .text_color(p.text_muted)
                            .child("Aún no marcaste procesos como destacados (clic derecho → Añadir a destacados).")
                            .into_any_element()
                    } else {
                        h_flex().gap_1p5().flex_wrap().children(starred_pills).into_any_element()
                    }),
            )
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
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Servicios anclados arriba"),
                    )
                    .child(if pinned_pills.is_empty() {
                        div()
                            .text_xs()
                            .text_color(p.text_muted)
                            .child("No hay servicios anclados (clic derecho en Servicios → Anclar arriba).")
                            .into_any_element()
                    } else {
                        h_flex().gap_1p5().flex_wrap().children(pinned_pills).into_any_element()
                    }),
            )
    }

    fn render_settings_updates(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.settings;

        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Actualizaciones", p))
            .child(settings_card(
                IconName::Download,
                "TaskPulse está actualizado",
                "Versión actual 0.1.0 · Estable · Suite Pulse (github.com/Patoma89/taskpulse)",
                p,
                Button::new("upd-check")
                    .small()
                    .secondary()
                    .icon(Icon::new(IconName::RefreshCw))
                    .label("Buscar actualizaciones")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_external_link(
                            "https://github.com/Patoma89/taskpulse/releases",
                            cx,
                        );
                    })),
            ))
            .child(settings_card(
                IconName::RefreshCw,
                "Buscar actualizaciones automáticamente",
                "Comprueba nuevas versiones en GitHub Releases y Patoma89 App Center.",
                p,
                render_toggle_switch(
                    "upd-auto",
                    s.auto_check_updates,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.auto_check_updates = !st.auto_check_updates
                        });
                    }),
                ),
            ))
            .child(settings_card(
                IconName::Bell,
                "Notificar las nuevas versiones",
                "Muestra un aviso cuando haya una compilación más reciente en Suite Pulse.",
                p,
                render_toggle_switch(
                    "upd-notify",
                    s.notify_updates,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| st.notify_updates = !st.notify_updates);
                    }),
                ),
            ))
            .child(settings_card(
                IconName::FileText,
                "Mostrar novedades después de actualizar",
                "Presenta las notas de la versión tras instalar una actualización de TaskPulse.",
                p,
                h_flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        Button::new("upd-changelog")
                            .xsmall()
                            .secondary()
                            .label("Ver cambios de esta versión")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_external_link(
                                    "https://github.com/Patoma89/taskpulse/releases",
                                    cx,
                                );
                            })),
                    )
                    .child(render_toggle_switch(
                        "upd-show-notes",
                        s.show_changelog_after_update,
                        true,
                        p,
                        cx.listener(|this, _, _, cx| {
                            this.update_setting(cx, |st| {
                                st.show_changelog_after_update = !st.show_changelog_after_update
                            });
                        }),
                    )),
            ))
            .child(settings_card(
                IconName::Sparkles,
                "Canal de actualizaciones",
                "Beta ofrece funciones anticipadas; Estable prioriza lanzamientos verificados.",
                p,
                self.settings_segmented_str(
                    "upd-chan",
                    &s.update_channel,
                    &[("stable", "Estable"), ("beta", "Beta")],
                    p,
                    cx,
                    |st, val| st.update_channel = val,
                ),
            ))
            .child(settings_card(
                IconName::Globe,
                "Origen de descarga",
                "Selecciona entre GitHub oficial o Patoma89 App Center como fuente de descargas.",
                p,
                self.settings_segmented_str(
                    "upd-src",
                    &s.download_source,
                    &[("github", "GitHub oficial"), ("appcenter", "App Center")],
                    p,
                    cx,
                    |st, val| st.download_source = val,
                ),
            ))
            .child(settings_card(
                IconName::Star,
                "Recordatorio de estrella",
                "Muestra discretamente un enlace para apoyar a TaskPulse con una estrella en GitHub.",
                p,
                render_toggle_switch(
                    "upd-star",
                    s.star_reminder_enabled,
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.update_setting(cx, |st| {
                            st.star_reminder_enabled = !st.star_reminder_enabled
                        });
                    }),
                ),
            ))
    }

    fn render_settings_import_export(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let path_str = settings_path().to_string_lossy().to_string();

        v_flex()
            .gap_2p5()
            .max_w(px(880.))
            .child(settings_header("Importación y exportación", p))
            .child(settings_card(
                IconName::Folder,
                "Archivo de configuración",
                "Exporta los ajustes y preferencias a taskpulse-backup.json + portapapeles, o importa un JSON copiado.",
                p,
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("cfg-export-btn")
                            .small()
                            .secondary()
                            .icon(Icon::new(IconName::Download))
                            .label("Exportar...")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.export_settings_to_file(cx);
                            })),
                    )
                    .child(
                        Button::new("cfg-import-btn")
                            .small()
                            .secondary()
                            .icon(Icon::new(IconName::Upload))
                            .label("Importar...")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.import_settings_from_clipboard(window, cx);
                            })),
                    ),
            ))
            .child(settings_card(
                IconName::FolderOpen,
                "Ubicación de settings.json",
                "Abre el Explorador seleccionando el archivo de configuración persistente.",
                p,
                Button::new("cfg-open-json")
                    .small()
                    .secondary()
                    .icon(Icon::new(IconName::FolderOpen))
                    .label("Mostrar en Explorador")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(err) = reveal_in_explorer(&path_str) {
                            this.settings_feedback = Some((false, err.to_string()));
                            cx.notify();
                        }
                    })),
            ))
            .child(settings_card(
                IconName::RotateCw,
                "Restablecer valores predeterminados",
                "Restaura tema, acento, intervalos, componentes y reglas a su estado inicial.",
                p,
                Button::new("cfg-reset-all")
                    .small()
                    .danger()
                    .icon(Icon::new(IconName::RotateCw))
                    .label("Restablecer todo")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.reset_settings_to_defaults(window, cx);
                    })),
            ))
    }

    fn render_settings_search_results(
        &self,
        needle: &str,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut results: Vec<AnyElement> = Vec::new();
        let catalog: &[(&str, SettingsSection)] = &[
            (
                "idioma tema claro oscuro mica acento fuente escala densidad panel barra",
                SettingsSection::Appearance,
            ),
            (
                "inicio bandeja windows cerrar reabrir confirmar",
                SettingsSection::StartupTray,
            ),
            ("atajos teclado clic derecho", SettingsSection::Shortcuts),
            (
                "permisos administrador uac elevación sustituir pawnio kernel",
                SettingsSection::Permissions,
            ),
            (
                "animaciones transiciones 60 fps gpu cuadrícula hardware",
                SettingsSection::Animations,
            ),
            (
                "datos historial retención limpiar muestras bytes mbps red registrar",
                SettingsSection::DataHistory,
            ),
            ("ia mcp acceso clientes", SettingsSection::AiAccess),
            ("reglas prioridad eficiencia destacados anclados", SettingsSection::Rules),
            (
                "actualizaciones canal github estrella novedades",
                SettingsSection::Updates,
            ),
            ("importar exportar json copiar restablecer respaldo", SettingsSection::ImportExport),
        ];

        for &(keywords, sec) in catalog {
            if keywords.contains(needle) {
                results.push(match sec {
                    SettingsSection::Appearance => {
                        self.render_settings_appearance(p, cx).into_any_element()
                    }
                    SettingsSection::StartupTray => {
                        self.render_settings_startup_tray(p, cx).into_any_element()
                    }
                    SettingsSection::Shortcuts => {
                        self.render_settings_shortcuts(p).into_any_element()
                    }
                    SettingsSection::Permissions => {
                        self.render_settings_permissions(p, cx).into_any_element()
                    }
                    SettingsSection::Animations => {
                        self.render_settings_animations(p, cx).into_any_element()
                    }
                    SettingsSection::DataHistory => {
                        self.render_settings_data_history(p, cx).into_any_element()
                    }
                    SettingsSection::AiAccess => self.render_settings_ai(p, cx).into_any_element(),
                    SettingsSection::Rules => self.render_settings_rules(p, cx).into_any_element(),
                    SettingsSection::Updates => {
                        self.render_settings_updates(p, cx).into_any_element()
                    }
                    SettingsSection::ImportExport => {
                        self.render_settings_import_export(p, cx).into_any_element()
                    }
                });
            }
        }

        v_flex()
            .gap_5()
            .max_w(px(880.))
            .when(results.is_empty(), |col| {
                col.child(
                    div()
                        .p_4()
                        .rounded(px(10.))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border_subtle)
                        .text_sm()
                        .text_color(p.text_muted)
                        .child("No se encontraron opciones de configuración para esa búsqueda."),
                )
            })
            .children(results)
    }

    #[allow(clippy::too_many_arguments)]
    fn settings_segmented_bool(
        &self,
        id: &'static str,
        current: bool,
        labels: (&'static str, &'static str),
        p: UiPalette,
        cx: &mut Context<Self>,
        apply: fn(&mut monitor_core::AppSettings, bool),
    ) -> impl IntoElement {
        let mut pills: Vec<AnyElement> = Vec::with_capacity(2);
        for (idx, (val, label)) in [(false, labels.0), (true, labels.1)].into_iter().enumerate() {
            let active = current == val;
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

    #[allow(clippy::too_many_arguments)]
    fn settings_segmented_u32(
        &self,
        id: &'static str,
        current: u32,
        options: &[(u32, &'static str)],
        p: UiPalette,
        cx: &mut Context<Self>,
        apply: fn(&mut monitor_core::AppSettings, u32),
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

    #[allow(clippy::too_many_arguments)]
    fn settings_segmented_str(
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
}

fn theme_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    p: UiPalette,
    cx: &mut Context<MonitorView>,
    target_dark: bool,
) -> impl IntoElement {
    div()
        .id(id)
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
        .on_click(cx.listener(move |this, _, window, cx| {
            this.set_dark_mode(target_dark, window, cx);
        }))
        .child(label)
}

fn settings_header(title: &'static str, p: UiPalette) -> impl IntoElement {
    div()
        .text_base()
        .font_weight(FontWeight::BOLD)
        .text_color(p.text_primary)
        .pb_1()
        .child(title)
}

fn pill_tag(label: &'static str, p: UiPalette) -> impl IntoElement {
    div()
        .px_2p5()
        .py_1()
        .rounded(px(6.))
        .bg(p.surface_elevated)
        .border_1()
        .border_color(p.border_subtle)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text_secondary)
        .child(label)
}

fn status_badge_pill(label: &'static str, ok: bool, p: UiPalette) -> impl IntoElement {
    let tone = if ok { p.success } else { p.text_muted };
    h_flex()
        .px_2p5()
        .py_1()
        .rounded_full()
        .bg(if ok {
            tone.alpha(0.14)
        } else {
            p.surface_elevated
        })
        .border_1()
        .border_color(if ok {
            tone.alpha(0.4)
        } else {
            p.border_subtle
        })
        .items_center()
        .gap_1p5()
        .child(div().size(px(6.)).rounded_full().bg(tone))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if ok { p.text_primary } else { p.text_secondary })
                .child(label),
        )
}

fn card_icon_box(icon: IconName, p: UiPalette) -> impl IntoElement {
    div()
        .size(px(30.))
        .flex_shrink_0()
        .rounded(px(8.))
        .bg(p.surface_elevated)
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(icon).size(px(15.)).text_color(p.text_secondary))
}

fn card_title_desc(title: &'static str, description: &'static str, p: UiPalette) -> impl IntoElement {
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
        .child(div().text_xs().text_color(p.text_muted).child(description))
}

fn settings_card(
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
                .child(card_icon_box(icon, p))
                .child(card_title_desc(title, description, p)),
        )
        .child(div().flex_shrink_0().child(control))
}
