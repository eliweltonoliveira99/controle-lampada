//! Perfil DPAPI limitado à conta do Windows, sem cópias em texto aberto.
use super::{Result, read_limited};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};
use zeroize::{Zeroize, Zeroizing};

const WRITE_ERROR: &str =
    "Não foi possível salvar o perfil. Verifique o acesso à pasta LocalAppData.";
const VAULT_ERROR: &str =
    "Não foi possível abrir o perfil nesta conta. Importe o cadastro novamente.";

fn path() -> Result<PathBuf> {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("ControleLampada").join("perfil.dpapi"))
        .ok_or("A pasta LocalAppData desta conta não está disponível.")
}

fn dpapi(input: &[u8], protect: bool) -> Result<Zeroizing<Vec<u8>>> {
    let source = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(|_| VAULT_ERROR)?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut dest = CRYPT_INTEGER_BLOB::default();
    // SAFETY: o buffer de entrada permanece válido durante a chamada síncrona.
    // A DPAPI aloca a saída. Sem LOCAL_MACHINE, ela usa a conta atual.
    let ok = unsafe {
        if protect {
            CryptProtectData(
                &source,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dest,
            )
        } else {
            CryptUnprotectData(
                &source,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dest,
            )
        }
    };
    if ok == 0 || dest.pbData.is_null() {
        return Err(if protect {
            "O Windows não conseguiu proteger o perfil."
        } else {
            VAULT_ERROR
        });
    }
    // SAFETY: a chamada teve sucesso e devolveu cbData bytes sob nossa posse.
    // Apague a memória do sistema antes de liberá-la com LocalFree.
    unsafe {
        let bytes = std::slice::from_raw_parts_mut(dest.pbData, dest.cbData as usize);
        let result = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(dest.pbData.cast());
        Ok(result)
    }
}

pub(super) fn load() -> Result<Option<Zeroizing<Vec<u8>>>> {
    let file = path()?;
    if !file.try_exists().map_err(|_| VAULT_ERROR)? {
        return Ok(None);
    }
    let blob = read_limited(&file, 64 * 1024)?;
    dpapi(&blob, false).map(Some)
}

pub(super) fn save(data: &[u8]) -> Result<()> {
    let blob = dpapi(data, true)?;
    write_atomic(&path()?, &blob)
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().ok_or(WRITE_ERROR)?).map_err(|_| WRITE_ERROR)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp).map_err(|_| WRITE_ERROR)?;
    let write = file.write_all(data).and_then(|()| file.sync_all());
    drop(file);
    if write.and_then(|()| fs::rename(&tmp, path)).is_err() {
        let _ = fs::remove_file(tmp);
        return Err(WRITE_ERROR);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_protection_round_trip_and_corruption() {
        let sample = b"perfil ficticio para testes";
        let mut blob = dpapi(sample, true).unwrap();
        assert!(!blob.windows(sample.len()).any(|w| w == sample));
        assert!(dpapi(&blob, false).unwrap().as_slice() == sample);
        blob[0] ^= 1;
        assert!(dpapi(&blob, false).is_err());
    }

    #[test]
    fn replacement_leaves_only_the_new_file() {
        let path = env::temp_dir().join(format!("controle-lampada-{}.test", std::process::id()));
        write_atomic(&path, b"sample1").unwrap();
        write_atomic(&path, b"sample2").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"sample2");
        fs::remove_file(path).unwrap();
    }
}
