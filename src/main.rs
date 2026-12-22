#![cfg_attr(windows, windows_subsystem = "windows")]

mod config;
mod gui;
mod tuya;

use config::Profile;
use std::{env, path::Path, process::ExitCode};
use tuya::Command;

const HELP: &str = "Controle da lâmpada

  controle-lampada [--gui]         Abre a interface gráfica
  controle-lampada on|off|status   Retorna on ou off após confirmação
  controle-lampada importar <devices.json> [snapshot.json]

A importação inicial protege o perfil na conta atual do Windows.
Para substituir o perfil, use Configurações na janela.
No terminal, DEVICE_ID, LOCAL_KEY e IP juntos têm prioridade sobre o perfil.
Com essas três variáveis, as opções são TUYA_VERSION (3.3), TUYA_DP (20),
TUYA_DP_MODE (21, zero desativa), TUYA_DP_BRIGHTNESS (22),
TUYA_DP_TEMPERATURE (23) e TUYA_DP_COLOR (24).";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.is_empty() || (args.len() == 1 && args[0] == "--gui") {
        return match gui::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                #[cfg(windows)]
                rfd::MessageDialog::new()
                    .set_title("Controle da lâmpada")
                    .set_level(rfd::MessageLevel::Error)
                    .set_description(message)
                    .show();
                #[cfg(not(windows))]
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        };
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: sem ponteiros. Mantém a saída da CLI no console que a iniciou.
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    let result = match (args[0].to_str(), &args[1..]) {
        (Some("on"), []) => send(Command::Power(true)),
        (Some("off"), []) => send(Command::Power(false)),
        (Some("status"), []) => send(Command::Status),
        (Some("importar"), [file, rest @ ..]) if rest.len() <= 1 => {
            import(Path::new(file), rest.first().map(Path::new))
        }
        (Some("-h" | "--help"), []) => Ok(HELP),
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Erro: {error}");
            ExitCode::FAILURE
        }
    }
}

fn import(file: &Path, snapshot: Option<&Path>) -> config::Result<&'static str> {
    if Profile::load()?.is_some() {
        return Err("Já existe um perfil. Para substituí-lo, abra Configurações.");
    }
    Profile::import(file, snapshot)?.save()?;
    Ok("Perfil protegido e salvo para esta conta.")
}

fn send(command: Command) -> config::Result<&'static str> {
    let profile = Profile::for_cli()?;
    let status = tuya::runtime()?.block_on(tuya::execute(&profile, command))?;
    Ok(if status.power { "on" } else { "off" })
}
