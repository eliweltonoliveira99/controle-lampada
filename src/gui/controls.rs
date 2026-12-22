use super::*;
use egui::{Align2, Key, Rect, Sense, StrokeKind, ecolor::Hsva, pos2};

pub struct Controls {
    status: Option<Status>,
    white: u16,
    color: Hsv,
    tab: Mode,
    white_dirty: bool,
    selected_tone: Option<Tone>,
    color_dirty: bool,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            status: None,
            white: 1000,
            color: Hsv {
                hue: 220,
                saturation: 850,
                value: 1000,
            },
            tab: Mode::White,
            white_dirty: false,
            selected_tone: None,
            color_dirty: false,
        }
    }
}

impl Controls {
    pub fn confirm(&mut self, cmd: Command, mut status: Status) {
        // Um comando pode ser confirmado em uma resposta parcial. Guarde os
        // campos anteriores só para exibição, nunca para validar um comando.
        if cmd != Command::Status
            && let Some(last) = self.status
        {
            status.brightness = status.brightness.or(last.brightness);
            status.temperature = status.temperature.or(last.temperature);
            status.color = status.color.or(last.color);
            status.mode = status.mode.or(last.mode);
        }
        let initial = self.status.is_none();
        let changed_mode = self.status.is_some_and(|last| last.mode != status.mode);
        if matches!(cmd, Command::Brightness(_) | Command::Temperature(..)) {
            self.white_dirty = false;
            self.selected_tone = None;
        }
        if matches!(cmd, Command::Color(_)) {
            self.color_dirty = false;
        }
        if !self.white_dirty
            && let Some(value) = status.brightness
        {
            self.white = value.max(10);
        }
        if !self.color_dirty
            && let Some(color) = status.color
        {
            self.color = color;
        }
        if (initial || changed_mode && !self.dirty())
            && let Some(mode @ (Mode::White | Mode::Color)) = status.mode
        {
            self.tab = mode;
        }
        self.status = Some(status);
    }

    fn dirty(&self) -> bool {
        if self.tab == Mode::Color {
            self.color_dirty
        } else {
            self.white_dirty || self.selected_tone.is_some()
        }
    }

    fn white_command(&self) -> Command {
        if let Some(tone) = self.selected_tone {
            Command::Temperature(tone, self.white_dirty.then_some(self.white))
        } else {
            Command::Brightness(self.white)
        }
    }

    fn discard(&mut self) {
        if self.tab == Mode::Color {
            self.color_dirty = false;
            self.color = self
                .status
                .and_then(|s| s.color)
                .unwrap_or_else(|| Self::default().color);
        } else {
            self.white_dirty = false;
            self.selected_tone = None;
            self.white = self
                .status
                .and_then(|s| s.brightness)
                .unwrap_or(1000)
                .max(10);
        }
    }

    fn white_tint(&self, preview: bool) -> Color32 {
        let temperature = if preview {
            self.selected_tone.map(Tone::value)
        } else {
            None
        };
        white_tint(
            temperature
                .or_else(|| self.status.and_then(|s| s.temperature))
                .unwrap_or(500),
        )
    }

    fn description(&self) -> String {
        let Some(s) = self.status else {
            return "Aguardando estado".into();
        };
        let (mode, level) = match s.mode {
            Some(Mode::Color) => ("Cor", s.color.map(|c| c.value)),
            Some(Mode::White) => (
                match s.temperature.and_then(Tone::from_value) {
                    Some(Tone::Warm) => "Branco quente",
                    Some(Tone::Cool) => "Branco frio",
                    None => "Branca",
                },
                s.brightness,
            ),
            Some(Mode::Scene) => ("Cena", None),
            Some(Mode::Music) => ("Música", None),
            None => ("Modo desconhecido", None),
        };
        level
            .map(|v| format!("{mode}  ·  {}", percent(v)))
            .unwrap_or_else(|| mode.into())
    }

    pub fn show(&mut self, ui: &mut Ui, idle: bool, stale: bool) -> Option<Command> {
        let can_send = idle && !stale && self.status.is_some();
        let mut cmd = self.hero(ui, idle && (self.status.is_some() || stale), stale);
        ui.add_space(11.0);
        ui.add_enabled_ui(idle, |ui| {
            self.tabs(ui);
            ui.add_space(9.0);
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if self.tab == Mode::Color {
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.spacing_mut().interact_size.y = 20.0;
                        self.colors(ui);
                    });
                } else {
                    self.brightness(ui);
                }
                ui.add_space(9.0);
                let color = self.tab == Mode::Color;
                let label = if color {
                    "Aplicar cor"
                } else {
                    "Aplicar luz branca"
                };
                let missing =
                    !color && self.status.and_then(|s| s.brightness).is_none() && !self.dirty();
                ui.add_enabled_ui(can_send && !missing, |ui| {
                    if button(ui, label, true) {
                        cmd = Some(if color {
                            Command::Color(self.color)
                        } else {
                            self.white_command()
                        });
                    }
                });
                let message = if stale {
                    "Atualize o estado antes de aplicar."
                } else if missing {
                    "Escolha o brilho ou o tom de branco."
                } else if self.status.is_some_and(|s| !s.power) {
                    "Ligue a lâmpada para ver a luz."
                } else if color {
                    "O brilho da cor é independente da luz branca."
                } else {
                    "Mudar apenas o tom mantém o brilho."
                };
                ui.add_space(1.0);
                ui.vertical_centered(|ui| {
                    if self.dirty() && !stale {
                        if ui.link(text("Descartar prévia", 13.0, MUTED)).clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            self.discard();
                        }
                    } else {
                        ui.label(text(message, 12.5, MUTED));
                    }
                });
            });
        });
        cmd
    }

    fn hero(&self, ui: &mut Ui, can_send: bool, stale: bool) -> Option<Command> {
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), 170.0));
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        p.rect_filled(r, 19, CARD);
        let on = self.status.is_some_and(|s| s.power);
        let preview = self.dirty() && !stale;
        let (tint, level) = if preview {
            if self.tab == Mode::Color {
                (hue_color(self.color), self.color.value)
            } else {
                (self.white_tint(true), self.white)
            }
        } else if let Some(s) = self.status
            && s.mode == Some(Mode::Color)
            && let Some(c) = s.color
        {
            (hue_color(c), c.value)
        } else {
            (
                self.white_tint(false),
                self.status
                    .filter(|s| s.mode == Some(Mode::White))
                    .and_then(|s| s.brightness)
                    .unwrap_or(650),
            )
        };
        let intensity = if preview || (on && !stale) {
            (level as f32 / 1000.0).sqrt()
        } else {
            0.0
        };
        pendant(&p, r, tint, intensity);
        let title = match self.status {
            None if stale => "Sem sinal",
            None => "Consultando",
            Some(_) if on => "Ligada",
            Some(_) => "Desligada",
        };
        let left = r.left_top() + vec2(21.0, 0.0);
        let small = if stale { "ÚLTIMO ESTADO" } else { "LÂMPADA" };
        paint_text(
            &p,
            left + vec2(0.0, 22.0),
            Align2::LEFT_CENTER,
            small,
            11.5,
            MUTED,
        );
        paint_text(
            &p,
            left + vec2(-1.0, 49.0),
            Align2::LEFT_CENTER,
            title,
            28.0,
            INK,
        );
        paint_text(
            &p,
            left + vec2(0.0, 77.0),
            Align2::LEFT_CENTER,
            &self.description(),
            15.0,
            MUTED,
        );
        if preview {
            paint_text(
                &p,
                pos2(
                    r.right() - (r.width() * 0.228).clamp(74.0, 108.0),
                    r.bottom() - 21.0,
                ),
                Align2::CENTER_CENTER,
                "Prévia",
                13.0,
                INK,
            );
        }
        let rect = Rect::from_min_size(left + vec2(0.0, 106.0), vec2(142.0, 43.0));
        let (label, action, kind) = if stale {
            ("Reconectar", Command::Status, Icon::Refresh)
        } else if on {
            ("Desligar", Command::Power(false), Icon::Power)
        } else {
            ("Ligar", Command::Power(true), Icon::Power)
        };
        let response = can_send.then(|| hit(ui, rect, label));
        let hovered = response.as_ref().is_some_and(|r| r.hovered());
        let bright = !stale && !on && can_send;
        let fill = if bright { ACCENT } else { BUTTON };
        let ink = if bright {
            BG
        } else if response.is_none() {
            MUTED
        } else {
            INK
        };
        p.rect_filled(rect, 13, if hovered { mix(fill, INK, 0.17) } else { fill });
        icon(&p, rect.left_center() + vec2(24.0, 0.0), kind, ink);
        paint_text(
            &p,
            rect.center() + vec2(12.0, 0.0),
            Align2::CENTER_CENTER,
            label,
            15.0,
            ink,
        );
        response.filter(|r| r.clicked()).map(|_| action)
    }

    fn tabs(&mut self, ui: &mut Ui) {
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), 49.0));
        ui.painter().rect_filled(r, 15, CARD);
        for (i, (mode, name, kind, dirty)) in [
            (
                Mode::White,
                "Branca",
                Icon::Sun,
                self.white_dirty || self.selected_tone.is_some(),
            ),
            (Mode::Color, "Cor", Icon::Palette, self.color_dirty),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::from_min_size(
                r.min + vec2(i as f32 * r.width() / 2.0, 0.0),
                vec2(r.width() / 2.0, r.height()),
            )
            .shrink(4.0);
            let response = hit(ui, rect, name);
            if response.clicked() {
                self.tab = mode;
            }
            let active = self.tab == mode;
            let p = ui.painter();
            if active || response.hovered() {
                p.rect_filled(rect, 12, if active { LINE } else { BUTTON });
            }
            let ink = if active { INK } else { MUTED };
            icon(
                p,
                rect.center() - vec2(if i == 0 { 29.0 } else { 22.0 }, 0.0),
                kind,
                if active { ACCENT } else { MUTED },
            );
            paint_text(
                p,
                rect.center() + vec2(12.0, 0.0),
                Align2::CENTER_CENTER,
                name,
                15.0,
                ink,
            );
            if dirty {
                p.circle_filled(rect.right_center() - vec2(13.0, 0.0), 3.0, ACCENT);
            }
        }
    }

    fn brightness(&mut self, ui: &mut Ui) {
        let current = self.selected_tone.or_else(|| {
            self.status
                .and_then(|s| s.temperature)
                .and_then(Tone::from_value)
        });
        ui.label(text("Tom de branco", 15.0, INK));
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 8.0) / 2.0;
            for (tone, label) in [(Tone::Warm, "Branco quente"), (Tone::Cool, "Branco frio")] {
                let (_, rect) = ui.allocate_space(vec2(width, 40.0));
                let r = hit(ui, rect, label);
                let tint = white_tint(tone.value());
                if r.clicked() {
                    self.selected_tone = Some(tone);
                }
                let active = Some(tone) == current;
                let p = ui.painter();
                let fill = if active {
                    mix(CARD, tint, 0.14)
                } else if r.hovered() {
                    LINE
                } else {
                    BUTTON
                };
                p.rect_filled(rect, 11, fill);
                if active {
                    p.rect_stroke(rect, 11, (1.3, tint), StrokeKind::Inside);
                }
                let size = if width < 161.0 { 13.5 } else { 14.5 };
                p.circle_filled(rect.left_center() + vec2(17.0, 0.0), 6.0, tint);
                paint_text(
                    p,
                    rect.center() + vec2(9.0, 0.0),
                    Align2::CENTER_CENTER,
                    label,
                    size,
                    if active { tint } else { INK },
                );
            }
        });
        ui.add_space(10.0);
        let initial = self.white;
        let tint = self.white_tint(true);
        row(ui, "Brilho", &percent(self.white));
        ui.add_space(5.0);
        slider(ui, "Brilho branco", &mut self.white, 10, 1000, 10, |t| {
            mix(LINE, tint, t)
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 24.0) / 4.0;
            for n in [100, 250, 500, 1000] {
                let active = self.white == n;
                let label = text(percent(n), 14.0, if active { ACCENT } else { INK });
                let b = egui::Button::new(label).corner_radius(10).fill(BUTTON);
                let b = if active { b.stroke((1.0, ACCENT)) } else { b };
                if ui.add_sized([width, 37.0], b).clicked() {
                    self.white = n;
                    self.white_dirty = self.status.and_then(|s| s.brightness) != Some(n);
                }
            }
        });
        if self.white != initial {
            self.white_dirty = self.status.and_then(|s| s.brightness) != Some(self.white);
        }
        ui.add_space(3.0);
    }

    fn colors(&mut self, ui: &mut Ui) {
        let initial = self.color;
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), 38.0));
        for (i, (hue, label)) in [
            (0, "Vermelho"),
            (29, "Laranja"),
            (53, "Amarelo"),
            (132, "Verde"),
            (180, "Ciano"),
            (221, "Azul"),
            (271, "Violeta"),
            (324, "Rosa"),
        ]
        .into_iter()
        .enumerate()
        {
            let w = r.width() / 8.0;
            let center = pos2(r.left() + w * (i as f32 + 0.5), r.center().y);
            let rad = (w / 2.0 - 5.0).min(13.5);
            let response = hit(
                ui,
                Rect::from_center_size(center, vec2(w - 1.0, 34.0)),
                label,
            )
            .on_hover_text(label);
            if response.clicked() {
                self.color.hue = hue;
                self.color.saturation = 1000;
            }
            let p = ui.painter();
            p.circle_filled(center, rad, rainbow(hue as f32 / 360.0));
            if self.color.hue == hue && self.color.saturation == 1000 || response.hovered() {
                p.circle_stroke(center, rad + 3.0, (1.6, INK));
            }
        }
        row(ui, "Matiz", &format!("{}°", self.color.hue));
        slider(ui, "Matiz", &mut self.color.hue, 0, 359, 1, rainbow);
        row(ui, "Saturação", &percent(self.color.saturation));
        let hue = rainbow(self.color.hue as f32 / 360.0);
        slider(
            ui,
            "Saturação",
            &mut self.color.saturation,
            0,
            1000,
            10,
            |t| mix(INK, hue, t),
        );
        row(ui, "Brilho da cor", &percent(self.color.value));
        let full = hue_color(self.color);
        slider(
            ui,
            "Brilho da cor",
            &mut self.color.value,
            0,
            1000,
            10,
            |t| mix(BG, full, t),
        );
        if initial != self.color {
            self.color_dirty = self.status.and_then(|s| s.color) != Some(self.color);
        }
    }
}

fn white_tint(temperature: u16) -> Color32 {
    mix(
        Color32::from_rgb(255, 179, 94),
        Color32::from_rgb(173, 214, 255),
        temperature as f32 / 1000.0,
    )
}

fn percent(value: u16) -> String {
    if value.is_multiple_of(10) {
        format!("{}%", value / 10)
    } else {
        format!("{},{}%", value / 10, value % 10)
    }
}

fn row(ui: &mut Ui, name: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(text(name, 15.0, INK));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(text(value, 15.0, ACCENT).strong());
        });
    });
}

fn rainbow(t: f32) -> Color32 {
    hue_color(Hsv {
        hue: (t * 360.0) as u16,
        saturation: 1000,
        value: 1000,
    })
}

fn hue_color(color: Hsv) -> Color32 {
    let hsv = Hsva::new(
        color.hue as f32 / 360.0,
        color.saturation as f32 / 1000.0,
        1.0,
        1.0,
    );
    let [r, g, b] = hsv.to_rgb().map(|v| (v * 255.0).round() as u8);
    Color32::from_rgb(r, g, b)
}

fn slider(
    ui: &mut Ui,
    name: &str,
    value: &mut u16,
    min: u16,
    max: u16,
    step: u16,
    color: impl Fn(f32) -> Color32,
) {
    let (area, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click_and_drag());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let track = area.shrink2(vec2(11.0, 8.5));
    if (response.dragged() || response.clicked())
        && let Some(pos) = response.interact_pointer_pos()
    {
        response.request_focus();
        let t = egui::remap_clamp(pos.x, track.x_range(), 0.0..=1.0);
        *value = min + ((t * (max - min) as f32 / step as f32).round() as u16) * step;
    }
    if response.has_focus() && ui.is_enabled() {
        let change = ui.input_mut(|i| {
            let keys = egui::Modifiers::NONE;
            i.consume_key(keys, Key::ArrowRight) as i32 - i.consume_key(keys, Key::ArrowLeft) as i32
        });
        *value = (*value as i32 + change * step as i32).clamp(min as i32, max as i32) as u16;
        ui.painter()
            .rect_stroke(area, 10, (1.0, MUTED), StrokeKind::Outside);
    }
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), *value as f64, name));
    let p = ui.painter();
    let mut mesh = egui::Mesh::default();
    for i in 0..=48 {
        let t = i as f32 / 48.0;
        let x = egui::lerp(track.x_range(), t);
        mesh.colored_vertex(pos2(x, track.top()), color(t));
        mesh.colored_vertex(pos2(x, track.bottom()), color(t));
        if i > 0 {
            let a = 2 * i - 2;
            mesh.indices.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]);
        }
    }
    p.add(mesh);
    p.circle_filled(track.left_center(), 4.0, color(0.0));
    p.circle_filled(track.right_center(), 4.0, color(1.0));
    let t = (*value - min) as f32 / (max - min) as f32;
    let center = pos2(egui::lerp(track.x_range(), t), track.center().y);
    p.circle_filled(center, 11.0, BG);
    p.circle_filled(center, 9.5, INK);
    p.circle_filled(center, 6.5, color(t));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Status {
        Status {
            power: true,
            mode: Some(Mode::White),
            brightness: Some(500),
            temperature: Some(500),
            color: Some(Hsv {
                hue: 240,
                saturation: 1000,
                value: 400,
            }),
        }
    }

    #[test]
    fn active_brightness_and_exact_hsv_follow_reported_mode() {
        let mut state = Controls::default();
        state.confirm(Command::Status, sample());
        assert_eq!(state.description(), "Branca  ·  50%");
        assert_eq!(hue_color(state.color), Color32::BLUE);
        state.confirm(
            Command::Status,
            Status {
                mode: Some(Mode::Color),
                ..sample()
            },
        );
        assert_eq!(state.description(), "Cor  ·  40%");
        assert_eq!(state.tab, Mode::Color);
        assert_eq!(state.white, 500);
        assert_eq!(Some(state.color), sample().color);
        assert_eq!(percent(555), "55,5%");
    }

    #[test]
    fn refresh_preserves_drafts_and_partial_ack_preserves_display() {
        let mut state = Controls::default();
        state.confirm(Command::Status, sample());
        state.white = 800;
        state.white_dirty = true;
        state.confirm(Command::Status, sample());
        assert_eq!(state.white, 800);
        state.confirm(
            Command::Power(false),
            Status {
                power: false,
                brightness: None,
                temperature: None,
                mode: None,
                color: None,
            },
        );
        assert_eq!(state.description(), "Branca  ·  50%");
        assert_eq!(state.white, 800);
        state.confirm(
            Command::Brightness(800),
            Status {
                brightness: Some(800),
                ..sample()
            },
        );
        assert!(!state.dirty());
    }
    #[test]
    fn drafts_survive_refresh_without_rewriting_brightness() {
        let mut state = Controls::default();
        state.confirm(Command::Status, sample());
        state.selected_tone = Some(Tone::Warm);
        state.confirm(
            Command::Status,
            Status {
                brightness: Some(317),
                ..sample()
            },
        );
        assert_eq!(state.white, 317);
        assert_eq!(
            state.white_command(),
            Command::Temperature(Tone::Warm, None)
        );
        state.white = 230;
        state.white_dirty = true;
        assert_eq!(
            state.white_command(),
            Command::Temperature(Tone::Warm, Some(230))
        );
        state.discard();
        assert!(!state.dirty());
        assert_eq!(state.white, 317);
        state.confirm(
            Command::Temperature(Tone::Cool, None),
            Status {
                temperature: Some(1000),
                brightness: None,
                ..sample()
            },
        );
        assert_eq!(state.description(), "Branco frio  ·  31,7%");
    }

    // Exercita os widgets reais sem criar uma janela, ler o perfil ou usar a rede.
    fn click(state: &mut Controls, label: &str, idle: bool, stale: bool) -> Option<Command> {
        use egui::{Event, PointerButton, RawInput, epaint::Shape};
        let ctx = egui::Context::default();
        style(&ctx);
        let mut command = None;
        let mut render = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(428.0, 720.0))),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    command = state.show(ui, idle, stale);
                });
            })
        };
        let shapes = render(vec![]).shapes;
        let pos = shapes
            .into_iter()
            .find_map(|s| match s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("controle visível");
        for pressed in [true, false] {
            render(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        command
    }

    #[test]
    fn gui_tone_presets_only_send_on_apply() {
        for (label, tone) in [("Branco quente", Tone::Warm), ("Branco frio", Tone::Cool)] {
            let mut state = Controls::default();
            state.confirm(Command::Status, sample());
            assert_eq!(click(&mut state, label, true, false), None);
            assert_eq!(state.selected_tone, Some(tone));
            assert_eq!(
                click(&mut state, "Aplicar luz branca", true, false),
                Some(Command::Temperature(tone, None))
            );
            assert_eq!(click(&mut state, "25%", true, false), None);
            assert_eq!(
                click(&mut state, "Aplicar luz branca", true, false),
                Some(Command::Temperature(tone, Some(250)))
            );
            assert_eq!(click(&mut state, "Descartar prévia", true, false), None);
            assert!(!state.dirty());
        }
    }

    #[test]
    fn gui_power_color_and_reconnect_respect_state() {
        let mut state = Controls::default();
        state.confirm(Command::Status, sample());
        assert_eq!(
            click(&mut state, "Desligar", true, false),
            Some(Command::Power(false))
        );
        assert_eq!(click(&mut state, "Desligar", false, false), None);
        assert_eq!(
            click(&mut state, "Reconectar", true, true),
            Some(Command::Status)
        );
        assert_eq!(click(&mut state, "Aplicar luz branca", true, true), None);
        state.confirm(
            Command::Status,
            Status {
                power: false,
                ..sample()
            },
        );
        assert_eq!(
            click(&mut state, "Ligar", true, false),
            Some(Command::Power(true))
        );
        assert_eq!(click(&mut state, "Cor", true, false), None);
        assert_eq!(
            click(&mut state, "Aplicar cor", true, false),
            Some(Command::Color(sample().color.unwrap()))
        );
    }
}
