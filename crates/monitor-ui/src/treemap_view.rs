use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::format::{format_bytes, format_percent};

use crate::palette::{UiPalette, process_avatar_hue, tabular_nums};
use crate::{MonitorView, ProcessRow};

#[derive(Clone)]
pub(crate) struct TreemapItem {
    pub label: String,
    pub value: f32,
    pub primary_pid: u32,
    pub proc_count: usize,
    pub is_other: bool,
}

#[derive(Clone)]
pub(crate) struct TreemapRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub item: TreemapItem,
}

/// Clean-room binary-split squarified-style treemap layout returning normalized `[0.0, 1.0]` rects.
pub(crate) fn layout_treemap(mut items: Vec<TreemapItem>) -> Vec<TreemapRect> {
    items.retain(|i| i.value > 0.0);
    if items.is_empty() {
        return Vec::new();
    }
    items.sort_by(|a, b| b.value.total_cmp(&a.value));

    let total: f32 = items.iter().map(|i| i.value).sum();
    if total <= 0.0 {
        return Vec::new();
    }

    // Group tiny blocks (< 1.8% of total) into a single "Otros" tile.
    let mut main = Vec::new();
    let mut other_val = 0.0_f32;
    let mut other_count = 0usize;
    let mut other_pid = 0u32;
    for item in items {
        if item.value / total < 0.018 && main.len() >= 4 {
            other_val += item.value;
            other_count += item.proc_count;
            if other_pid == 0 {
                other_pid = item.primary_pid;
            }
        } else {
            main.push(item);
        }
    }
    if other_val > 0.0 {
        main.push(TreemapItem {
            label: "Otros".to_string(),
            value: other_val,
            primary_pid: other_pid,
            proc_count: other_count,
            is_other: true,
        });
    }

    let mut out = Vec::with_capacity(main.len());
    split_rects(&main, 0.0, 0.0, 1.0, 1.0, &mut out);
    out
}

fn split_rects(
    slice: &[TreemapItem],
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    out: &mut Vec<TreemapRect>,
) {
    if slice.is_empty() || w <= 0.001 || h <= 0.001 {
        return;
    }
    if slice.len() == 1 {
        out.push(TreemapRect {
            x,
            y,
            w,
            h,
            item: slice[0].clone(),
        });
        return;
    }
    let total: f32 = slice.iter().map(|i| i.value).sum();
    if total <= 0.0 {
        return;
    }
    let half = total * 0.5;
    let mut acc = 0.0_f32;
    let mut split_ix = 1usize;
    for (idx, item) in slice.iter().enumerate() {
        acc += item.value;
        split_ix = idx + 1;
        if acc >= half {
            break;
        }
    }
    split_ix = split_ix.clamp(1, slice.len() - 1);
    let first_sum: f32 = slice[..split_ix].iter().map(|i| i.value).sum();
    let ratio = (first_sum / total).clamp(0.05, 0.95);

    if w >= h {
        let w1 = w * ratio;
        split_rects(&slice[..split_ix], x, y, w1, h, out);
        split_rects(&slice[split_ix..], x + w1, y, w - w1, h, out);
    } else {
        let h1 = h * ratio;
        split_rects(&slice[..split_ix], x, y, w, h1, out);
        split_rects(&slice[split_ix..], x, y + h1, w, h - h1, out);
    }
}

impl MonitorView {
    fn collect_treemap_items(&self, for_memory: bool) -> Vec<TreemapItem> {
        let mut items = Vec::new();
        for row in &self.display_rows {
            match row {
                ProcessRow::GroupHeader {
                    name,
                    count,
                    total_cpu,
                    total_mem,
                    primary_pid,
                    ..
                } => {
                    let val = if for_memory {
                        *total_mem as f32
                    } else {
                        (*total_cpu).max(0.0)
                    };
                    if val > 0.0 {
                        items.push(TreemapItem {
                            label: name.clone(),
                            value: val,
                            primary_pid: *primary_pid,
                            proc_count: *count,
                            is_other: false,
                        });
                    }
                }
                ProcessRow::SingleProcess(proc_entry) => {
                    let val = if for_memory {
                        proc_entry.memory_bytes as f32
                    } else {
                        proc_entry.cpu_percent.max(0.0)
                    };
                    if val > 0.0 {
                        items.push(TreemapItem {
                            label: proc_entry.label().to_string(),
                            value: val,
                            primary_pid: proc_entry.pid,
                            proc_count: 1,
                            is_other: false,
                        });
                    }
                }
                _ => {}
            }
        }
        items
    }

    #[inline(never)]
    pub(crate) fn render_process_distribution(
        &self,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mode = self.settings.treemap_mode.as_str();
        let hover_text = self.treemap_hover_summary.clone();

        let body: AnyElement = match mode {
            "side_by_side" => h_flex()
                .flex_1()
                .w_full()
                .min_h_0()
                .gap_2p5()
                .child(self.render_treemap_panel("CPU", false, p, cx))
                .child(self.render_treemap_panel("Memoria", true, p, cx))
                .into_any_element(),
            "stacked" => v_flex()
                .flex_1()
                .w_full()
                .min_h_0()
                .gap_2p5()
                .child(self.render_treemap_panel("CPU", false, p, cx))
                .child(self.render_treemap_panel("Memoria", true, p, cx))
                .into_any_element(),
            "memory" => self.render_treemap_panel("Memoria", true, p, cx),
            _ => self.render_treemap_panel("CPU", false, p, cx),
        };

        v_flex()
            .size_full()
            .p_3()
            .gap_2p5()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .p(px(2.))
                            .rounded(px(7.))
                            .bg(p.card_bg)
                            .border_1()
                            .border_color(p.card_border)
                            .gap(px(2.))
                            .children(
                                [
                                    ("cpu", "CPU"),
                                    ("memory", "Memoria"),
                                    ("side_by_side", "Lado a lado"),
                                    ("stacked", "Apilados"),
                                ]
                                .into_iter()
                                .enumerate()
                                .map(|(ix, (key, label))| {
                                    let active = mode == key;
                                    div()
                                        .id(("tm-mode", ix))
                                        .px_2p5()
                                        .py_1()
                                        .rounded(px(5.))
                                        .bg(if active {
                                            p.accent.alpha(0.18)
                                        } else {
                                            transparent_black()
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
                                            p.accent
                                        } else {
                                            p.text_secondary
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let k = key.to_string();
                                            this.update_setting(cx, move |st| {
                                                st.treemap_mode = k;
                                            });
                                        }))
                                        .child(label)
                                }),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_features(tabular_nums())
                            .text_color(p.text_secondary)
                            .truncate()
                            .child(hover_text.unwrap_or_else(|| {
                                "Pasa el puntero sobre un bloque o haz clic para inspeccionarlo."
                                    .to_string()
                            })),
                    ),
            )
            .child(body)
            .into_any_element()
    }

    #[inline(never)]
    fn render_treemap_panel(
        &self,
        title: &'static str,
        for_memory: bool,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let items = self.collect_treemap_items(for_memory);
        let rects = layout_treemap(items);
        let selected_pid = self.selected_pid;
        let accent = if for_memory { p.memory } else { p.cpu };

        v_flex()
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h(px(160.))
            .rounded(px(10.))
            .bg(p.plot_bg)
            .border_1()
            .border_color(p.plot_border)
            .overflow_hidden()
            .child(
                h_flex()
                    .w_full()
                    .h(px(26.))
                    .px_3()
                    .flex_shrink_0()
                    .bg(p.card_bg)
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .items_center()
                    .gap_1p5()
                    .child(div().size(px(6.)).rounded_full().bg(accent))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(format!("Distribución de {title}")),
                    ),
            )
            .child(if rects.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(IconName::Activity).size(px(13.)))
                            .child("Sin consumo activo para graficar."),
                    )
                    .into_any_element()
            } else {
                div()
                    .relative()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_hidden()
                    .children(rects.into_iter().enumerate().map(|(ix, r)| {
                        let hue = if r.item.is_other {
                            220.0 / 360.0
                        } else {
                            process_avatar_hue(&r.item.label)
                        };
                        let bg = if r.item.is_other {
                            p.surface_elevated.alpha(0.70)
                        } else if p.is_dark {
                            hsla(hue, 0.45, 0.30, 0.72)
                        } else {
                            hsla(hue, 0.55, 0.78, 0.85)
                        };
                        let border = if selected_pid == Some(r.item.primary_pid) && !r.item.is_other
                        {
                            p.accent
                        } else {
                            p.border_strong
                        };
                        let val_label = if for_memory {
                            format_bytes(r.item.value as u64)
                        } else {
                            format_percent(r.item.value)
                        };
                        let show_label = r.w >= 0.08 && r.h >= 0.09;
                        let show_val = r.w >= 0.09 && r.h >= 0.14;
                        let hover_str = format!(
                            "{} · {} · {} proceso(s)",
                            r.item.label, val_label, r.item.proc_count
                        );
                        let pid = r.item.primary_pid;
                        let is_other = r.item.is_other;

                        div()
                            .id((
                                if for_memory { "tm-m" } else { "tm-c" },
                                ix,
                            ))
                            .absolute()
                            .left(relative(r.x))
                            .top(relative(r.y))
                            .w(relative(r.w))
                            .h(relative(r.h))
                            .p(px(1.5))
                            .child(
                                v_flex()
                                    .id((
                                        if for_memory { "tm-mi" } else { "tm-ci" },
                                        ix,
                                    ))
                                    .size_full()
                                    .p_2()
                                    .rounded(px(6.))
                                    .bg(bg)
                                    .border_1()
                                    .border_color(border)
                                    .overflow_hidden()
                                    .justify_between()
                                    .when(!is_other, |el| {
                                        el.cursor_pointer()
                                            .hover(move |s| s.border_color(p.text_primary))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.select_process(pid, cx);
                                            }))
                                    })
                                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                        if *hovered {
                                            this.treemap_hover_summary = Some(hover_str.clone());
                                            cx.notify();
                                        }
                                    }))
                                    .when(show_label, |el| {
                                        el.child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.text_primary)
                                                .truncate()
                                                .whitespace_nowrap()
                                                .child(r.item.label),
                                        )
                                    })
                                    .when(show_val, |el| {
                                        el.child(
                                            div()
                                                .text_size(px(11.))
                                                .font_features(tabular_nums())
                                                .text_color(p.text_secondary)
                                                .truncate()
                                                .whitespace_nowrap()
                                                .child(val_label),
                                        )
                                    }),
                            )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }
}
