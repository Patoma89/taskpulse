use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MonitorView;
use crate::palette::{UiPalette, card_shadow, tabular_nums};

impl MonitorView {
    pub(crate) fn render_file_locks(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        div()
                            .size(px(34.))
                            .rounded(px(8.))
                            .bg(p.disk.alpha(0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(IconName::Lock)
                                    .size(px(16.))
                                    .text_color(p.disk),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_primary)
                                    .child("Archivos en uso"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child("Consulta nativa mediante Windows Restart Manager — lista para el menú contextual de RustyFiles."),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .p_3()
                    .rounded(px(10.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .shadow(card_shadow(p.is_dark))
                    .gap_2p5()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&self.file_lock_input)))
                    .child(
                        Button::new("btn-scan-locks")
                            .primary()
                            .cursor_pointer()
                            .icon(Icon::new(IconName::FileSearch))
                            .label("Analizar bloqueos")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.scan_file_locks(cx);
                            })),
                    ),
            )
            .when_some(self.file_lock_status.as_ref(), |this, (ok, msg)| {
                let color = if *ok { p.cpu } else { p.danger };
                this.child(
                    div()
                        .px_3()
                        .py_2()
                        .rounded(px(8.))
                        .bg(color.alpha(0.10))
                        .border_1()
                        .border_color(color.alpha(0.32))
                        .text_xs()
                        .text_color(color)
                        .child(msg.clone()),
                )
            })
            .child(
                v_flex()
                    .flex_1()
                    .gap_2()
                    .when(self.file_lockers.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .p_8()
                                .rounded(px(10.))
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border_subtle)
                                .shadow(card_shadow(p.is_dark))
                                .items_center()
                                .justify_center()
                                .gap_2()
                                .child(
                                    div()
                                        .size(px(40.))
                                        .rounded(px(10.))
                                        .bg(p.surface_elevated)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::new(IconName::FileSearch)
                                                .size(px(18.))
                                                .text_color(p.text_muted),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child("Sin bloqueos detectados"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(p.text_muted)
                                        .child("Pega la ruta completa de un archivo abierto por otro programa y pulsa \"Analizar bloqueos\"."),
                                ),
                        )
                    })
                    .children(self.file_lockers.iter().map(|locker| {
                        let pid = locker.pid;
                        h_flex()
                            .p_3()
                            .rounded(px(10.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .shadow(card_shadow(p.is_dark))
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                h_flex()
                                    .gap_3()
                                    .items_center()
                                    .child(
                                        div()
                                            .size(px(32.))
                                            .rounded(px(8.))
                                            .bg(p.warning.alpha(0.14))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(IconName::Lock)
                                                    .size(px(15.))
                                                    .text_color(p.warning),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .gap_0p5()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .font_features(tabular_nums())
                                                    .text_color(p.text_primary)
                                                    .child(format!("{} (PID {})", locker.app_name, pid)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(p.text_muted)
                                                    .child(match &locker.service_name {
                                                        Some(svc) => {
                                                            format!("{} · Servicio: {svc}", locker.app_type)
                                                        }
                                                        None => locker.app_type.clone(),
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new(("btn-kill-locker", pid))
                                    .small()
                                    .danger()
                                    .cursor_pointer()
                                    .icon(Icon::new(IconName::OctagonX))
                                    .label("Finalizar proceso")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.request_terminate_pid(pid, true, cx);
                                    })),
                            )
                    })),
            )
    }
}
