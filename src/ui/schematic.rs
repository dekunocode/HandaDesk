//! Live vector schematic preview canvas (GPUI 0.3.0 `canvas` + `PathBuilder` + `TextRun`).
//! Renders real-time circuit topologies with current component values and computed outputs.

use gpui::{
    App, Bounds, Hsla, PathBuilder, Pixels, SharedString, TextRun, Window, canvas, fill, point,
    prelude::*, px, size,
};

use crate::calc::circuits::{
    DividerResult, FilterResult, FilterTopology, LedResult, OpAmpResult, OpAmpTopology, PcbLayer,
    SaturationState, TraceWidthResult,
};
use crate::calc::e_series::{ESeriesCandidate, MatchTopology};
use crate::calc::si::format_si;
use crate::ui::theme::Theme;

#[derive(Debug, Clone)]
pub enum SchematicModel {
    Divider(DividerResult),
    Led(LedResult),
    Filter(FilterResult),
    PcbTrace(TraceWidthResult),
    OpAmp(OpAmpResult),
    ESeries {
        target_label: String,
        candidate: Option<ESeriesCandidate>,
    },
    Error(String),
}

pub fn render_schematic_canvas(model: SchematicModel, theme: Theme) -> impl IntoElement {
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _, window, cx| {
            paint_schematic(bounds, &model, theme, window, cx);
        },
    )
    .size_full()
}

fn paint_schematic(
    bounds: Bounds<Pixels>,
    model: &SchematicModel,
    t: Theme,
    window: &mut Window,
    cx: &mut App,
) {
    let bx = f32::from(bounds.origin.x);
    let by = f32::from(bounds.origin.y);
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    if bw < 60.0 || bh < 60.0 {
        return;
    }

    // Background + subtle engineering blueprint grid
    window.paint_quad(fill(bounds, t.schematic_bg));
    let step = 20.0_f32;
    let mut gx = bx + step;
    while gx < bx + bw {
        window.paint_quad(fill(
            Bounds::new(point(px(gx.round()), px(by)), size(px(1.0), px(bh))),
            t.schematic_grid,
        ));
        gx += step;
    }
    let mut gy = by + step;
    while gy < by + bh {
        window.paint_quad(fill(
            Bounds::new(point(px(bx), px(gy.round())), size(px(bw), px(1.0))),
            t.schematic_grid,
        ));
        gy += step;
    }

    let mut mono = window.text_style().font();
    mono.family = "Consolas".into();
    let cx_mid = bx + bw * 0.5;
    let cy_mid = by + bh * 0.5;

    match model {
        SchematicModel::Divider(d) => paint_divider(bx, by, bw, bh, d, t, &mono, window, cx),
        SchematicModel::Led(l) => paint_led(bx, by, bw, bh, l, t, &mono, window, cx),
        SchematicModel::Filter(f) => paint_filter(bx, by, bw, bh, f, t, &mono, window, cx),
        SchematicModel::PcbTrace(tr) => paint_pcb_trace(bx, by, bw, bh, tr, t, &mono, window, cx),
        SchematicModel::OpAmp(op) => paint_opamp(bx, by, bw, bh, op, t, &mono, window, cx),
        SchematicModel::ESeries {
            target_label,
            candidate,
        } => paint_eseries(bx, by, bw, bh, target_label, *candidate, t, &mono, window, cx),
        SchematicModel::Error(msg) => {
            draw_text_centered(
                msg,
                cx_mid,
                cy_mid,
                12.0,
                t.warning,
                &mono,
                window,
                cx,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Vector Drawing Primitives
// ---------------------------------------------------------------------------

fn draw_line(x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Hsla, window: &mut Window) {
    let mut pb = PathBuilder::stroke(px(width));
    pb.move_to(point(px(x1), px(y1)));
    pb.line_to(point(px(x2), px(y2)));
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rect_outline(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    stroke: f32,
    color: Hsla,
    fill_color: Option<Hsla>,
    window: &mut Window,
) {
    if let Some(fc) = fill_color {
        window.paint_quad(fill(
            Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
            fc,
        ));
    }
    let mut pb = PathBuilder::stroke(px(stroke));
    pb.move_to(point(px(x), px(y)));
    pb.line_to(point(px(x + w), px(y)));
    pb.line_to(point(px(x + w), px(y + h)));
    pb.line_to(point(px(x), px(y + h)));
    pb.line_to(point(px(x), px(y)));
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

fn draw_dot(cx: f32, cy: f32, r: f32, color: Hsla, window: &mut Window) {
    window.paint_quad(fill(
        Bounds::new(point(px(cx - r), px(cy - r)), size(px(r * 2.0), px(r * 2.0))),
        color,
    ));
}

fn draw_gnd(x: f32, y: f32, color: Hsla, window: &mut Window) {
    draw_line(x, y, x, y + 10.0, 2.0, color, window);
    draw_line(x - 14.0, y + 10.0, x + 14.0, y + 10.0, 2.0, color, window);
    draw_line(x - 9.0, y + 15.0, x + 9.0, y + 15.0, 2.0, color, window);
    draw_line(x - 4.0, y + 20.0, x + 4.0, y + 20.0, 2.0, color, window);
}

fn draw_resistor_v(x: f32, y1: f32, y2: f32, color: Hsla, fill_bg: Hsla, window: &mut Window) {
    let h = (y2 - y1).abs();
    let mid = (y1 + y2) * 0.5;
    let body_h = (h * 0.62).clamp(26.0, 56.0);
    let body_w = 18.0;
    let top = mid - body_h * 0.5;
    let bot = mid + body_h * 0.5;
    draw_line(x, y1, x, top, 2.0, color, window);
    draw_line(x, bot, x, y2, 2.0, color, window);
    draw_rect_outline(
        x - body_w * 0.5,
        top,
        body_w,
        body_h,
        2.0,
        color,
        Some(fill_bg),
        window,
    );
}

fn draw_resistor_h(x1: f32, x2: f32, y: f32, color: Hsla, fill_bg: Hsla, window: &mut Window) {
    let w = (x2 - x1).abs();
    let mid = (x1 + x2) * 0.5;
    let body_w = (w * 0.62).clamp(32.0, 64.0);
    let body_h = 18.0;
    let left = mid - body_w * 0.5;
    let right = mid + body_w * 0.5;
    draw_line(x1, y, left, y, 2.0, color, window);
    draw_line(right, y, x2, y, 2.0, color, window);
    draw_rect_outline(
        left,
        y - body_h * 0.5,
        body_w,
        body_h,
        2.0,
        color,
        Some(fill_bg),
        window,
    );
}

fn draw_capacitor_v(x: f32, y1: f32, y2: f32, color: Hsla, window: &mut Window) {
    let mid = (y1 + y2) * 0.5;
    let gap = 4.5;
    draw_line(x, y1, x, mid - gap, 2.0, color, window);
    draw_line(x - 14.0, mid - gap, x + 14.0, mid - gap, 2.5, color, window);
    draw_line(x - 14.0, mid + gap, x + 14.0, mid + gap, 2.5, color, window);
    draw_line(x, mid + gap, x, y2, 2.0, color, window);
}

fn draw_capacitor_h(x1: f32, x2: f32, y: f32, color: Hsla, window: &mut Window) {
    let mid = (x1 + x2) * 0.5;
    let gap = 4.5;
    draw_line(x1, y, mid - gap, y, 2.0, color, window);
    draw_line(mid - gap, y - 14.0, mid - gap, y + 14.0, 2.5, color, window);
    draw_line(mid + gap, y - 14.0, mid + gap, y + 14.0, 2.5, color, window);
    draw_line(mid + gap, y, x2, y, 2.0, color, window);
}

fn draw_inductor_h(x1: f32, x2: f32, y: f32, color: Hsla, window: &mut Window) {
    let mid = (x1 + x2) * 0.5;
    let coils = 4;
    let coil_w = 13.0;
    let total = coil_w * coils as f32;
    let left = mid - total * 0.5;
    let right = mid + total * 0.5;
    draw_line(x1, y, left, y, 2.0, color, window);
    draw_line(right, y, x2, y, 2.0, color, window);

    let mut pb = PathBuilder::stroke(px(2.0));
    pb.move_to(point(px(left), px(y)));
    for i in 0..coils {
        let sx = left + i as f32 * coil_w;
        // Approximate semicircular arch with 5 line segments
        for s in 1..=6 {
            let theta = std::f32::consts::PI * (s as f32 / 6.0);
            let px_x = sx + coil_w * 0.5 - (coil_w * 0.5) * theta.cos();
            let px_y = y - (coil_w * 0.55) * theta.sin();
            pb.line_to(point(px(px_x), px(px_y)));
        }
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    text: &str,
    x: f32,
    y: f32,
    font_size: f32,
    color: Hsla,
    font: &gpui::Font,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() {
        return;
    }
    let owned = text.to_string();
    let run = TextRun {
        len: owned.len(),
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window
        .text_system()
        .shape_line(SharedString::from(owned), px(font_size), &[run], None);
    let _ = shaped.paint(
        point(px(x), px(y)),
        px(font_size + 3.0),
        gpui::TextAlign::Left,
        None,
        window,
        cx,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_text_centered(
    text: &str,
    cx_pos: f32,
    y: f32,
    font_size: f32,
    color: Hsla,
    font: &gpui::Font,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() {
        return;
    }
    let owned = text.to_string();
    let run = TextRun {
        len: owned.len(),
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window
        .text_system()
        .shape_line(SharedString::from(owned), px(font_size), &[run], None);
    let w = f32::from(shaped.width);
    let _ = shaped.paint(
        point(px(cx_pos - w * 0.5), px(y)),
        px(font_size + 3.0),
        gpui::TextAlign::Left,
        None,
        window,
        cx,
    );
}

// ---------------------------------------------------------------------------
// Tool 1A: Voltage Divider Schematic
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn paint_divider(
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    d: &DividerResult,
    t: Theme,
    font: &gpui::Font,
    window: &mut Window,
    cx: &mut App,
) {
    let x_col = bx + bw * 0.42;
    let y_top = by + 34.0;
    let y_mid = by + bh * 0.50;
    let y_bot = by + bh - 44.0;

    // Vin input stub + dot
    draw_line(x_col - 48.0, y_top, x_col, y_top, 2.0, t.wire, window);
    draw_dot(x_col - 48.0, y_top, 3.5, t.accent, window);
    draw_text(
        &format!("Vin = {}", format_si(d.vin, "V")),
        (x_col - 135.0).max(bx + 10.0),
        y_top - 18.0,
        11.5,
        t.accent,
        font,
        window,
        cx,
    );

    // R1 & R2
    draw_resistor_v(x_col, y_top, y_mid, t.wire, t.card_bg, window);
    draw_resistor_v(x_col, y_mid, y_bot, t.wire, t.card_bg, window);
    draw_gnd(x_col, y_bot, t.text_muted, window);

    // Vout tap
    let x_out = x_col + 82.0;
    draw_line(x_col, y_mid, x_out, y_mid, 2.0, t.success, window);
    draw_dot(x_col, y_mid, 3.5, t.success, window);
    draw_dot(x_out, y_mid, 3.5, t.success, window);

    // Labels
    draw_text(
        &format!("R1 = {}", format_si(d.r1, "Ω")),
        x_col + 18.0,
        (y_top + y_mid) * 0.5 - 14.0,
        11.5,
        t.text_primary,
        font,
        window,
        cx,
    );
    draw_text(
        &format!("P1 = {}", format_si(d.p_r1_w, "W")),
        x_col + 18.0,
        (y_top + y_mid) * 0.5 + 1.0,
        10.5,
        t.text_muted,
        font,
        window,
        cx,
    );

    draw_text(
        &format!("R2 = {}", format_si(d.r2, "Ω")),
        x_col + 18.0,
        (y_mid + y_bot) * 0.5 - 12.0,
        11.5,
        t.text_primary,
        font,
        window,
        cx,
    );
    draw_text(
        &format!("P2 = {}", format_si(d.p_r2_w, "W")),
        x_col + 18.0,
        (y_mid + y_bot) * 0.5 + 3.0,
        10.5,
        t.text_muted,
        font,
        window,
        cx,
    );

    draw_text(
        &format!("Vout = {}", format_si(d.vout, "V")),
        x_out + 8.0,
        y_mid - 14.0,
        12.5,
        t.success,
        font,
        window,
        cx,
    );
    draw_text(
        &format!("I = {}", format_si(d.current_a, "A")),
        x_out + 8.0,
        y_mid + 3.0,
        10.5,
        t.warning,
        font,
        window,
        cx,
    );
}

// ---------------------------------------------------------------------------
// Tool 1B: LED Current-Limiting Resistor Schematic
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn paint_led(
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    l: &LedResult,
    t: Theme,
    font: &gpui::Font,
    window: &mut Window,
    cx: &mut App,
) {
    let y = by + bh * 0.48;
    let x_vs = bx + 38.0;
    let x_r_end = bx + bw * 0.47;
    let x_led_mid = bx + bw * 0.67;
    let x_gnd = bx + bw - 48.0;

    // Vs dot + resistor
    draw_dot(x_vs, y, 3.5, t.accent, window);
    draw_text(
        &format!("Vs {}", format_si(l.vs, "V")),
        x_vs - 14.0,
        y - 26.0,
        11.5,
        t.accent,
        font,
        window,
        cx,
    );
    draw_resistor_h(x_vs, x_r_end, y, t.wire, t.card_bg, window);
    draw_text_centered(
        &format!("R = {}", format_si(l.resistance_ohm, "Ω")),
        (x_vs + x_r_end) * 0.5,
        y - 30.0,
        11.5,
        t.text_primary,
        font,
        window,
        cx,
    );
    draw_text_centered(
        &format!("E24: {}", format_si(l.e24_resistor_ohm, "Ω")),
        (x_vs + x_r_end) * 0.5,
        y + 18.0,
        10.5,
        t.success,
        font,
        window,
        cx,
    );

    // Wire to LED symbol
    let tri_l = x_led_mid - 14.0;
    let tri_r = x_led_mid + 12.0;
    draw_line(x_r_end, y, tri_l, y, 2.0, t.wire, window);

    // LED diode triangle + cathode bar
    let mut pb = PathBuilder::stroke(px(2.0));
    pb.move_to(point(px(tri_l), px(y - 13.0)));
    pb.line_to(point(px(tri_r), px(y)));
    pb.line_to(point(px(tri_l), px(y + 13.0)));
    pb.line_to(point(px(tri_l), px(y - 13.0)));
    if let Ok(path) = pb.build() {
        window.paint_path(path, t.success);
    }
    draw_line(tri_r, y - 13.0, tri_r, y + 13.0, 2.4, t.success, window);

    // Light emission rays
    draw_line(x_led_mid - 2.0, y - 18.0, x_led_mid + 8.0, y - 28.0, 1.5, t.warning, window);
    draw_line(x_led_mid + 8.0, y - 15.0, x_led_mid + 18.0, y - 25.0, 1.5, t.warning, window);

    let led_lbl = if l.led_count > 1 {
        format!("{}× LED (Vf={:.2}V)", l.led_count, l.vf_total)
    } else {
        format!("LED (Vf={:.2}V)", l.vf_total)
    };
    draw_text_centered(&led_lbl, x_led_mid, y + 20.0, 11.0, t.success, font, window, cx);

    // Wire down to GND
    draw_line(tri_r, y, x_gnd, y, 2.0, t.wire, window);
    draw_line(x_gnd, y, x_gnd, y + 26.0, 2.0, t.wire, window);
    draw_gnd(x_gnd, y + 26.0, t.text_muted, window);

    // Current & power badge at bottom
    draw_text_centered(
        &format!(
            "If = {}   Pr = {}   ({})",
            format_si(l.current_a, "A"),
            format_si(l.p_resistor_w, "W"),
            l.advice.label
        ),
        bx + bw * 0.5,
        by + bh - 24.0,
        10.5,
        t.text_secondary,
        font,
        window,
        cx,
    );
}

// ---------------------------------------------------------------------------
// Tool 2: RC / LC Filter & Resonance Schematic
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn paint_filter(
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    f: &FilterResult,
    t: Theme,
    font: &gpui::Font,
    window: &mut Window,
    cx: &mut App,
) {
    let y_top = by + bh * 0.36;
    let y_bot = by + bh - 46.0;
    let x_in = bx + 44.0;
    let x_node = bx + bw * 0.58;
    let x_out = bx + bw - 54.0;

    draw_dot(x_in, y_top, 3.5, t.accent, window);
    draw_text("Vin", x_in - 10.0, y_top - 22.0, 11.0, t.accent, font, window, cx);

    match f.topology {
        FilterTopology::RcLowPass => {
            draw_resistor_h(x_in, x_node, y_top, t.wire, t.card_bg, window);
            draw_capacitor_v(x_node, y_top, y_bot, t.wire, window);
            draw_text_centered(
                &format!("R = {}", format_si(f.comp_a, "Ω")),
                (x_in + x_node) * 0.5,
                y_top - 30.0,
                11.5,
                t.text_primary,
                font,
                window,
                cx,
            );
            draw_text(
                &format!("C = {}", format_si(f.comp_b, "F")),
                x_node + 18.0,
                (y_top + y_bot) * 0.5 - 6.0,
                11.5,
                t.text_primary,
                font,
                window,
                cx,
            );
        }
        FilterTopology::RcHighPass => {
            draw_capacitor_h(x_in, x_node, y_top, t.wire, window);
            draw_resistor_v(x_node, y_top, y_bot, t.wire, t.card_bg, window);
            draw_text_centered(
                &format!("C = {}", format_si(f.comp_b, "F")),
                (x_in + x_node) * 0.5,
                y_top - 32.0,
                11.5,
                t.text_primary,
                font,
                window,
                cx,
            );
            draw_text(
                &format!("R = {}", format_si(f.comp_a, "Ω")),
                x_node + 18.0,
                (y_top + y_bot) * 0.5 - 6.0,
                11.5,
                t.text_primary,
                font,
                window,
                cx,
            );
        }
        FilterTopology::LcResonance => {
            draw_inductor_h(x_in, x_node, y_top, t.copper, window);
            draw_capacitor_v(x_node, y_top, y_bot, t.wire, window);
            draw_text_centered(
                &format!("L = {}", format_si(f.comp_a, "H")),
                (x_in + x_node) * 0.5,
                y_top - 30.0,
                11.5,
                t.copper,
                font,
                window,
                cx,
            );
            draw_text(
                &format!("C = {}", format_si(f.comp_b, "F")),
                x_node + 18.0,
                (y_top + y_bot) * 0.5 - 6.0,
                11.5,
                t.text_primary,
                font,
                window,
                cx,
            );
        }
    }

    draw_line(x_node, y_top, x_out, y_top, 2.0, t.success, window);
    draw_dot(x_node, y_top, 3.5, t.success, window);
    draw_dot(x_out, y_top, 3.5, t.success, window);
    draw_text("Vout", x_out - 12.0, y_top - 22.0, 11.0, t.success, font, window, cx);
    draw_gnd(x_node, y_bot, t.text_muted, window);

    // Summary footer inside schematic
    let footer = match f.topology {
        FilterTopology::RcLowPass | FilterTopology::RcHighPass => format!(
            "fc (-3dB) = {}   τ = {}",
            format_si(f.freq_hz, "Hz"),
            format_si(f.tau_s.unwrap_or(0.0), "s")
        ),
        FilterTopology::LcResonance => format!(
            "f0 = {}   Z0 = {}",
            format_si(f.freq_hz, "Hz"),
            format_si(f.z0_ohm.unwrap_or(0.0), "Ω")
        ),
    };
    draw_text_centered(&footer, bx + bw * 0.5, by + 12.0, 11.5, t.accent, font, window, cx);
}

// ---------------------------------------------------------------------------
// Tool 3: PCB Trace Cross-Section & Top View Schematic
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn paint_pcb_trace(
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    tr: &TraceWidthResult,
    t: Theme,
    font: &gpui::Font,
    window: &mut Window,
    cx: &mut App,
) {
    let sub_w = (bw * 0.68).clamp(160.0, 340.0);
    let sub_h = 62.0;
    let sub_x = bx + (bw - sub_w) * 0.5;
    let sub_y = by + bh * 0.44;

    // FR-4 PCB Substrate block
    draw_rect_outline(
        sub_x,
        sub_y,
        sub_w,
        sub_h,
        1.8,
        t.success,
        Some(t.pcb_green),
        window,
    );
    draw_text_centered(
        "FR-4 Substrate",
        sub_x + sub_w * 0.5,
        sub_y + sub_h - 18.0,
        10.5,
        t.text_secondary,
        font,
        window,
        cx,
    );

    // Visual trace width proportional (clamped so it always looks legible)
    let cu_w = (tr.width_mm as f32 * 45.0).clamp(38.0, sub_w * 0.72);
    let cu_h = (tr.copper_oz as f32 * 10.0).clamp(10.0, 24.0);
    let cu_x = sub_x + (sub_w - cu_w) * 0.5;
    let cu_y = match tr.layer {
        PcbLayer::External => sub_y - cu_h,
        PcbLayer::Internal => sub_y + (sub_h - cu_h) * 0.42,
    };

    draw_rect_outline(
        cu_x,
        cu_y,
        cu_w,
        cu_h,
        1.5,
        t.warning,
        Some(t.copper),
        window,
    );

    // Dimension line above copper trace
    let dim_y = cu_y - 16.0;
    draw_line(cu_x, dim_y, cu_x + cu_w, dim_y, 1.5, t.accent, window);
    draw_line(cu_x, dim_y - 5.0, cu_x, dim_y + 5.0, 1.5, t.accent, window);
    draw_line(cu_x + cu_w, dim_y - 5.0, cu_x + cu_w, dim_y + 5.0, 1.5, t.accent, window);
    draw_text_centered(
        &format!("W = {:.3} mm ({:.1} mil)", tr.width_mm, tr.width_mil),
        bx + bw * 0.5,
        dim_y - 18.0,
        12.0,
        t.accent,
        font,
        window,
        cx,
    );

    let layer_str = match tr.layer {
        PcbLayer::External => "External Layer (IPC-2221)",
        PcbLayer::Internal => "Internal Layer (IPC-2221)",
    };
    draw_text_centered(layer_str, bx + bw * 0.5, by + 12.0, 11.0, t.text_secondary, font, window, cx);

    // Bottom metrics strip
    draw_text_centered(
        &format!(
            "Cu {:.1}oz ({:.0}µm)  |  I = {}  |  ΔT = +{:.0}°C",
            tr.copper_oz,
            tr.thickness_um,
            format_si(tr.current_a, "A"),
            tr.temp_rise_c
        ),
        bx + bw * 0.5,
        sub_y + sub_h + 14.0,
        10.5,
        t.text_primary,
        font,
        window,
        cx,
    );
    draw_text_centered(
        &format!(
            "L={:.0}mm:  R={}  Vdrop={}  Ploss={}",
            tr.length_mm,
            format_si(tr.resistance_ohm, "Ω"),
            format_si(tr.voltage_drop_v, "V"),
            format_si(tr.power_loss_w, "W"),
        ),
        bx + bw * 0.5,
        sub_y + sub_h + 32.0,
        10.5,
        t.warning,
        font,
        window,
        cx,
    );
}

// ---------------------------------------------------------------------------
// Tool 4: Op-Amp Schematic
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn paint_opamp(
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    op: &OpAmpResult,
    t: Theme,
    font: &gpui::Font,
    window: &mut Window,
    cx: &mut App,
) {
    let tri_l = bx + bw * 0.44;
    let tri_r = tri_l + 68.0;
    let tri_cy = by + bh * 0.54;
    let tri_half = 34.0;

    // Op-Amp Triangle
    let mut pb = PathBuilder::stroke(px(2.2));
    pb.move_to(point(px(tri_l), px(tri_cy - tri_half)));
    pb.line_to(point(px(tri_r), px(tri_cy)));
    pb.line_to(point(px(tri_l), px(tri_cy + tri_half)));
    pb.line_to(point(px(tri_l), px(tri_cy - tri_half)));
    if let Ok(path) = pb.build() {
        window.paint_path(path, t.accent);
    }

    let y_minus = tri_cy - 14.0;
    let y_plus = tri_cy + 14.0;
    draw_text("-", tri_l + 6.0, y_minus - 8.0, 12.0, t.text_primary, font, window, cx);
    draw_text("+", tri_l + 5.0, y_plus - 8.0, 12.0, t.text_primary, font, window, cx);

    // Power rails
    let rail_x = tri_l + 24.0;
    draw_line(rail_x, tri_cy - 22.0, rail_x, tri_cy - 44.0, 1.5, t.text_muted, window);
    draw_line(rail_x, tri_cy + 22.0, rail_x, tri_cy + 46.0, 1.5, t.text_muted, window);
    draw_text(
        &format!("V+ {:.1}V", op.vcc),
        rail_x + 6.0,
        tri_cy - 46.0,
        10.0,
        t.text_muted,
        font,
        window,
        cx,
    );
    draw_text(
        &format!("V- {:.1}V", op.vee),
        rail_x + 6.0,
        tri_cy + 36.0,
        10.0,
        t.text_muted,
        font,
        window,
        cx,
    );

    // Feedback resistor Rf above op-amp
    let x_fb_l = tri_l - 38.0;
    let x_fb_r = tri_r + 22.0;
    let y_fb = tri_cy - 76.0;
    draw_line(x_fb_l, y_minus, tri_l, y_minus, 2.0, t.wire, window);
    draw_line(x_fb_l, y_minus, x_fb_l, y_fb, 2.0, t.wire, window);
    draw_resistor_h(x_fb_l, x_fb_r, y_fb, t.wire, t.card_bg, window);
    draw_line(x_fb_r, y_fb, x_fb_r, tri_cy, 2.0, t.wire, window);
    draw_text_centered(
        &format!("Rf = {}", format_si(op.rf, "Ω")),
        (x_fb_l + x_fb_r) * 0.5,
        y_fb - 24.0,
        11.0,
        t.text_primary,
        font,
        window,
        cx,
    );

    // Output wire + Vout label (red if saturated!)
    let x_out = x_fb_r + 36.0;
    let out_col = if op.saturation == SaturationState::Normal {
        t.success
    } else {
        t.danger
    };
    draw_line(tri_r, tri_cy, x_out, tri_cy, 2.0, out_col, window);
    draw_dot(x_fb_r, tri_cy, 3.5, out_col, window);
    draw_dot(x_out, tri_cy, 3.5, out_col, window);
    draw_text(
        &format!("Vout={:.2}V", op.vout_clamped),
        (x_out - 28.0).min(bx + bw - 92.0),
        tri_cy - 22.0,
        11.0,
        out_col,
        font,
        window,
        cx,
    );
    if op.saturation != SaturationState::Normal {
        draw_text(
            "SATURATED!",
            (x_out - 28.0).min(bx + bw - 92.0),
            tri_cy + 10.0,
            10.5,
            t.danger,
            font,
            window,
            cx,
        );
    }

    // Input network depends on topology
    let x_left = bx + 28.0;
    match op.topology {
        OpAmpTopology::NonInverting => {
            // Rin from (-) node to GND
            draw_resistor_h(x_left + 12.0, x_fb_l, y_minus, t.wire, t.card_bg, window);
            draw_line(x_left + 12.0, y_minus, x_left + 12.0, y_minus + 14.0, 2.0, t.wire, window);
            draw_gnd(x_left + 12.0, y_minus + 14.0, t.text_muted, window);
            // Vin into (+)
            draw_line(x_left + 32.0, y_plus, tri_l, y_plus, 2.0, t.accent, window);
            draw_dot(x_left + 32.0, y_plus, 3.5, t.accent, window);
            draw_text(
                &format!("Vin={:.2}V", op.vin),
                x_left + 6.0,
                y_plus + 10.0,
                10.5,
                t.accent,
                font,
                window,
                cx,
            );
            draw_text_centered(
                &format!("Rin={}", format_si(op.rin, "Ω")),
                (x_left + 12.0 + x_fb_l) * 0.5,
                y_minus - 24.0,
                10.5,
                t.text_primary,
                font,
                window,
                cx,
            );
        }
        OpAmpTopology::Inverting => {
            // Vin through Rin into (-)
            draw_resistor_h(x_left + 12.0, x_fb_l, y_minus, t.wire, t.card_bg, window);
            draw_dot(x_left + 12.0, y_minus, 3.5, t.accent, window);
            draw_text(
                &format!("Vin={:.2}V", op.vin),
                x_left,
                y_minus - 24.0,
                10.5,
                t.accent,
                font,
                window,
                cx,
            );
            draw_text_centered(
                &format!("Rin={}", format_si(op.rin, "Ω")),
                (x_left + 12.0 + x_fb_l) * 0.5,
                y_minus + 14.0,
                10.5,
                t.text_primary,
                font,
                window,
                cx,
            );
            // (+) to GND
            draw_line(x_fb_l, y_plus, tri_l, y_plus, 2.0, t.text_muted, window);
            draw_gnd(x_fb_l, y_plus, t.text_muted, window);
        }
        OpAmpTopology::Differential => {
            // V- through Rin into (-), V+ through Rin into (+) with Rf to GND
            draw_resistor_h(x_left + 12.0, x_fb_l, y_minus, t.wire, t.card_bg, window);
            draw_dot(x_left + 12.0, y_minus, 3.5, t.accent, window);
            draw_resistor_h(x_left + 12.0, x_fb_l, y_plus, t.wire, t.card_bg, window);
            draw_line(x_fb_l, y_plus, tri_l, y_plus, 2.0, t.wire, window);
            draw_dot(x_left + 12.0, y_plus, 3.5, t.accent, window);
            draw_gnd(x_fb_l, y_plus + 12.0, t.text_muted, window);
            draw_line(x_fb_l, y_plus, x_fb_l, y_plus + 12.0, 1.5, t.text_muted, window);
            draw_text(
                &format!("ΔVin={:.2}V", op.vin),
                x_left,
                y_plus + 18.0,
                10.5,
                t.accent,
                font,
                window,
                cx,
            );
            draw_text_centered(
                &format!("Rin={}", format_si(op.rin, "Ω")),
                (x_left + 12.0 + x_fb_l) * 0.5,
                y_minus - 24.0,
                10.5,
                t.text_primary,
                font,
                window,
                cx,
            );
        }
    }

    draw_text_centered(
        &format!("Gain = {:+.2}× ({:+.1} dB)", op.gain, op.gain_db),
        bx + bw * 0.5,
        by + 10.0,
        11.5,
        t.accent,
        font,
        window,
        cx,
    );
}

// ---------------------------------------------------------------------------
// Tool 5: E-Series Selected Candidate Topology Preview
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn paint_eseries(
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    target_label: &str,
    candidate: Option<ESeriesCandidate>,
    t: Theme,
    font: &gpui::Font,
    window: &mut Window,
    cx: &mut App,
) {
    draw_text_centered(
        &format!("Target: {target_label}"),
        bx + bw * 0.5,
        by + 10.0,
        11.5,
        t.accent,
        font,
        window,
        cx,
    );

    let Some(c) = candidate else {
        draw_text_centered(
            "No candidate",
            bx + bw * 0.5,
            by + bh * 0.5,
            11.5,
            t.text_muted,
            font,
            window,
            cx,
        );
        return;
    };

    let y = by + bh * 0.50;
    let xl = bx + 44.0;
    let xr = bx + bw - 44.0;
    let xm = (xl + xr) * 0.5;

    match c.topology {
        MatchTopology::Single => {
            draw_dot(xl, y, 3.5, t.accent, window);
            draw_dot(xr, y, 3.5, t.accent, window);
            draw_resistor_h(xl, xr, y, t.wire, t.card_bg, window);
            draw_text_centered(
                &format!("R = {}", format_si(c.r1, "Ω")),
                xm,
                y - 28.0,
                12.0,
                t.text_primary,
                font,
                window,
                cx,
            );
        }
        MatchTopology::Series => {
            let r2 = c.r2.unwrap_or(0.0);
            draw_dot(xl, y, 3.5, t.accent, window);
            draw_dot(xr, y, 3.5, t.accent, window);
            draw_resistor_h(xl, xm, y, t.wire, t.card_bg, window);
            draw_resistor_h(xm, xr, y, t.wire, t.card_bg, window);
            draw_text_centered(
                &format!("R1 = {}", format_si(c.r1, "Ω")),
                (xl + xm) * 0.5,
                y - 28.0,
                11.0,
                t.text_primary,
                font,
                window,
                cx,
            );
            draw_text_centered(
                &format!("R2 = {}", format_si(r2, "Ω")),
                (xm + xr) * 0.5,
                y - 28.0,
                11.0,
                t.text_primary,
                font,
                window,
                cx,
            );
        }
        MatchTopology::Parallel => {
            let r2 = c.r2.unwrap_or(0.0);
            let x_b1 = xl + 34.0;
            let x_b2 = xr - 34.0;
            let y1 = y - 24.0;
            let y2 = y + 24.0;
            draw_dot(xl, y, 3.5, t.accent, window);
            draw_dot(xr, y, 3.5, t.accent, window);
            draw_line(xl, y, x_b1, y, 2.0, t.wire, window);
            draw_line(x_b2, y, xr, y, 2.0, t.wire, window);
            draw_line(x_b1, y1, x_b1, y2, 2.0, t.wire, window);
            draw_line(x_b2, y1, x_b2, y2, 2.0, t.wire, window);
            draw_dot(x_b1, y, 3.0, t.wire, window);
            draw_dot(x_b2, y, 3.0, t.wire, window);
            draw_resistor_h(x_b1, x_b2, y1, t.wire, t.card_bg, window);
            draw_resistor_h(x_b1, x_b2, y2, t.wire, t.card_bg, window);
            draw_text_centered(
                &format!("R1 = {}", format_si(c.r1, "Ω")),
                xm,
                y1 - 24.0,
                11.0,
                t.text_primary,
                font,
                window,
                cx,
            );
            draw_text_centered(
                &format!("R2 = {}", format_si(r2, "Ω")),
                xm,
                y2 + 14.0,
                11.0,
                t.text_primary,
                font,
                window,
                cx,
            );
        }
        MatchTopology::RatioDivider | MatchTopology::RatioDirect => {
            let r2 = c.r2.unwrap_or(0.0);
            draw_dot(xl, y, 3.5, t.accent, window);
            draw_dot(xr, y, 3.5, t.success, window);
            draw_resistor_h(xl, xm, y, t.wire, t.card_bg, window);
            draw_resistor_h(xm, xr, y, t.wire, t.card_bg, window);
            draw_dot(xm, y, 3.5, t.success, window);
            draw_text_centered(
                &format!("R1 = {}", format_si(c.r1, "Ω")),
                (xl + xm) * 0.5,
                y - 28.0,
                11.0,
                t.text_primary,
                font,
                window,
                cx,
            );
            draw_text_centered(
                &format!("R2 = {}", format_si(r2, "Ω")),
                (xm + xr) * 0.5,
                y - 28.0,
                11.0,
                t.text_primary,
                font,
                window,
                cx,
            );
        }
    }

    let eff_str = match c.topology {
        MatchTopology::RatioDivider | MatchTopology::RatioDirect => {
            format!("Ratio = {:.5}  (Err {:+.3}%)", c.effective, c.error_pct)
        }
        _ => format!(
            "Reff = {}  (Err {:+.3}%)",
            format_si(c.effective, "Ω"),
            c.error_pct
        ),
    };
    let err_col = if c.error_pct.abs() < 0.5 {
        t.success
    } else if c.error_pct.abs() < 2.0 {
        t.warning
    } else {
        t.danger
    };
    draw_text_centered(&eff_str, xm, by + bh - 24.0, 11.5, err_col, font, window, cx);
}
