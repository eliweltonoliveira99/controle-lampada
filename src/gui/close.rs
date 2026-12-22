use super::*;
use egui::{Modal, Sense, Shape, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Tray,
    Cancel,
    Exit,
}

pub fn show(ctx: &egui::Context) -> Option<Choice> {
    egui::Popup::close_all(ctx);
    let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let width = (ctx.content_rect().width() - 82.0).clamp(190.0, 316.0);
    let frame = card()
        .inner_margin(24)
        .corner_radius(22)
        .stroke((1.0, LINE))
        .shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 32,
            spread: 2,
            color: Color32::from_black_alpha(100),
        });
    let modal = Modal::new(egui::Id::new("confirm-close"))
        .backdrop_color(Color32::from_black_alpha(165))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
            ui.vertical_centered(|ui| {
                tray_icon(ui);
                ui.add_space(14.0);
                ui.heading(text("Fechar a janela?", 23.0, INK).strong());
                ui.add_space(8.0);
                ui.label(text(
                    "Na bandeja, o app continua ativo.\nClique no ícone para voltar.",
                    15.0,
                    MUTED,
                ));
            });
            ui.add_space(24.0);
            let keep = button(ui, "Manter na bandeja", true);
            ui.add_space(12.0);
            let (cancel, exit) = ui
                .horizontal(|ui| {
                    let size = [(width - ui.spacing().item_spacing.x) / 2.0, 42.0];
                    let cancel = ui
                        .add_sized(
                            size,
                            egui::Button::new(text("Cancelar", 15.0, INK))
                                .fill(BUTTON)
                                .corner_radius(12),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let exit = ui
                        .add_sized(
                            size,
                            egui::Button::new(text("Encerrar", 15.0, ERROR))
                                .fill(mix(CARD, ERROR, 0.09))
                                .corner_radius(12),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    (cancel, exit)
                })
                .inner;
            if cancel.clicked() {
                Some(Choice::Cancel)
            } else if keep {
                Some(Choice::Tray)
            } else if exit.clicked() {
                Some(Choice::Exit)
            } else {
                None
            }
        });
    if escape || modal.backdrop_response.clicked() {
        Some(Choice::Cancel)
    } else {
        modal.inner
    }
}

fn tray_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
    let center = rect.center();
    let p = ui.painter();
    p.circle_filled(center, 26.0, mix(CARD, ACCENT, 0.12));
    let stroke = Stroke::new(2.0_f32, ACCENT);
    let at = |x, y| center + vec2(x, y);
    p.line_segment([at(0.0, -11.0), at(0.0, 3.0)], stroke);
    p.add(Shape::line(
        vec![at(-6.0, -3.0), at(0.0, 3.0), at(6.0, -3.0)],
        stroke,
    ));
    p.add(Shape::line(
        vec![at(-11.0, 3.0), at(-11.0, 9.0), at(11.0, 9.0), at(11.0, 3.0)],
        stroke,
    ));
}
