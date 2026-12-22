use rustuya::tokio::Version;
use serde::{Deserialize, Serialize};
use std::{env, fs, io::Read, net::IpAddr, path::Path};
use zeroize::{Zeroize, Zeroizing};

#[cfg(windows)]
#[path = "vault.rs"]
mod vault;

pub type Result<T> = std::result::Result<T, &'static str>;
const INVALID_FILE: &str = "Arquivo inválido. Escolha um JSON do TinyTuya com uma lâmpada.";
const NO_PROFILE: &str = "Abra o aplicativo para configurar a lâmpada nesta conta.";

// Nunca derive Debug para o perfil ou devolva o conteúdo do JSON em erros.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub key: String,
    pub ip: String,
    pub version: String,
    pub dps: Dps,
}

impl Drop for Profile {
    fn drop(&mut self) {
        self.key.zeroize();
        self.id.zeroize();
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dps {
    pub power: u32,
    pub mode: u32,
    pub brightness: u32,
    #[serde(default = "temperature_dp")]
    pub temperature: u32,
    pub color: u32,
}

// Perfis criados antes do suporte a temperatura continuam válidos.
fn temperature_dp() -> u32 {
    23
}

impl Default for Dps {
    fn default() -> Self {
        Self {
            power: 20,
            mode: 21,
            brightness: 22,
            temperature: temperature_dp(),
            color: 24,
        }
    }
}

impl Dps {
    fn validate(self) -> Result<()> {
        let ids = [
            self.power,
            self.brightness,
            self.temperature,
            self.color,
            self.mode,
        ];
        if ids[..4].contains(&0) || ids.iter().enumerate().any(|(i, dp)| ids[..i].contains(dp)) {
            return Err("Use DPs distintos e positivos. Apenas TUYA_DP_MODE pode ser zero.");
        }
        Ok(())
    }
}

impl Profile {
    pub fn blank() -> Self {
        Self {
            version: "3.3".into(),
            id: String::new(),
            key: String::new(),
            ip: String::new(),
            dps: Dps::default(),
        }
    }

    pub fn credentials(&self) -> Result<()> {
        if self.id.is_empty()
            || self.id.len() > 64
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("Confira o ID do dispositivo Tuya.");
        }
        if self.key.len() != 16
            || self.key.trim().is_empty()
            || self.key.chars().any(char::is_control)
        {
            return Err("A chave local da lâmpada deve ter 16 bytes.");
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(IpAddr, Version)> {
        self.credentials()?;
        let ip = self
            .ip
            .trim()
            .parse()
            .map_err(|_| "Informe o IP local da lâmpada.")?;
        let local = match ip {
            IpAddr::V4(ip) => ip.is_private() || ip.is_link_local(),
            IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local(),
        };
        if !local {
            return Err("Use um IP de rede local. Endereços públicos não são aceitos.");
        }
        let version = Version::parse(&self.version)
            .filter(|version| *version != Version::Auto)
            .ok_or("Escolha uma versão Tuya de 3.1 a 3.5.")?;
        self.dps.validate()?;
        Ok((ip, version))
    }

    // A GUI só usa o cofre do usuário. Não procurar arquivos em diretórios
    // de trabalho ou ao lado do EXE, que podem vir de terceiros.
    pub fn load() -> Result<Option<Self>> {
        #[cfg(windows)]
        {
            let Some(bytes) = vault::load()? else {
                return Ok(None);
            };
            let profile: Self = serde_json::from_slice(&bytes)
                .map_err(|_| "Perfil inválido. Importe o cadastro novamente.")?;
            profile.validate()?;
            Ok(Some(profile))
        }
        #[cfg(not(windows))]
        {
            Self::from_env()
        }
    }

    pub fn save(&self) -> Result<()> {
        self.validate()?;
        #[cfg(windows)]
        {
            let data = Zeroizing::new(
                serde_json::to_vec(self).map_err(|_| "Não foi possível preparar o perfil.")?,
            );
            vault::save(&data)
        }
        #[cfg(not(windows))]
        Err("O armazenamento protegido está disponível no Windows.")
    }

    pub fn for_cli() -> Result<Self> {
        if let Some(profile) = Self::from_env()? {
            return Ok(profile);
        }
        Self::load()?.ok_or(NO_PROFILE)
    }

    fn from_env() -> Result<Option<Self>> {
        Self::from_vars(|name| match env::var(name) {
            Ok(value) => Ok(Some(value)),
            Err(env::VarError::NotPresent) => Ok(None),
            Err(_) => Err("Variável de ambiente inválida."),
        })
    }

    fn from_vars(get: impl Fn(&str) -> Result<Option<String>>) -> Result<Option<Self>> {
        let (id, key, ip) = (get("DEVICE_ID")?, get("LOCAL_KEY")?, get("IP")?);
        if id.is_none() && key.is_none() && ip.is_none() {
            return Ok(None);
        }
        let (Some(id), Some(key), Some(ip)) = (id, key, ip) else {
            return Err(
                "Defina DEVICE_ID, LOCAL_KEY e IP juntos ou remova os três para usar o perfil.",
            );
        };
        let dp = |name, default| -> Result<u32> {
            match get(name)? {
                Some(value) => value.parse().map_err(|_| "Identificador de DP inválido."),
                None => Ok(default),
            }
        };
        let defaults = Dps::default();
        let profile = Self {
            id,
            key,
            ip,
            version: get("TUYA_VERSION")?.unwrap_or_else(|| "3.3".into()),
            dps: Dps {
                power: dp("TUYA_DP", defaults.power)?,
                mode: dp("TUYA_DP_MODE", defaults.mode)?,
                brightness: dp("TUYA_DP_BRIGHTNESS", defaults.brightness)?,
                temperature: dp("TUYA_DP_TEMPERATURE", defaults.temperature)?,
                color: dp("TUYA_DP_COLOR", defaults.color)?,
            },
        };
        profile.validate()?;
        Ok(Some(profile))
    }

    // Permite completar o IP na tela antes de validar e salvar.
    pub fn import(devices: &Path, snapshot: Option<&Path>) -> Result<Self> {
        let mut records = records(&read_limited(devices, 4 * 1024 * 1024)?)?;
        if records.len() != 1 {
            return Err(
                "Importe um arquivo com uma única lâmpada ou preencha os campos manualmente.",
            );
        }
        let record = records.remove(0);
        let mut profile = Self::blank();
        profile.id = record.id;
        profile.key = record.key.ok_or("O cadastro não contém a chave local.")?;
        profile.credentials()?;
        profile.ip = record.ip.unwrap_or_default();
        profile.version = version_text(record.version)?;
        if let Some(snapshot) = snapshot {
            profile.apply_snapshot(snapshot)?;
        }
        Ok(profile)
    }

    pub fn apply_snapshot(&mut self, file: &Path) -> Result<()> {
        let mut matching = records(&read_limited(file, 4 * 1024 * 1024)?)?
            .into_iter()
            .filter(|d| d.id == self.id);
        let Some(record) = matching.next() else {
            return Err("O snapshot não contém o ID desta lâmpada.");
        };
        if matching.next().is_some() {
            return Err("ID duplicado no snapshot. Confira o arquivo.");
        }
        let ip = record.ip.ok_or("O snapshot não contém o IP da lâmpada.")?;
        if record.version.is_some() {
            self.version = version_text(record.version)?;
        }
        self.ip = ip;
        Ok(())
    }
}

#[derive(Deserialize)]
struct Record {
    #[serde(alias = "device_id")]
    id: String,
    #[serde(default, alias = "local_key")]
    key: Option<String>,
    ip: Option<String>,
    #[serde(alias = "ver")]
    version: Option<serde_json::Value>,
}

fn version_text(version: Option<serde_json::Value>) -> Result<String> {
    use serde_json::Value;
    let version = match version {
        None => return Ok("3.3".into()),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s,
        _ => return Err("Versão Tuya inválida no arquivo."),
    };
    Version::parse(&version)
        .filter(|v| *v != Version::Auto)
        .map(|v| v.as_str().to_owned())
        .ok_or("Versão Tuya inválida no arquivo.")
}

fn records(data: &[u8]) -> Result<Vec<Record>> {
    #[derive(Deserialize)]
    struct Snapshot {
        devices: Vec<Record>,
    }
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    match data.iter().find(|b| !b.is_ascii_whitespace()) {
        Some(b'[') => serde_json::from_slice(data).map_err(|_| INVALID_FILE),
        Some(b'{') => serde_json::from_slice::<Snapshot>(data)
            .map(|snapshot| snapshot.devices)
            .map_err(|_| INVALID_FILE),
        _ => Err(INVALID_FILE),
    }
}

fn read_limited(file: &Path, limit: u64) -> Result<Zeroizing<Vec<u8>>> {
    let file =
        fs::File::open(file).map_err(|_| "Não foi possível abrir o arquivo. Confira o acesso.")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= limit)
    {
        return Err("Selecione um arquivo regular dentro do limite de tamanho.");
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Falha ao ler o arquivo.")?;
    if bytes.len() as u64 > limit {
        return Err("Arquivo grande demais.");
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Profile {
        let mut p = Profile::blank();
        p.id = "fake_device".into();
        p.key = "x".repeat(16);
        p.ip = "192.168.0.2".into();
        p
    }

    #[test]
    fn validation_and_errors_do_not_reveal_credentials() {
        let mut p = example();
        assert_eq!(p.validate().unwrap().1, Version::V3_3);
        p.key.push('!');
        let error = p.validate().unwrap_err();
        assert!(!error.contains(&p.key) && !error.contains(&p.id));
        for ip in [
            "",
            "not-an-ip",
            "192.168.0.1:123",
            "8.8.8.8",
            "127.0.0.1",
            "::",
        ] {
            p = example();
            p.ip = ip.into();
            assert!(p.validate().is_err());
        }
        p = example();
        p.version = "auto".into();
        assert!(p.validate().is_err());
        p = example();
        p.id.clear();
        assert!(p.validate().is_err());
    }

    #[test]
    fn reads_earlier_profile_with_default_temperature_dp() {
        let dps: Dps =
            serde_json::from_str(r#"{"power":20,"mode":21,"brightness":22,"color":24}"#).unwrap();
        assert_eq!(dps.temperature, 23);
        assert!(
            Dps {
                temperature: 22,
                ..dps
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn rejects_conflicting_and_zero_dps() {
        let mut dps = Dps::default();
        dps.mode = dps.color;
        assert!(dps.validate().is_err());
        dps.mode = 0;
        assert!(dps.validate().is_ok());
        dps.power = 0;
        assert!(dps.validate().is_err());
    }

    #[test]
    fn cli_never_mixes_incomplete_environment_with_vault() {
        assert!(Profile::from_vars(|_| Ok(None)).unwrap().is_none());
        assert!(Profile::from_vars(|k| Ok((k == "IP").then(|| example().ip.clone()))).is_err());
        let p = Profile::from_vars(|k| {
            Ok(match k {
                "DEVICE_ID" => Some("test".into()),
                "LOCAL_KEY" => Some("x".repeat(16)),
                "IP" => Some("10.1.1.9".into()),
                "TUYA_DP_MODE" => Some("0".into()),
                _ => None,
            })
        })
        .unwrap()
        .unwrap();
        assert_eq!(p.dps.mode, 0);
    }

    #[test]
    fn import_matches_by_id_and_never_takes_snapshot_key() {
        let dir = env::temp_dir().join(format!("lamp-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let a = dir.join("a");
        let b = dir.join("b");
        fs::write(
            &a,
            format!(r#"[{{"id":"lamp","key":"{}"}}]"#, "x".repeat(16)),
        )
        .unwrap();
        fs::write(&b, r#"{"devices":[{"id":"other","ip":"10.1.1.1"}]}"#).unwrap();
        assert!(Profile::import(&a, Some(&b)).is_err());
        fs::write(
            &b,
            r#"{"devices":[{"id":"other"},{"id":"lamp","ip":"10.1.1.2","ver":3.4,"key":""}]}"#,
        )
        .unwrap();
        let p = Profile::import(&a, Some(&b)).unwrap();
        assert_eq!(p.validate().unwrap().1, Version::V3_4);
        assert!(p.ip == "10.1.1.2" && p.key == "x".repeat(16));
        fs::write(&a, r#"[{"id":"one"},{"id":"two"}]"#).unwrap();
        assert!(Profile::import(&a, None).is_err());
        assert!(read_limited(&a, 10).is_err());
        fs::remove_file(a).unwrap();
        fs::remove_file(b).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn malformed_json_and_duplicate_fields_are_rejected() {
        assert!(records(br#"[{"id":"one","key":"secret","key":"other"}]"#).is_err());
        assert!(records(b"not json").is_err());
        assert!(records(b"\xef\xbb\xbf []").unwrap().is_empty());
    }
}
