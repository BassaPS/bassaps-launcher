use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;

const ENTROPY_LABEL: &[u8] = b"BASSAPS-Launcher-Session-Vault-v1";

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("encryption error: {0}")]
    Crypto(String),
    #[error("invalid utf-8 payload")]
    InvalidUtf8,
}

pub fn vault_file_path(base_dir: &Path) -> PathBuf {
    base_dir.join("credentials.bin")
}

pub fn save_secret(base_dir: &Path, secret: &str) -> Result<(), VaultError> {
    fs::create_dir_all(base_dir)?;
    let protected = protect_bytes(secret.as_bytes())?;
    let target = vault_file_path(base_dir);
    let tmp = base_dir.join(format!("credentials.bin.tmp.{}", Uuid::new_v4()));
    fs::write(&tmp, protected)?;

    if target.exists() {
        if fs::rename(&tmp, &target).is_err() {
            let _ = fs::remove_file(&target);
            fs::rename(&tmp, &target)?;
        }
    } else {
        fs::rename(&tmp, &target)?;
    }
    Ok(())
}

pub fn load_secret(base_dir: &Path) -> Result<Option<String>, VaultError> {
    let path = vault_file_path(base_dir);
    if !path.exists() {
        return Ok(None);
    }
    let encrypted = fs::read(&path)?;
    if encrypted.is_empty() {
        return Ok(None);
    }
    let plain = unprotect_bytes(&encrypted)?;
    let text = String::from_utf8(plain).map_err(|_| VaultError::InvalidUtf8)?;
    if text.is_empty() {
        Ok(None)
    } else {
        Ok(Some(text))
    }
}

pub fn clear_secret(base_dir: &Path) -> Result<(), VaultError> {
    let path = vault_file_path(base_dir);
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(windows)]
fn protect_bytes(plain: &[u8]) -> Result<Vec<u8>, VaultError> {
    use std::ptr;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plain.len()).map_err(|_| VaultError::Crypto("input too large".into()))?,
        pbData: plain.as_ptr() as *mut u8,
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: ENTROPY_LABEL.len() as u32,
        pbData: ENTROPY_LABEL.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &input,
            ptr::null(),
            &entropy,
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return Err(VaultError::Crypto("CryptProtectData failed".to_string()));
    }

    let result = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        LocalFree(output.pbData as _);
    }
    Ok(result)
}

#[cfg(windows)]
fn unprotect_bytes(cipher: &[u8]) -> Result<Vec<u8>, VaultError> {
    use std::ptr;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(cipher.len()).map_err(|_| VaultError::Crypto("cipher too large".into()))?,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: ENTROPY_LABEL.len() as u32,
        pbData: ENTROPY_LABEL.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            &entropy,
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return Err(VaultError::Crypto("CryptUnprotectData failed".to_string()));
    }

    let result = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        LocalFree(output.pbData as _);
    }
    Ok(result)
}

#[cfg(not(windows))]
fn protect_bytes(_plain: &[u8]) -> Result<Vec<u8>, VaultError> {
    Err(VaultError::Crypto(
        "DPAPI vault is only supported on Windows".to_string(),
    ))
}

#[cfg(not(windows))]
fn unprotect_bytes(_cipher: &[u8]) -> Result<Vec<u8>, VaultError> {
    Err(VaultError::Crypto(
        "DPAPI vault is only supported on Windows".to_string(),
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn dpapi_roundtrip_encrypts_on_disk() {
        let dir = tempdir().unwrap();
        let sample = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

        save_secret(dir.path(), sample).unwrap();
        let raw_disk = fs::read(vault_file_path(dir.path())).unwrap();
        assert!(!raw_disk.windows(sample.len()).any(|w| w == sample.as_bytes()));

        let loaded = load_secret(dir.path()).unwrap();
        assert_eq!(loaded.as_deref(), Some(sample));

        clear_secret(dir.path()).unwrap();
        assert_eq!(load_secret(dir.path()).unwrap(), None);
    }
}
