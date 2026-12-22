use super::*;
use std::{sync::mpsc, thread};

pub enum Job {
    Load,
    Import,
    Snapshot(Profile),
    Verify(Profile),
    Control(Profile, Command),
}

pub enum Reply {
    Loaded(Result<Option<Profile>>),
    Picked(Result<Option<Profile>>),
    Verified(Result<Status>),
    State(Command, Result<Status>),
}

pub struct Worker {
    tx: mpsc::SyncSender<Job>,
    rx: mpsc::Receiver<Reply>,
}

const STOPPED: &str = "O controle local foi interrompido. Feche e abra o aplicativo.";

impl Worker {
    pub fn start(ctx: &egui::Context) -> Result<Self> {
        let (tx, jobs) = mpsc::sync_channel(1);
        let (replies, rx) = mpsc::channel();
        let ctx = ctx.clone();
        thread::Builder::new()
            .name("controle-tuya".into())
            .spawn(move || {
                let runtime = tuya::runtime();
                let send = |p: &Profile, cmd| {
                    runtime
                        .as_ref()
                        .map_err(|e| *e)?
                        .block_on(tuya::execute(p, cmd))
                };
                while let Ok(job) = jobs.recv() {
                    let reply = match job {
                        Job::Load => Reply::Loaded(Profile::load()),
                        Job::Import => Reply::Picked(pick(None)),
                        Job::Snapshot(profile) => Reply::Picked(pick(Some(profile))),
                        Job::Verify(profile) => {
                            Reply::Verified(send(&profile, Command::Status).and_then(|status| {
                                profile.save()?;
                                Ok(status)
                            }))
                        }
                        Job::Control(profile, cmd) => Reply::State(cmd, send(&profile, cmd)),
                    };
                    if replies.send(reply).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .map_err(|_| STOPPED)?;
        Ok(Self { tx, rx })
    }

    pub fn send(&self, job: Job) -> Result<()> {
        self.tx.try_send(job).map_err(|_| STOPPED)
    }

    pub fn poll(&self) -> Result<Option<Reply>> {
        match self.rx.try_recv() {
            Ok(reply) => Ok(Some(reply)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(STOPPED),
        }
    }
}

#[cfg(windows)]
fn pick(profile: Option<Profile>) -> Result<Option<Profile>> {
    let name = if profile.is_some() {
        "snapshot.json"
    } else {
        "devices.json"
    };
    let Some(path) = rfd::FileDialog::new()
        .set_title(format!("Selecione {name}"))
        .add_filter("Arquivo JSON", &["json"])
        .pick_file()
    else {
        return Ok(None);
    };
    match profile {
        Some(mut p) => {
            p.apply_snapshot(&path)?;
            Ok(Some(p))
        }
        None => Profile::import(&path, None).map(Some),
    }
}

#[cfg(not(windows))]
fn pick(_: Option<Profile>) -> Result<Option<Profile>> {
    Err("A importação gráfica está disponível no Windows.")
}
