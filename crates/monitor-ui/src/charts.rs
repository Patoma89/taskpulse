use gpui_kit::{
    Bounds, ContentMask, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled as _, canvas, fill,
    hsla, linear_color_stop, linear_gradient, point, px, size,
};

/// Renders a GPU-accelerated, 60 FPS continuously scrolling smooth cubic-Bezier area chart
/// with a glowing halo stroke, vertical gradient fill, breathing live beacon, and optional
/// interactive hover crosshair driven by the cursor inside the plot bounds.
#[allow(clippy::too_many_arguments)]
pub fn smooth_area_chart(
    samples: Vec<f32>,
    max_val: f32,
    color: Hsla,
    grid_color: Hsla,
    show_grid: bool,
    stroke_width: f32,
    scroll_phase: f32,
    interactive_hover: bool,
) -> impl IntoElement {
    let phase = scroll_phase.clamp(0.0, 1.0);

    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let w = bounds.size.width;
            let h = bounds.size.height;
            if w <= px(2.) || h <= px(2.) {
                return;
            }

            let left = bounds.origin.x;
            let top = bounds.origin.y;
            let bottom = top + h;
            let pad_top = px(4.);
            let pad_bottom = px(3.);
            let plot_h = (h - pad_top - pad_bottom).max(px(1.));

            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                if show_grid {
                    for frac in [0.25_f32, 0.50, 0.75] {
                        let y = top + pad_top + plot_h * frac;
                        let mut grid_line = PathBuilder::stroke(px(1.));
                        grid_line.move_to(point(left, y));
                        grid_line.line_to(point(left + w, y));
                        if let Ok(path) = grid_line.build() {
                            window.paint_path(path, grid_color);
                        }
                    }
                }

                let safe_max = max_val.max(1.0);
                let mut series = samples;
                if series.is_empty() {
                    series.push(0.0);
                    series.push(0.0);
                } else if series.len() == 1 {
                    series.insert(0, series[0]);
                }

                let count = series.len();
                let points: Vec<Point<Pixels>> = if count >= 3 && phase > 0.0 {
                    // 60 FPS continuous sub-pixel horizontal glide between 1-second samples.
                    let intervals = (count - 2) as f32;
                    let step_w = w / intervals;
                    let ease = 1.0 - (1.0 - phase).powi(3);
                    let prev_val = series[count - 2];
                    let curr_val = series[count - 1];
                    let interpolated_last = prev_val + (curr_val - prev_val) * ease;

                    let mut pts = Vec::with_capacity(count);
                    for (i, val) in series.iter().enumerate() {
                        let y_val = if i == count - 1 {
                            interpolated_last
                        } else {
                            *val
                        };
                        let x = if i == count - 1 {
                            left + w
                        } else {
                            left + step_w * (i as f32 - phase)
                        };
                        let y_ratio = (y_val / safe_max).clamp(0.0, 1.0);
                        let y = bottom - pad_bottom - plot_h * y_ratio;
                        pts.push(point(x, y));
                    }
                    pts
                } else {
                    series
                        .iter()
                        .enumerate()
                        .map(|(i, val)| {
                            let x_ratio = i as f32 / (count - 1) as f32;
                            let y_ratio = (*val / safe_max).clamp(0.0, 1.0);
                            let x = left + w * x_ratio;
                            let y = bottom - pad_bottom - plot_h * y_ratio;
                            point(x, y)
                        })
                        .collect()
                };

                let mut glow_stroke = PathBuilder::stroke(px(stroke_width * 3.4));
                let mut stroke = PathBuilder::stroke(px(stroke_width));
                let mut area = PathBuilder::fill();

                let first = points[0];
                glow_stroke.move_to(first);
                stroke.move_to(first);
                area.move_to(point(first.x, bottom));
                area.line_to(first);

                for pair in points.windows(2) {
                    let p0 = pair[0];
                    let p1 = pair[1];
                    let mid_x = (p0.x + p1.x) * 0.5;
                    let ctrl_a = point(mid_x, p0.y);
                    let ctrl_b = point(mid_x, p1.y);
                    glow_stroke.cubic_bezier_to(p1, ctrl_a, ctrl_b);
                    stroke.cubic_bezier_to(p1, ctrl_a, ctrl_b);
                    area.cubic_bezier_to(p1, ctrl_a, ctrl_b);
                }

                let last = *points.last().expect("points has >= 2 items");
                area.line_to(point(last.x, bottom));
                area.line_to(point(first.x, bottom));

                if let Ok(fill_path) = area.build() {
                    let gradient = linear_gradient(
                        180.0,
                        linear_color_stop(color.alpha(0.34), 0.0),
                        linear_color_stop(color.alpha(0.0), 1.0),
                    );
                    window.paint_path(fill_path, gradient);
                }

                if let Ok(glow_path) = glow_stroke.build() {
                    window.paint_path(glow_path, color.alpha(0.18));
                }

                if let Ok(stroke_path) = stroke.build() {
                    window.paint_path(stroke_path, color);
                }

                // Animated breathing live beacon at the leading right point.
                let pulse = 0.5 + 0.5 * (phase * std::f32::consts::TAU).sin();
                let dot_size = if stroke_width >= 1.8 { px(6.) } else { px(4.5) };
                let halo_scale = 1.65 + pulse * 0.55;
                let halo_size = dot_size * halo_scale;
                let halo_half = halo_size * 0.5;
                let halo_bounds = Bounds::new(
                    point(last.x - halo_half, last.y - halo_half),
                    size(halo_size, halo_size),
                );
                window.paint_quad(
                    fill(halo_bounds, color.alpha(0.16 + pulse * 0.12)).corner_radii(halo_half),
                );

                let half = dot_size * 0.5;
                let dot_bounds =
                    Bounds::new(point(last.x - half, last.y - half), size(dot_size, dot_size));
                window.paint_quad(fill(dot_bounds, color).corner_radii(half));

                let core_size = dot_size * 0.42;
                let core_half = core_size * 0.5;
                let core_bounds = Bounds::new(
                    point(last.x - core_half, last.y - core_half),
                    size(core_size, core_size),
                );
                window.paint_quad(
                    fill(core_bounds, hsla(0., 0., 1., 0.88)).corner_radii(core_half),
                );

                // Interactive hover crosshair driven directly by cursor position inside the chart.
                if interactive_hover {
                    let mouse = window.mouse_position();
                    if bounds.contains(&mouse) {
                        let rx = ((mouse.x - left) / w).clamp(0.0, 1.0);
                        let (val, _) = sample_at_ratio(&series, rx);
                        let y_ratio = (val / safe_max).clamp(0.0, 1.0);
                        let hx = left + w * rx;
                        let hy = bottom - pad_bottom - plot_h * y_ratio;

                        let mut guide = PathBuilder::stroke(px(1.));
                        guide.move_to(point(hx, top));
                        guide.line_to(point(hx, bottom));
                        if let Ok(guide_path) = guide.build() {
                            window.paint_path(guide_path, color.alpha(0.45));
                        }

                        let hover_halo = px(12.);
                        let hh = hover_halo * 0.5;
                        window.paint_quad(
                            fill(
                                Bounds::new(point(hx - hh, hy - hh), size(hover_halo, hover_halo)),
                                color.alpha(0.24),
                            )
                            .corner_radii(hh),
                        );

                        let hover_dot = px(6.5);
                        let hd = hover_dot * 0.5;
                        window.paint_quad(
                            fill(
                                Bounds::new(point(hx - hd, hy - hd), size(hover_dot, hover_dot)),
                                color,
                            )
                            .corner_radii(hd),
                        );
                    }
                }
            });
        },
    )
    .size_full()
}

/// Interpolates `(value, seconds_ago)` at normalized horizontal ratio `0.0..=1.0`.
pub fn sample_at_ratio(samples: &[f32], ratio: f32) -> (f32, usize) {
    if samples.is_empty() {
        return (0.0, 0);
    }
    if samples.len() == 1 {
        return (samples[0], 0);
    }
    let rx = ratio.clamp(0.0, 1.0);
    let max_idx = (samples.len() - 1) as f32;
    let pos = rx * max_idx;
    let idx_lo = (pos.floor() as usize).min(samples.len() - 1);
    let idx_hi = (idx_lo + 1).min(samples.len() - 1);
    let frac = pos - idx_lo as f32;
    let value = samples[idx_lo] + (samples[idx_hi] - samples[idx_lo]) * frac;
    let secs_ago = ((1.0 - rx) * max_idx).round() as usize;
    (value, secs_ago)
}

/// Scales dynamic throughput series (disk / network B/s) into `0..=100` percentages
/// and returns `(normalized_samples, peak_rate_bytes_per_sec)`.
pub fn normalize_rates(rates: &[f64], min_ceiling: f64) -> (Vec<f32>, f64) {
    let peak = rates
        .iter()
        .copied()
        .fold(min_ceiling.max(1.0), f64::max);
    let normalized = rates
        .iter()
        .map(|r| ((*r / peak) * 100.0).clamp(0.0, 100.0) as f32)
        .collect();
    (normalized, peak)
}

/// Stepped square-wave timeline chart with gridlines, gradient primary fill,
/// optional secondary right-axis overlay curve, and hover vertical crosshair.
#[allow(clippy::too_many_arguments)]
pub fn stepped_history_chart(
    primary: Vec<f32>,
    primary_max: f32,
    primary_color: Hsla,
    secondary: Option<(Vec<f32>, f32, Hsla)>,
    grid_color: Hsla,
    show_grid: bool,
    interactive_hover: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let w = bounds.size.width;
            let h = bounds.size.height;
            if w <= px(2.) || h <= px(2.) {
                return;
            }

            let left = bounds.origin.x;
            let top = bounds.origin.y;
            let bottom = top + h;
            let pad_top = px(6.);
            let pad_bottom = px(4.);
            let plot_h = (h - pad_top - pad_bottom).max(px(1.));

            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                if show_grid {
                    for frac in [0.0_f32, 0.25, 0.50, 0.75, 1.0] {
                        let y = top + pad_top + plot_h * frac;
                        let mut line = PathBuilder::stroke(px(1.));
                        line.move_to(point(left, y));
                        line.line_to(point(left + w, y));
                        if let Ok(path) = line.build() {
                            window.paint_path(path, grid_color);
                        }
                    }
                    for step in 1..8 {
                        let x = left + w * (step as f32 / 8.0);
                        let mut vline = PathBuilder::stroke(px(1.));
                        vline.move_to(point(x, top + pad_top));
                        vline.line_to(point(x, bottom - pad_bottom));
                        if let Ok(path) = vline.build() {
                            window.paint_path(path, grid_color.alpha(0.55));
                        }
                    }
                }

                let safe_max = primary_max.max(0.001);
                let mut series = primary;
                if series.is_empty() {
                    series.extend([0.0, 0.0]);
                } else if series.len() == 1 {
                    series.insert(0, series[0]);
                }

                let count = series.len();
                let mut pts = Vec::with_capacity(count);
                for (i, val) in series.iter().enumerate() {
                    let xr = i as f32 / (count - 1) as f32;
                    let yr = (*val / safe_max).clamp(0.0, 1.0);
                    pts.push(point(left + w * xr, bottom - pad_bottom - plot_h * yr));
                }

                let mut area = PathBuilder::fill();
                let mut glow = PathBuilder::stroke(px(3.2));
                let mut stroke = PathBuilder::stroke(px(1.5));

                let first = pts[0];
                area.move_to(point(first.x, bottom - pad_bottom));
                area.line_to(first);
                glow.move_to(first);
                stroke.move_to(first);

                for pair in pts.windows(2) {
                    let p0 = pair[0];
                    let p1 = pair[1];
                    let corner = point(p1.x, p0.y);
                    area.line_to(corner);
                    area.line_to(p1);
                    glow.line_to(corner);
                    glow.line_to(p1);
                    stroke.line_to(corner);
                    stroke.line_to(p1);
                }

                let last = *pts.last().expect("pts has >= 2");
                area.line_to(point(last.x, bottom - pad_bottom));
                area.line_to(point(first.x, bottom - pad_bottom));

                if let Ok(fill_path) = area.build() {
                    let gradient = linear_gradient(
                        180.0,
                        linear_color_stop(primary_color.alpha(0.28), 0.0),
                        linear_color_stop(primary_color.alpha(0.02), 1.0),
                    );
                    window.paint_path(fill_path, gradient);
                }
                if let Ok(glow_path) = glow.build() {
                    window.paint_path(glow_path, primary_color.alpha(0.14));
                }
                if let Ok(stroke_path) = stroke.build() {
                    window.paint_path(stroke_path, primary_color);
                }

                if let Some((mut sec_series, sec_max, sec_color)) = secondary {
                    if sec_series.len() == 1 {
                        sec_series.insert(0, sec_series[0]);
                    }
                    if sec_series.len() >= 2 {
                        let safe_sec_max = sec_max.max(0.001);
                        let scount = sec_series.len();
                        let mut sec_stroke = PathBuilder::stroke(px(1.35));
                        let first_sec = point(
                            left,
                            bottom
                                - pad_bottom
                                - plot_h * (sec_series[0] / safe_sec_max).clamp(0.0, 1.0),
                        );
                        sec_stroke.move_to(first_sec);
                        let mut prev_y = first_sec.y;
                        for (i, val) in sec_series.iter().enumerate().skip(1) {
                            let xr = i as f32 / (scount - 1) as f32;
                            let yr = (*val / safe_sec_max).clamp(0.0, 1.0);
                            let nx = left + w * xr;
                            let ny = bottom - pad_bottom - plot_h * yr;
                            sec_stroke.line_to(point(nx, prev_y));
                            sec_stroke.line_to(point(nx, ny));
                            prev_y = ny;
                        }
                        if let Ok(sec_path) = sec_stroke.build() {
                            window.paint_path(sec_path, sec_color.alpha(0.92));
                        }
                    }
                }

                if interactive_hover {
                    let mouse = window.mouse_position();
                    if bounds.contains(&mouse) {
                        let rx = ((mouse.x - left) / w).clamp(0.0, 1.0);
                        let idx = ((rx * (count - 1) as f32).round() as usize).min(count - 1);
                        let pt = pts[idx];

                        let mut guide = PathBuilder::stroke(px(1.));
                        guide.move_to(point(pt.x, top + pad_top));
                        guide.line_to(point(pt.x, bottom - pad_bottom));
                        if let Ok(guide_path) = guide.build() {
                            window.paint_path(guide_path, primary_color.alpha(0.45));
                        }

                        let dot = px(6.5);
                        let hd = dot * 0.5;
                        window.paint_quad(
                            fill(Bounds::new(point(pt.x - hd, pt.y - hd), size(dot, dot)), primary_color)
                                .corner_radii(hd),
                        );
                    }
                }
            });
        },
    )
    .size_full()
}

/// Compact inline sparkline used in the History minimap and "Tendencia" process cells.
pub fn mini_sparkline(samples: Vec<f32>, max_val: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let w = bounds.size.width;
            let h = bounds.size.height;
            if w <= px(2.) || h <= px(2.) {
                return;
            }

            let left = bounds.origin.x;
            let top = bounds.origin.y;
            let bottom = top + h;
            let pad = px(1.5);
            let plot_h = (h - pad * 2.0).max(px(1.));
            let safe_max = max_val.max(0.001);

            let mut series = samples;
            if series.is_empty() {
                series.extend([0.0, 0.0]);
            } else if series.len() == 1 {
                series.insert(0, series[0]);
            }
            let count = series.len();

            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let mut stroke = PathBuilder::stroke(px(1.2));
                let mut area = PathBuilder::fill();

                for (i, val) in series.iter().enumerate() {
                    let xr = i as f32 / (count - 1) as f32;
                    let yr = (*val / safe_max).clamp(0.0, 1.0);
                    let pt = point(left + w * xr, bottom - pad - plot_h * yr);
                    if i == 0 {
                        area.move_to(point(pt.x, bottom - pad));
                        area.line_to(pt);
                        stroke.move_to(pt);
                    } else {
                        area.line_to(pt);
                        stroke.line_to(pt);
                    }
                }

                area.line_to(point(left + w, bottom - pad));
                area.line_to(point(left, bottom - pad));

                if let Ok(fill_path) = area.build() {
                    let gradient = linear_gradient(
                        180.0,
                        linear_color_stop(color.alpha(0.24), 0.0),
                        linear_color_stop(color.alpha(0.02), 1.0),
                    );
                    window.paint_path(fill_path, gradient);
                }
                if let Ok(stroke_path) = stroke.build() {
                    window.paint_path(stroke_path, color);
                }
            });
        },
    )
    .size_full()
}
