use crate::config::{self, Profile, Result};
use rustuya::tokio::{Device, Event, TuyaError};
use serde_json::{Map, Value, json};
use std::time::Duration;
use tokio::time::timeout;

const CONNECT: Duration = Duration::from_secs(5);
const CONFIRM: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Status,
    Power(bool),
    Brightness(u16),
    // Só escreva o DP22 junto com o tom se o usuário também editou o brilho.
    Temperature(Tone, Option<u16>),
    Color(Hsv),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Warm,
    Cool,
}

impl Tone {
    pub fn value(self) -> u16 {
        match self {
            Self::Warm => 0,
            Self::Cool => 1000,
        }
    }

    pub fn from_value(value: u16) -> Option<Self> {
        match value {
            0 => Some(Self::Warm),
            1000 => Some(Self::Cool),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hsv {
    pub hue: u16,
    pub saturation: u16,
    pub value: u16,
}

impl Hsv {
    fn encode(self) -> String {
        format!("{:04x}{:04x}{:04x}", self.hue, self.saturation, self.value)
    }

    fn decode(color: &str) -> Option<Self> {
        if color.len() != 12 || !color.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }

        let hue = u16::from_str_radix(&color[..4], 16).ok()?;
        let saturation = u16::from_str_radix(&color[4..8], 16).ok()?;
        let value = u16::from_str_radix(&color[8..], 16).ok()?;
        if hue > 360 || saturation > 1000 || value > 1000 {
            return None;
        }

        Some(Self {
            hue: hue % 360,
            saturation,
            value,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    White,
    Color,
    Scene,
    Music,
}

impl Mode {
    fn decode(value: &str) -> Option<Self> {
        match value {
            "white" => Some(Self::White),
            "colour" => Some(Self::Color),
            "scene" => Some(Self::Scene),
            "music" => Some(Self::Music),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub power: bool,
    pub brightness: Option<u16>,
    pub temperature: Option<u16>,
    pub color: Option<Hsv>,
    pub mode: Option<Mode>,
}

struct Dps {
    power: String,
    brightness: String,
    temperature: String,
    color: String,
    mode: Option<String>,
}

impl Dps {
    fn new(ids: config::Dps) -> Self {
        Self {
            power: ids.power.to_string(),
            brightness: ids.brightness.to_string(),
            temperature: ids.temperature.to_string(),
            color: ids.color.to_string(),
            mode: (ids.mode != 0).then(|| ids.mode.to_string()),
        }
    }

    fn command(&self, command: Command) -> Map<String, Value> {
        let mut values = Map::new();
        match command {
            Command::Status => {}
            Command::Power(power) => {
                values.insert(self.power.clone(), json!(power));
            }
            Command::Brightness(brightness) => {
                if let Some(mode) = &self.mode {
                    values.insert(mode.clone(), json!("white"));
                }
                values.insert(self.brightness.clone(), json!(brightness));
            }
            Command::Temperature(tone, brightness) => {
                if let Some(mode) = &self.mode {
                    values.insert(mode.clone(), json!("white"));
                }
                values.insert(self.temperature.clone(), json!(tone.value()));
                if let Some(level) = brightness {
                    values.insert(self.brightness.clone(), json!(level));
                }
            }
            Command::Color(color) => {
                if let Some(mode) = &self.mode {
                    values.insert(mode.clone(), json!("colour"));
                }
                values.insert(self.color.clone(), json!(color.encode()));
            }
        }
        values
    }

    fn status(&self, values: &Map<String, Value>) -> Option<Status> {
        Some(Status {
            power: values.get(&self.power)?.as_bool()?,
            brightness: values
                .get(&self.brightness)
                .and_then(Value::as_u64)
                .filter(|value| *value <= 1000)
                .map(|value| value as u16),
            temperature: values
                .get(&self.temperature)
                .and_then(Value::as_u64)
                .filter(|value| *value <= 1000)
                .map(|value| value as u16),
            color: values
                .get(&self.color)
                .and_then(Value::as_str)
                .and_then(Hsv::decode),
            mode: self
                .mode
                .as_ref()
                .and_then(|mode| values.get(mode))
                .and_then(Value::as_str)
                .and_then(Mode::decode),
        })
    }

    fn confirmed(&self, command: Command, status: Status) -> bool {
        match command {
            Command::Status => true,
            Command::Power(power) => status.power == power,
            Command::Brightness(brightness) => {
                status.brightness == Some(brightness)
                    && (self.mode.is_none() || status.mode == Some(Mode::White))
            }
            Command::Temperature(tone, brightness) => {
                status.temperature == Some(tone.value())
                    && (self.mode.is_none() || status.mode == Some(Mode::White))
                    && brightness.is_none_or(|level| status.brightness == Some(level))
            }
            Command::Color(color) => {
                status.color == Some(color)
                    && (self.mode.is_none() || status.mode == Some(Mode::Color))
            }
        }
    }
}

pub fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Não foi possível iniciar o controle local.")
}

impl Command {
    fn validate(self) -> Result<()> {
        match self {
            Self::Temperature(_, None | Some(10..=1000))
            | Self::Brightness(10..=1000)
            | Self::Power(_)
            | Self::Status => Ok(()),
            Self::Brightness(_) | Self::Temperature(_, Some(_)) => {
                Err("O brilho branco deve estar entre 1% e 100%.")
            }
            Self::Color(hsv) if hsv.hue < 360 && hsv.saturation <= 1000 && hsv.value <= 1000 => {
                Ok(())
            }
            Self::Color(_) => Err("Cor fora dos limites HSV da lâmpada."),
        }
    }
}

pub async fn execute(profile: &Profile, command: Command) -> Result<Status> {
    command.validate()?;
    let (ip, version) = profile.validate()?;
    let dps = Dps::new(profile.dps);
    let device = Device::builder(profile.id.clone(), profile.key.as_bytes().to_vec())
        .address(ip.to_string())
        .version(version)
        .connect_timeout(CONNECT)
        .auto_reconnect(false)
        .connect()
        .map_err(|_| "Não foi possível iniciar a conexão Tuya.")?;

    let result = match device.wait_connected(CONNECT).await {
        Ok(()) => timeout(CONFIRM, control(&device, &dps, command))
            .await
            .unwrap_or(Err(
                "Sem confirmação. Confira a chave local, a versão e os DPs antes de repetir.",
            )),
        Err(TuyaError::Core(_)) => {
            Err("A autenticação falhou. Confira a chave local e a versão Tuya.")
        }
        Err(_) => Err("Sem conexão. Confira a energia da lâmpada, a rede Wi-Fi e o IP local."),
    };
    let _ = timeout(Duration::from_secs(1), device.close()).await;
    result
}

async fn control(device: &Device, dps: &Dps, command: Command) -> Result<Status> {
    let mut events = device.listener();
    let values = dps.command(command);
    if !values.is_empty() {
        device
            .set_dps(Value::Object(values))
            .await
            .map_err(|_| "Falha ao enviar o comando. Atualize o estado.")?;
    }
    device
        .query()
        .await
        .map_err(|_| "Falha ao consultar a lâmpada.")?;

    // O ACK pode conter só o DP20. Dê tempo para a consulta trazer os
    // demais campos, sem considerar dados de uma operação anterior.
    let mut observed = Map::new();
    let mut grace = None;
    loop {
        let event = if let Some(deadline) = grace {
            match tokio::time::timeout_at(deadline, events.recv()).await {
                Ok(event) => event,
                Err(_) => break,
            }
        } else {
            events.recv().await
        };
        let message = match event {
            Some(Event::Frame(message)) => message,
            Some(Event::Lagged(_)) => return Err("Respostas incompletas. Atualize o estado."),
            None => break,
        };
        if message.retcode.is_some_and(|code| code != 0) {
            return Err("A lâmpada recusou a solicitação. Confira o modo e os DPs.");
        }
        let Ok(payload) = serde_json::from_slice::<Value>(&message.payload) else {
            continue;
        };
        merge_dps(&mut observed, &payload);
        if let Some(status) = dps.status(&observed).filter(|s| dps.confirmed(command, *s)) {
            if (dps.mode.is_none() || status.mode.is_some())
                && status.brightness.is_some()
                && status.temperature.is_some()
                && status.color.is_some()
            {
                return Ok(status);
            }
            grace.get_or_insert_with(|| tokio::time::Instant::now() + Duration::from_millis(200));
        } else {
            grace = None;
        }
    }
    dps.status(&observed)
        .filter(|s| dps.confirmed(command, *s))
        .ok_or("Conexão encerrada sem confirmação. Atualize o estado.")
}

fn merge_dps(observed: &mut Map<String, Value>, payload: &Value) {
    // O envelope depende da versão do protocolo.
    for values in [&payload["dps"], &payload["data"]["dps"]] {
        if let Some(values) = values.as_object() {
            observed.extend(values.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standard_dps() -> Dps {
        Dps::new(config::Dps::default())
    }

    #[test]
    fn builds_standard_lighting_commands() {
        let dps = standard_dps();
        assert_eq!(
            json!(dps.command(Command::Power(true))),
            json!({"20": true})
        );
        assert_eq!(
            json!(dps.command(Command::Brightness(10))),
            json!({"21": "white", "22": 10})
        );
        let red = Hsv {
            hue: 0,
            saturation: 1000,
            value: 1000,
        };
        assert_eq!(
            json!(dps.command(Command::Color(red))),
            json!({"21": "colour", "24": "000003e803e8"})
        );
        assert_eq!(Hsv::decode("000003E803E8"), Some(red));
        assert_eq!(Hsv::decode("000003e803e9"), None);
    }

    #[test]
    fn confirms_only_reported_dps_across_envelopes() {
        let dps = standard_dps();
        let mut observed = Map::new();
        merge_dps(&mut observed, &json!({"dps": {"20": true, "22": 100}}));
        assert!(!dps.confirmed(Command::Brightness(500), dps.status(&observed).unwrap()));

        merge_dps(
            &mut observed,
            &json!({"data": {"dps": {"21": "white", "22": 500}}}),
        );
        let status = dps.status(&observed).unwrap();
        assert!(dps.confirmed(Command::Brightness(500), status));
        assert!(status.power);
        assert!(status.color.is_none());
    }

    #[test]
    fn commands_reject_values_outside_the_device_range() {
        for n in [0, 9, 1001] {
            assert!(Command::Brightness(n).validate().is_err());
        }
        for n in [10, 555, 1000] {
            assert!(Command::Brightness(n).validate().is_ok());
        }
        assert!(
            Command::Color(Hsv {
                hue: 360,
                saturation: 1000,
                value: 1000
            })
            .validate()
            .is_err()
        );
        assert!(Hsv::decode("zzzz03e803e8").is_none());
        assert!(Hsv::decode("016803e803e8").is_some_and(|hsv| hsv.hue == 0));
        assert!(Hsv::decode("016903e803e8").is_none());
    }

    #[test]
    fn matches_power_and_color_only_on_evidence() {
        let dps = standard_dps();
        let mut observed = Map::new();
        let color = Hsv::decode("00f003e80190").unwrap();
        let cmd = Command::Color(color);
        assert!(dps.command(Command::Status).is_empty());
        assert_eq!(
            json!(dps.command(Command::Power(false))),
            json!({"20":false})
        );
        assert_eq!(
            json!(dps.command(cmd)),
            json!({"21":"colour","24":"00f003e80190"})
        );
        merge_dps(
            &mut observed,
            &json!({"dps":{"21":"white","24":color.encode()}}),
        );
        assert!(dps.status(&observed).is_none());
        merge_dps(&mut observed, &json!({"dps":{"20":false}}));
        let report = dps.status(&observed).unwrap();
        assert!(!dps.confirmed(cmd, report));
        assert!(!dps.confirmed(Command::Power(true), report));
        merge_dps(&mut observed, &json!({"data":{"dps":{"21":"colour"}}}));
        assert!(dps.confirmed(cmd, dps.status(&observed).unwrap()));
    }

    #[test]
    fn temperature_switches_to_white_and_leaves_power_and_brightness_untouched() {
        let dps = standard_dps();
        for (tone, n) in [(Tone::Warm, 0), (Tone::Cool, 1000)] {
            let cmd = Command::Temperature(tone, None);
            assert_eq!(json!(dps.command(cmd)), json!({"21":"white","23":n}));
            let mut observed = Map::new();
            merge_dps(
                &mut observed,
                &json!({"dps":{"20":false,"21":"colour","22":457,"23":n}}),
            );
            assert!(!dps.confirmed(cmd, dps.status(&observed).unwrap()));
            merge_dps(&mut observed, &json!({"data":{"dps":{"21":"white"}}}));
            let status = dps.status(&observed).unwrap();
            assert!(dps.confirmed(cmd, status));
            assert_eq!(status.brightness, Some(457));
            assert!(!status.power);
            for invalid in [
                json!(1000 - n),
                json!(-1),
                json!(1001),
                json!("0"),
                Value::Null,
            ] {
                observed.insert("23".into(), invalid);
                assert!(!dps.confirmed(cmd, dps.status(&observed).unwrap()));
            }
        }
    }

    #[test]
    fn changing_both_white_controls_requires_both_confirmations() {
        let dps = standard_dps();
        let cmd = Command::Temperature(Tone::Warm, Some(470));
        assert_eq!(
            json!(dps.command(cmd)),
            json!({"21":"white","22":470,"23":0})
        );
        let mut observed = Map::new();
        merge_dps(
            &mut observed,
            &json!({"dps":{"20":true,"21":"white","23":0}}),
        );
        assert!(!dps.confirmed(cmd, dps.status(&observed).unwrap()));
        merge_dps(&mut observed, &json!({"dps":{"22":470}}));
        assert!(dps.confirmed(cmd, dps.status(&observed).unwrap()));
        assert!(
            Command::Temperature(Tone::Cool, Some(9))
                .validate()
                .is_err()
        );
    }

    #[test]
    fn respects_custom_dps_and_disabled_mode() {
        let dps = Dps::new(config::Dps {
            power: 1,
            mode: 0,
            brightness: 3,
            temperature: 4,
            color: 5,
        });
        assert_eq!(
            json!(dps.command(Command::Temperature(Tone::Cool, None))),
            json!({"4":1000})
        );
        let cmd = Command::Brightness(300);
        let values = dps.command(cmd);
        assert_eq!(json!(values), json!({"3":300}));
        let mut observed = dps.command(Command::Power(true));
        observed.extend(values);
        assert!(dps.confirmed(cmd, dps.status(&observed).unwrap()));
    }
}
