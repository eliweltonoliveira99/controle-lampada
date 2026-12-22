#[cfg(windows)]
mod close;
mod controls;
mod design;
#[cfg(windows)]
mod instance;
mod setup;
#[cfg(windows)]
mod tray;
mod worker;

use crate::{
    config::{Profile, Result},
    tuya::{self, Command, Hsv, Mode, Status, Tone},
};
use controls::Controls;
use design::*;
use eframe::egui::{self, Color32, RichText, Ui, vec2};
use setup::Setup;
use std::time::{Duration, Instant};
use worker::{Job, Reply, Worker};

const REFRESH: Duration = Duration::from_secs(45);

pub fn run() -> Result<()> {
    #[cfg(windows)]
    let Some(primary) = instance::acquire()
        .map_err(|_| "Não foi possível iniciar ou ativar a janela nesta sessão do Windows.")?
    else {
        return Ok(());
    };
    #[cfg(windows)]
    let activation = primary.message;

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Lâmpada do quarto")
        .with_inner_size([472.0, 674.0])
        .with_min_inner_size([360.0, 460.0]);
    if let Ok(icon) = image::load_from_memory(include_bytes!("../assets/lampada.ico")) {
        let rgba = icon.to_rgba8();
        viewport = viewport.with_icon(egui::IconData {
            width: rgba.width(),
            height: rgba.height(),
            rgba: rgba.into_raw(),
        });
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Lâmpada do quarto",
        options,
        Box::new(move |cc| {
            #[cfg(windows)]
            tray::install(cc, activation)?;
            Ok(Box::new(LampApp::new(&cc.egui_ctx)))
        }),
    )
    .map_err(|_| "Não foi possível abrir a janela. Verifique o driver de vídeo e tente novamente.")
}

struct LampApp {
    worker: Result<Worker>,
    pending: Option<&'static str>,
    profile: Option<Profile>,
    setup: Option<Setup>,
    controls: Controls,
    last_sync: Option<Instant>,
    error: Option<&'static str>,
}

impl LampApp {
    fn new(ctx: &egui::Context) -> Self {
        style(ctx);
        let mut app = Self {
            worker: Worker::start(ctx),
            pending: None,
            profile: None,
            setup: None,
            controls: Controls::default(),
            last_sync: None,
            error: None,
        };
        app.start(Job::Load);
        app
    }

    fn start(&mut self, job: Job) {
        if self.pending.is_some() {
            return;
        }
        let label = match &job {
            Job::Load => "Abrindo perfil…",
            Job::Import | Job::Snapshot(_) => "Aguardando arquivo…",
            Job::Verify(_) => "Testando conexão…",
            Job::Control(_, Command::Status) => "Consultando…",
            Job::Control(_, Command::Power(true)) => "Ligando…",
            Job::Control(_, Command::Power(false)) => "Desligando…",
            Job::Control(_, _) => "Aplicando…",
        };
        match self
            .worker
            .as_ref()
            .map_err(|e| *e)
            .and_then(|worker| worker.send(job))
        {
            Ok(()) => {
                self.pending = Some(label);
                if let Some(form) = &mut self.setup {
                    form.error = None;
                }
            }
            Err(error) => self.fail(error),
        }
    }

    fn send(&mut self, cmd: Command) {
        if let Some(p) = &self.profile {
            self.start(Job::Control(p.clone(), cmd));
        }
    }

    fn fail(&mut self, error: &'static str) {
        if let Some(form) = &mut self.setup {
            form.error = Some(error);
        } else {
            self.error = Some(error);
        }
    }

    fn receive(&mut self, ctx: &egui::Context) {
        if self.pending.is_none() {
            return;
        }
        let response = self.worker.as_ref().map_err(|e| *e).and_then(Worker::poll);
        if matches!(response, Ok(None)) {
            ctx.request_repaint_after(Duration::from_millis(120));
            return;
        }
        self.pending = None;
        match response {
            Ok(Some(Reply::Loaded(Ok(Some(profile))))) => {
                self.profile = Some(profile);
                self.send(Command::Status);
            }
            Ok(Some(Reply::Loaded(result))) => {
                let mut setup = Setup::new(None);
                setup.error = result.err();
                self.setup = Some(setup);
            }
            Ok(Some(Reply::Picked(Ok(Some(profile))))) => {
                self.setup = Some(Setup::new(Some(&profile)));
            }
            Ok(Some(Reply::Verified(Ok(status)))) => {
                if let Some(setup) = self.setup.take() {
                    self.profile = Some(setup.profile);
                    self.controls = Controls::default();
                    self.confirm(Command::Status, status);
                }
            }
            Ok(Some(Reply::State(cmd, Ok(status)))) => self.confirm(cmd, status),
            Ok(Some(Reply::State(_, Err(e)) | Reply::Picked(Err(e)) | Reply::Verified(Err(e))))
            | Err(e) => self.fail(e),
            Ok(Some(Reply::Picked(Ok(None)))) | Ok(None) => {}
        }
    }

    fn confirm(&mut self, cmd: Command, status: Status) {
        self.controls.confirm(cmd, status);
        self.error = None;
        self.last_sync = Some(Instant::now());
    }

    fn dashboard(&mut self, ui: &mut Ui) {
        let idle = self.pending.is_none();
        let elapsed = self.last_sync.map(|t| t.elapsed().as_secs());
        let (label, dot) = if let Some(label) = self.pending {
            (label.to_owned(), ACCENT)
        } else if self.error.is_some() {
            ("Sem confirmação".into(), ERROR)
        } else {
            (
                match elapsed.unwrap_or(0) {
                    0..=4 => "Atualizada agora".into(),
                    s @ 5..=59 => format!("Atualizada há {s} s"),
                    s => format!("Atualizada há {} min", s / 60),
                },
                GREEN,
            )
        };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 98.0);
                ui.label(text("Quarto", 27.0, INK).strong());
                ui.horizontal(|ui| {
                    if idle {
                        let (r, _) = ui.allocate_exact_size(vec2(9.0, 12.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.8, dot);
                    } else {
                        ui.add(egui::Spinner::new().size(12.0).color(dot));
                    }
                    ui.label(text(label, 13.0, MUTED));
                });
            });
            ui.add_enabled_ui(idle && self.profile.is_some(), |ui| {
                if tool(ui, Icon::Refresh, "Atualizar estado (F5)") {
                    self.send(Command::Status);
                }
                if tool(ui, Icon::Settings, "Configurações") {
                    self.setup = Some(Setup::new(self.profile.as_ref()));
                }
            });
        });
        ui.add_space(14.0);
        if let Some(error) = self.error {
            notice(ui, error);
            ui.add_space(10.0);
        }
        if let Some(cmd) = self.controls.show(ui, idle, self.error.is_some()) {
            self.send(cmd);
        }
    }
}

impl eframe::App for LampApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive(ctx);
        #[cfg(windows)]
        if let Some(prompt) = tray::confirmation(_frame) {
            // Consumir Esc antes dos atalhos da prévia e das configurações.
            let choice = close::show(ctx);
            self.draw(ctx, true);
            if let Some(choice) = choice {
                prompt.answer(choice);
                ctx.request_repaint();
            }
            return;
        }
        if self.setup.is_none() && self.pending.is_none() {
            let focused = ctx.input(|i| i.focused);
            let due = self.error.is_none()
                && focused
                && !ctx.input(|i| i.pointer.any_down())
                && self.last_sync.is_some_and(|t| t.elapsed() >= REFRESH);
            if due || ctx.input(|i| i.key_pressed(egui::Key::F5)) {
                self.send(Command::Status);
            }
            if focused {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        }
        self.draw(ctx, false);
    }
}

impl LampApp {
    fn draw(&mut self, ctx: &egui::Context, blocked: bool) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG))
            .show(ctx, |ui| {
                if blocked {
                    // Bloqueia também o primeiro frame, antes do hit test do modal.
                    ui.disable();
                    ui.set_opacity(1.0);
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let width = ui.available_width().min(580.0);
                        ui.vertical_centered(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2(width, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| self.content(ui),
                            );
                        });
                    });
            });
    }

    fn content(&mut self, ui: &mut Ui) {
        let margin = if ui.available_width() < 400.0 { 14 } else { 22 };
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(margin, 18))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if let Some(form) = &mut self.setup {
                    match form.show(ui, self.profile.is_some(), self.pending) {
                        setup::Action::Back => self.setup = None,
                        setup::Action::Start(job) => self.start(job),
                        setup::Action::None => {}
                    }
                } else {
                    self.dashboard(ui);
                }
            });
    }
}
