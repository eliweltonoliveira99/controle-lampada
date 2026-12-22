use super::*;
use egui::{Align2, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2};
use std::f32::consts::{PI, TAU};

pub const BG: Color32 = Color32::from_rgb(16, 18, 25);
pub const CARD: Color32 = Color32::from_rgb(29, 32, 43);
pub const BUTTON: Color32 = Color32::from_rgb(42, 46, 60);
pub const LINE: Color32 = Color32::from_rgb(57, 61, 77);
pub const INK: Color32 = Color32::from_rgb(244, 244, 249);
pub const MUTED: Color32 = Color32::from_rgb(173, 180, 199);
pub const GREEN: Color32 = Color32::from_rgb(108, 222, 175);
pub const ACCENT: Color32 = Color32::from_rgb(255, 204, 127);
pub const ERROR: Color32 = Color32::from_rgb(255, 160, 148);

pub fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(INK);
    v.panel_fill = BG;
    v.extreme_bg_color = BG;
    v.selection.bg_fill = Color32::from_rgb(119, 81, 39);
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.inactive.bg_fill = BUTTON;
    v.widgets.inactive.weak_bg_fill = BUTTON;
    v.widgets.hovered.weak_bg_fill = LINE;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, MUTED);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 5.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.button_padding = vec2(10.0, 6.0);
        s.visuals.disabled_alpha = 0.55;
    });
}

pub fn text(label: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(label).size(size).color(color)
}

pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(18)
        .inner_margin(18)
}

pub fn notice(ui: &mut Ui, reason: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(57, 35, 39))
        .inner_margin(12)
        .corner_radius(12)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(text(reason, 14.0, ERROR));
        });
}

pub fn button(ui: &mut Ui, label: &str, primary: bool) -> bool {
    let (fill, ink) = if primary { (ACCENT, BG) } else { (BUTTON, INK) };
    ui.add_sized(
        [ui.available_width(), 42.0],
        egui::Button::new(text(label, 15.0, ink).strong())
            .fill(fill)
            .corner_radius(12),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}

pub enum Icon {
    Settings,
    Refresh,
    Power,
    Sun,
    Palette,
    Back,
}

fn arc(center: Pos2, radius: f32, start: f32, end: f32) -> Vec<Pos2> {
    (0..=48)
        .map(|i| {
            let a = start + (end - start) * i as f32 / 48.0;
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect()
}

pub fn icon(p: &Painter, center: Pos2, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.75_f32, color);
    match icon {
        Icon::Sun | Icon::Settings => {
            let sun = matches!(icon, Icon::Sun);
            p.circle_stroke(center, if sun { 4.0 } else { 7.2 }, stroke);
            if !sun {
                p.circle_stroke(center, 2.6, stroke);
            }
            for i in 0..8 {
                let a = i as f32 * PI / 4.0;
                let v = vec2(a.cos(), a.sin());
                p.line_segment(
                    [center + v * 6.9, center + v * 9.6],
                    Stroke::new(if sun { 1.6_f32 } else { 3.2 }, color),
                );
            }
        }
        Icon::Refresh => {
            p.add(Shape::line(arc(center, 8.0, 0.0, TAU - 0.6), stroke));
            p.add(Shape::line(
                vec![
                    center + vec2(7.0, -10.0),
                    center + vec2(7.0, -4.0),
                    center + vec2(1.0, -4.0),
                ],
                stroke,
            ));
        }
        Icon::Power => {
            p.add(Shape::line(arc(center, 7.5, -1.0, PI + 1.0), stroke));
            p.line_segment([center + vec2(0.0, -10.0), center], stroke);
        }
        Icon::Palette => {
            for (x, y, c) in [
                (0.0, -4.1, ERROR),
                (-4.2, 3.1, GREEN),
                (4.2, 3.1, Color32::from_rgb(148, 156, 255)),
            ] {
                p.circle_filled(center + vec2(x, y), 4.5, c);
            }
        }
        Icon::Back => {
            p.line_segment([center - vec2(8.0, 0.0), center + vec2(8.0, 0.0)], stroke);
            p.add(Shape::line(
                vec![
                    center + vec2(-1.0, -7.0),
                    center - vec2(8.0, 0.0),
                    center + vec2(-1.0, 7.0),
                ],
                stroke,
            ));
        }
    }
}

pub fn hit(ui: &mut Ui, rect: Rect, id: &str) -> egui::Response {
    let response = ui
        .interact(rect, ui.id().with(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), id));
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect.expand(2.0), 12, (1.5, INK), StrokeKind::Outside);
    }
    response
}

pub fn tool(ui: &mut Ui, kind: Icon, title: &str) -> bool {
    let (_, rect) = ui.allocate_space(vec2(40.0, 40.0));
    let r = hit(ui, rect, title).on_hover_text(title);
    ui.painter()
        .rect_filled(rect, 13, if r.hovered() { LINE } else { CARD });
    icon(ui.painter(), rect.center(), kind, INK);
    r.clicked()
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |x: u8, y: u8| egui::lerp(x as f32..=y as f32, t) as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

// Pendente vetorial. A intensidade e a cor vêm do modo ativo ou da prévia.
pub fn pendant(p: &Painter, rect: Rect, light: Color32, level: f32) {
    let x = rect.right() - (rect.width() * 0.228).clamp(74.0, 108.0);
    let y = rect.top() + 82.0;
    let center = pos2(x, y);
    let width = (rect.width() * 0.119).clamp(40.0, 54.0);
    let warm = mix(light, Color32::WHITE, 0.23);
    let glow = |opacity: f32| {
        Color32::from_rgba_unmultiplied(warm.r(), warm.g(), warm.b(), (level * opacity) as u8)
    };
    if level > 0.0 {
        for i in (1..=32).rev() {
            let a = i as f32 / 32.0;
            p.add(Shape::ellipse_filled(
                center + vec2(0.0, 18.0),
                vec2(140.0, 122.0) * a,
                glow(4.0),
            ));
        }
        let mut mesh = egui::Mesh::default();
        for (h, w, opacity) in [(0.0, 0.95, 105.0), (38.0, 1.45, 41.0), (88.0, 2.1, 0.0)] {
            for side in [-1.0, 1.0] {
                mesh.colored_vertex(pos2(x + side * width * w, y + h), glow(opacity));
            }
        }
        mesh.indices.extend([0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5]);
        p.add(mesh);
    }
    p.line_segment(
        [pos2(x, rect.top()), pos2(x, y - width + 4.0)],
        (2.4, MUTED),
    );
    p.rect_filled(
        Rect::from_center_size(pos2(x, y - width), vec2(16.0, 19.0)),
        5,
        mix(LINE, ACCENT, 0.42),
    );
    p.circle_filled(
        center,
        width * 0.39,
        mix(LINE, mix(warm, INK, 0.85), level.sqrt()),
    );
    let shade = arc(center, width, PI, TAU);
    p.add(Shape::convex_polygon(
        shade.clone(),
        Color32::from_rgb(49, 52, 66),
        Stroke::NONE,
    ));
    for i in 1..=12 {
        let a = i as f32 / 12.0;
        let mut points = arc(center, width, PI, TAU);
        for point in &mut points {
            point.x = x + (point.x - x) * (1.0 - a * 0.83) - width * a * 0.33;
            point.y += a * 4.0;
        }
        p.add(Shape::convex_polygon(
            points,
            Color32::from_white_alpha(4),
            Stroke::NONE,
        ));
    }
    p.add(Shape::line(shade, (1.0, Color32::from_white_alpha(70))));
    let underside = mix(LINE, warm, level.sqrt());
    p.add(Shape::ellipse_filled(center, vec2(width, 6.0), underside));
    p.add(Shape::ellipse_filled(
        center,
        vec2(width - 3.0, 4.0),
        mix(underside, INK, level * 0.82),
    ));
}

pub fn paint_text(p: &Painter, pos: Pos2, anchor: Align2, label: &str, size: f32, ink: Color32) {
    p.text(pos, anchor, label, FontId::proportional(size), ink);
}
