use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::{CURRENT_VERSION, reveal_in_explorer, settings_path};

use crate::palette::{UiPalette, card_shadow};
use crate::{MonitorTab, MonitorView, UpdateUiState};

const APP_CENTER_URL: &str = "https://patoma89.github.io/";
const GITHUB_PROFILE_URL: &str = "https://github.com/Patoma89";
const REPO_URL: &str = "https://github.com/Patoma89/taskpulse";
const RELEASES_URL: &str = "https://github.com/Patoma89/taskpulse/releases";
const ISSUES_URL: &str = "https://github.com/Patoma89/taskpulse/issues";
const DISCUSSIONS_URL: &str = "https://github.com/Patoma89/taskpulse/discussions";
const LICENSE_URL: &str = "https://github.com/Patoma89/taskpulse/blob/main/LICENSE";
const DISCORD_URL: &str = "https://discord.gg/patoma89";
const YOUTUBE_URL: &str = "https://youtube.com/@patoma89";
const TWITCH_URL: &str = "https://twitch.tv/patoma89";

impl MonitorView {
    pub(crate) fn render_about(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg_path = settings_path().to_string_lossy().to_string();

        v_flex()
            .id("about-scroll")
            .size_full()
            .overflow_y_scroll()
            .p_6()
            .gap_4()
            .when_some(self.about_feedback.as_ref(), |col, (ok, msg)| {
                let tone = if *ok { p.success } else { p.danger };
                col.child(
                    h_flex()
                        .max_w(px(900.))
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
                            Button::new("ab-dismiss-fb")
                                .xsmall()
                                .ghost()
                                .icon(Icon::new(IconName::X))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.about_feedback = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                // Hero card
                h_flex()
                    .max_w(px(900.))
                    .p_5()
                    .rounded(px(12.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .shadow(card_shadow(p.is_dark))
                    .items_start()
                    .justify_between()
                    .gap_4()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_start()
                            .gap_4()
                            .child(
                                div()
                                    .size(px(56.))
                                    .flex_shrink_0()
                                    .rounded(px(14.))
                                    .bg(p.accent.alpha(0.16))
                                    .border_1()
                                    .border_color(p.accent.alpha(0.45))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(IconName::Activity)
                                            .size(px(28.))
                                            .text_color(p.accent),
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
                                            .gap_2p5()
                                            .child(
                                                div()
                                                    .text_xl()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(p.text_primary)
                                                    .child("TaskPulse"),
                                            )
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py_0p5()
                                                    .rounded(px(5.))
                                                    .bg(p.surface_elevated)
                                                    .text_xs()
                                                    .text_color(p.text_secondary)
                                                    .child(format!("{CURRENT_VERSION} · Estable · Suite Pulse")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(p.text_secondary)
                                            .child("Monitor de sistema y administrador de tareas nativo para Windows, parte de Patoma89 Suite Pulse."),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_muted)
                                            .child(format!(
                                                "{} · © 2026 Patoma89 · MIT",
                                                if self.is_elevated {
                                                    "Ejecutándose como administrador"
                                                } else {
                                                    "Ejecutándose como usuario estándar"
                                                }
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .child(match &self.update_state {
                                UpdateUiState::Available(info) => {
                                    let info_dl = info.clone();
                                    Button::new("ab-upd-install")
                                        .small()
                                        .primary()
                                        .cursor_pointer()
                                        .icon(Icon::new(IconName::Download))
                                        .label(format!("Actualizar a v{}", info.version))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.trigger_install_update(info_dl.clone(), cx);
                                        }))
                                        .into_any_element()
                                }
                                UpdateUiState::Checking => Button::new("ab-upd-checking")
                                    .small()
                                    .secondary()
                                    .disabled(true)
                                    .label("Buscando...")
                                    .into_any_element(),
                                UpdateUiState::Downloading { .. } => Button::new("ab-upd-dl")
                                    .small()
                                    .secondary()
                                    .disabled(true)
                                    .label("Descargando...")
                                    .into_any_element(),
                                _ => Button::new("ab-upd-check")
                                    .small()
                                    .secondary()
                                    .cursor_pointer()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .label("Buscar actualizaciones")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.trigger_check_for_updates(true, cx);
                                    }))
                                    .into_any_element(),
                            })
                            .child(
                                Button::new("ab-whats-new")
                                    .small()
                                    .secondary()
                                    .cursor_pointer()
                                    .label("Novedades")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_external_link(RELEASES_URL, cx);
                                    })),
                            )
                            .child(
                                Button::new("ab-exit")
                                    .small()
                                    .secondary()
                                    .cursor_pointer()
                                    .label("Salir de TaskPulse")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.quit_app(cx);
                                    })),
                            ),
                    ),
            )
            .child(
                // 2 featured links: App Center & GitHub Repo
                h_flex()
                    .max_w(px(900.))
                    .gap_3()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .p_4()
                            .rounded(px(12.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .shadow(card_shadow(p.is_dark))
                            .gap_3()
                            .child(
                                h_flex()
                                    .id("ab-card-appcenter")
                                    .items_center()
                                    .justify_between()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_external_link(APP_CENTER_URL, cx);
                                    }))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_3()
                                            .child(match self.app_center_avatar.clone() {
                                                Some(avatar) => div()
                                                    .size(px(36.))
                                                    .flex_shrink_0()
                                                    .rounded(px(9.))
                                                    .overflow_hidden()
                                                    .border_1()
                                                    .border_color(p.border_subtle)
                                                    .child(
                                                        img(avatar)
                                                            .size(px(36.))
                                                            .rounded(px(8.)),
                                                    )
                                                    .into_any_element(),
                                                None => div()
                                                    .size(px(36.))
                                                    .rounded(px(9.))
                                                    .bg(p.accent.alpha(0.14))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        Icon::new(IconName::Globe)
                                                            .size(px(18.))
                                                            .text_color(p.accent),
                                                    )
                                                    .into_any_element(),
                                            })
                                            .child(
                                                v_flex()
                                                    .gap_0p5()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(p.text_primary)
                                                            .child("Patoma89 App Center"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(p.accent)
                                                            .child("patoma89.github.io"),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        Icon::new(IconName::ExternalLink)
                                            .size(px(14.))
                                            .text_color(p.text_muted),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .pt_2()
                                    .border_t_1()
                                    .border_color(p.border_subtle.alpha(0.65))
                                    .gap_4()
                                    .child(about_mini_link(
                                        "ab-ac-dl",
                                        IconName::Download,
                                        "Descargar",
                                        APP_CENTER_URL,
                                        p,
                                        cx,
                                    ))
                                    .child(about_mini_link(
                                        "ab-ac-suite",
                                        IconName::BookOpen,
                                        "Suite Pulse",
                                        APP_CENTER_URL,
                                        p,
                                        cx,
                                    ))
                                    .child(about_mini_link(
                                        "ab-ac-rel",
                                        IconName::FileText,
                                        "Cambios",
                                        RELEASES_URL,
                                        p,
                                        cx,
                                    )),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .p_4()
                            .rounded(px(12.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .shadow(card_shadow(p.is_dark))
                            .gap_3()
                            .child(
                                h_flex()
                                    .id("ab-card-gh")
                                    .items_center()
                                    .justify_between()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_external_link(REPO_URL, cx);
                                    }))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_3()
                                            .child(
                                                div()
                                                    .size(px(36.))
                                                    .rounded(px(9.))
                                                    .bg(p.surface_elevated)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        Icon::new(IconName::Github)
                                                            .size(px(18.))
                                                            .text_color(p.text_primary),
                                                    ),
                                            )
                                            .child(
                                                v_flex()
                                                    .gap_0p5()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(p.text_primary)
                                                            .child("Repositorio de GitHub"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(p.text_muted)
                                                            .child("github.com/Patoma89/taskpulse"),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        Icon::new(IconName::ExternalLink)
                                            .size(px(14.))
                                            .text_color(p.text_muted),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .pt_2()
                                    .border_t_1()
                                    .border_color(p.border_subtle.alpha(0.65))
                                    .gap_4()
                                    .child(about_mini_link(
                                        "ab-gh-iss",
                                        IconName::CircleDot,
                                        "Incidencias",
                                        ISSUES_URL,
                                        p,
                                        cx,
                                    ))
                                    .child(about_mini_link(
                                        "ab-gh-disc",
                                        IconName::MessageSquare,
                                        "Discusiones",
                                        DISCUSSIONS_URL,
                                        p,
                                        cx,
                                    ))
                                    .child(about_mini_link(
                                        "ab-gh-tag",
                                        IconName::Tag,
                                        "Versiones",
                                        RELEASES_URL,
                                        p,
                                        cx,
                                    )),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .max_w(px(900.))
                    .gap_2p5()
                    .child(
                        div()
                            .pt_1()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Proyecto, comunidad y soporte"),
                    )
                    .child(about_row_card(
                        IconName::FileText,
                        "Información de diagnóstico",
                        "Copia la versión actual, el estado de privilegios, CPU, memoria y GPU para pegarlos en un reporte.",
                        None,
                        h_flex()
                            .child(
                                Button::new("ab-copy-diag")
                                    .small()
                                    .secondary()
                                    .icon(Icon::new(IconName::Copy))
                                    .label("Copiar información de diagnóstico")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.copy_diagnostics(cx);
                                    })),
                            ),
                        p,
                    ))
                    .child(self.about_social_row(
                        "ab-soc-discord",
                        IconName::MessageSquare,
                        "Servidor de Discord",
                        "discord.gg/patoma89",
                        DISCORD_URL,
                        "Unirse al servidor",
                        p,
                        cx,
                    ))
                    .child(self.about_social_row(
                        "ab-soc-yt",
                        IconName::Video,
                        "Canal de YouTube",
                        "youtube.com/@patoma89",
                        YOUTUBE_URL,
                        "Abrir canal",
                        p,
                        cx,
                    ))
                    .child(self.about_social_row(
                        "ab-soc-tw",
                        IconName::Tv,
                        "Canal de Twitch",
                        "twitch.tv/patoma89",
                        TWITCH_URL,
                        "Abrir canal",
                        p,
                        cx,
                    ))
                    .child(self.about_social_row(
                        "ab-soc-gh",
                        IconName::Github,
                        "Perfil de GitHub",
                        "github.com/Patoma89",
                        GITHUB_PROFILE_URL,
                        "Abrir perfil",
                        p,
                        cx,
                    ))
                    .child(about_row_card(
                        IconName::FileText,
                        "Licencia",
                        "TaskPulse se distribuye bajo la licencia MIT (100% clean-room). Libre para uso personal, embebido y comercial sin contaminación copyleft.",
                        None,
                        Button::new("ab-license")
                            .small()
                            .secondary()
                            .label("Ver licencia")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_external_link(LICENSE_URL, cx);
                            })),
                        p,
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
                                            .child(about_icon_box(IconName::Layers, p))
                                            .child(
                                                v_flex()
                                                    .gap_0p5()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(p.text_primary)
                                                            .child("Componentes de terceros"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(p.text_muted)
                                                            .child("Todas las dependencias son permisivas (MIT / Apache-2.0 / BSD), verificadas para rustyfiles."),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        Button::new("ab-third-party")
                                            .small()
                                            .secondary()
                                            .label(if self.show_third_party_notices {
                                                "Ocultar avisos"
                                            } else {
                                                "Ver avisos"
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.show_third_party_notices =
                                                    !this.show_third_party_notices;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .when(self.show_third_party_notices, |card| {
                                card.child(
                                    v_flex()
                                        .p_3()
                                        .rounded(px(8.))
                                        .bg(p.canvas_bg.alpha(0.6))
                                        .border_1()
                                        .border_color(p.border_subtle)
                                        .gap_1()
                                        .text_xs()
                                        .text_color(p.text_secondary)
                                        .child("• gpui-kit / gpui-component / gpui-pre (Apache-2.0)")
                                        .child("• windows-rs 0.62 (MIT / Apache-2.0)")
                                        .child("• sysinfo 0.37 (MIT)")
                                        .child("• serde / serde_json / anyhow / image (MIT / Apache-2.0)"),
                                )
                            }),
                    )
                    .child(about_row_card(
                        IconName::Database,
                        "Registro y configuración local",
                        "Las preferencias locales se guardan únicamente en este equipo sin telemetría externa.",
                        Some(cfg_path.clone()),
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("ab-open-cfg")
                                    .small()
                                    .secondary()
                                    .label("Abrir carpeta de registro")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Err(err) = reveal_in_explorer(&cfg_path) {
                                            this.about_feedback = Some((false, err.to_string()));
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                Button::new("ab-go-settings")
                                    .small()
                                    .ghost()
                                    .label("Ir a Configuración")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_tab(MonitorTab::Settings, cx);
                                    })),
                            ),
                        p,
                    )),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn about_social_row(
        &self,
        id: &'static str,
        icon: IconName,
        title: &'static str,
        handle_url: &'static str,
        full_url: &'static str,
        open_label: &'static str,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        about_row_card(
            icon,
            title,
            "",
            Some(handle_url.to_string()),
            h_flex()
                .gap_2()
                .child(
                    Button::new((id, 0usize))
                        .small()
                        .secondary()
                        .label("Copiar enlace")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(full_url.to_string()));
                            this.about_feedback =
                                Some((true, format!("Enlace copiado: {full_url}")));
                            cx.notify();
                        })),
                )
                .child(
                    Button::new((id, 1usize))
                        .small()
                        .primary()
                        .label(open_label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_external_link(full_url, cx);
                        })),
                ),
            p,
        )
    }
}

fn about_mini_link(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    url: &'static str,
    p: UiPalette,
    cx: &mut Context<MonitorView>,
) -> impl IntoElement {
    h_flex()
        .id(id)
        .items_center()
        .gap_1p5()
        .cursor_pointer()
        .hover(move |s| s.opacity(0.8))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_external_link(url, cx);
        }))
        .child(Icon::new(icon).size(px(12.)).text_color(p.text_muted))
        .child(
            div()
                .text_xs()
                .text_color(p.text_secondary)
                .child(label),
        )
}

fn about_icon_box(icon: IconName, p: UiPalette) -> impl IntoElement {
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

fn about_row_card(
    icon: IconName,
    title: &'static str,
    description: &'static str,
    inline_sub: Option<String>,
    control: impl IntoElement,
    p: UiPalette,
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
                .child(about_icon_box(icon, p))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_6()
                        .when(!description.is_empty(), |row| {
                            row.child(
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
                            )
                        })
                        .when(description.is_empty(), |row| {
                            row.child(
                                div()
                                    .w(px(180.))
                                    .flex_shrink_0()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(title),
                            )
                        })
                        .when_some(inline_sub, |row, sub| {
                            row.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .truncate()
                                    .child(sub),
                            )
                        }),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}
