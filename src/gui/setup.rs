use super::*;

pub struct Setup {
    pub profile: Profile,
    pub error: Option<&'static str>,
    credentials_loaded: bool,
}

pub enum Action {
    None,
    Back,
    Start(Job),
}

impl Setup {
    pub fn new(profile: Option<&Profile>) -> Self {
        Self {
            profile: profile.cloned().unwrap_or_else(Profile::blank),
            error: None,
            credentials_loaded: profile.is_some(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, can_go_back: bool, pending: Option<&str>) -> Action {
        let hint =
            "O Windows protege o perfil nesta conta. O teste consulta a lâmpada antes de salvar.";
        let mut action = Action::None;
        let title = if can_go_back {
            "Configurações"
        } else {
            "Conectar lâmpada"
        };
        ui.add_enabled_ui(pending.is_none(), |ui| {
            ui.horizontal(|ui| {
                let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if can_go_back && (tool(ui, Icon::Back, "Voltar sem salvar") || escape) {
                    action = Action::Back;
                }
                ui.label(text(title, 24.0, INK).strong());
            });
            ui.add_space(8.0);
            let info = "Use a mesma rede Wi-Fi da lâmpada. A conexão é local.";
            ui.label(text(info, 14.0, MUTED));
            ui.add_space(10.0);
            card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if button(ui, "Importar devices.json", false) {
                    action = Action::Start(Job::Import);
                }
                ui.add_space(6.0);
                if self.credentials_loaded {
                    ui.label(text("ID e chave carregados", 15.0, GREEN));
                    if ui.link("Trocar credenciais manualmente").clicked() {
                        *self = Self::new(None);
                    }
                } else {
                    ui.label(text("Ou informe os dados do dispositivo", 13.0, MUTED));
                    field(ui, "ID do dispositivo", &mut self.profile.id, true);
                    field(ui, "Chave local", &mut self.profile.key, true);
                }
                ui.add_space(5.0);
                field(ui, "IP da lâmpada", &mut self.profile.ip, false);
                ui.add_enabled_ui(self.profile.credentials().is_ok(), |ui| {
                    if ui.link("Obter IP e versão de snapshot.json").clicked() {
                        action = Action::Start(Job::Snapshot(self.profile.clone()));
                    }
                });
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label(text("Versão Tuya", 14.0, MUTED));
                    egui::ComboBox::from_id_salt("version")
                        .selected_text(&self.profile.version)
                        .show_ui(ui, |ui| {
                            for v in ["3.1", "3.2", "3.3", "3.4", "3.5"] {
                                ui.selectable_value(&mut self.profile.version, v.into(), v);
                            }
                        });
                });
            });
            ui.add_space(10.0);
            if let Some(reason) = self.error {
                notice(ui, reason);
                ui.add_space(5.0);
            }
            if button(ui, pending.unwrap_or("Testar e salvar"), true) {
                match self.profile.validate() {
                    Ok(_) => action = Action::Start(Job::Verify(self.profile.clone())),
                    Err(reason) => self.error = Some(reason),
                }
            }
            ui.add_space(3.0);
            ui.label(text(hint, 13.0, MUTED));
        });
        action
    }
}

fn field(ui: &mut Ui, label: &str, value: &mut String, secret: bool) {
    ui.label(text(label, 14.0, MUTED));
    ui.add(
        egui::TextEdit::singleline(value)
            .id_salt(label)
            .password(secret)
            .char_limit(80)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(10, 8)),
    );
}
