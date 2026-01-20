use crate::{model::Host, storage::HostStore};
use anyhow::{anyhow, Context, Result};
use security_framework::os::macos::keychain::SecKeychain;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};
use zeroize::{Zeroize, Zeroizing};

#[derive(Debug, Serialize, Deserialize)]
struct SecretsFile {
    entries: BTreeMap<String, SecretRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SecretRef {
    service: String,
    account: String,
}

fn service_name() -> String {
    "sshm".to_string()
}

pub fn prompt_and_set_password(host: &Host) -> Result<()> {
    let password_ref = host_password_ref(host);
    let mut password = rpassword::prompt_password("Password: ")?;
    let password_bytes = Zeroizing::new(password.as_bytes().to_vec());
    password.zeroize();
    let kc = SecKeychain::default_for_domain(
        security_framework::os::macos::keychain::SecPreferencesDomain::User,
    )?;
    kc.set_generic_password(&service_name(), &password_ref, &password_bytes)?;
    upsert_secrets_file(
        &password_ref,
        &SecretRef {
            service: service_name(),
            account: password_ref.clone(),
        },
    )?;
    let mut store = HostStore::load_default()?;
    let mut current = store
        .get(&host.name)
        .ok_or_else(|| anyhow!("Host not found: {}", host.name))?;
    current.password_ref = Some(password_ref);
    store.remove(&host.name);
    store.add(current).map_err(|e| anyhow!(e))?;
    store.save()?;
    Ok(())
}

pub fn clear_password(host: &Host) -> Result<()> {
    let Some(password_ref) = &host.password_ref else {
        return Ok(());
    };
    let kc = SecKeychain::default_for_domain(
        security_framework::os::macos::keychain::SecPreferencesDomain::User,
    )?;
    if let Ok((_pw, item)) = kc.find_generic_password(&service_name(), password_ref) {
        item.delete();
    }
    remove_secret_ref(password_ref)?;
    let mut store = HostStore::load_default()?;
    let mut current = store
        .get(&host.name)
        .ok_or_else(|| anyhow!("Host not found: {}", host.name))?;
    current.password_ref = None;
    store.remove(&host.name);
    store.add(current).map_err(|e| anyhow!(e))?;
    store.save()?;
    Ok(())
}

#[allow(dead_code)]
pub fn get_password(host: &Host) -> Result<Option<Zeroizing<Vec<u8>>>> {
    let Some(password_ref) = &host.password_ref else {
        return Ok(None);
    };
    let kc = SecKeychain::default_for_domain(
        security_framework::os::macos::keychain::SecPreferencesDomain::User,
    )?;
    let (pw, _item) = kc
        .find_generic_password(&service_name(), password_ref)
        .with_context(|| format!("Password not found for {}", host.name))?;
    Ok(Some(Zeroizing::new(pw.to_vec())))
}

fn host_password_ref(host: &Host) -> String {
    format!("host:{}", host.name)
}

fn upsert_secrets_file(key: &str, sr: &SecretRef) -> Result<()> {
    let path = crate::paths::secrets_path()?;
    ensure_dir(path.parent().unwrap())?;
    let mut current = read_secrets_file(&path)?;
    current.entries.insert(key.to_string(), sr.clone());
    write_atomic_json(&path, &current)?;
    ensure_safe_file(&path)?;
    Ok(())
}

fn remove_secret_ref(key: &str) -> Result<()> {
    let path = crate::paths::secrets_path()?;
    if !path.exists() {
        return Ok(());
    }
    let mut current = read_secrets_file(&path)?;
    current.entries.remove(key);
    write_atomic_json(&path, &current)?;
    ensure_safe_file(&path)?;
    Ok(())
}

fn read_secrets_file(path: &Path) -> Result<SecretsFile> {
    if !path.exists() {
        return Ok(SecretsFile {
            entries: BTreeMap::new(),
        });
    }
    ensure_safe_file(path)?;
    let mut f = File::open(path)?;
    let mut buf = String::new();
    f.read_to_string(&mut buf)?;
    let parsed: SecretsFile = serde_json::from_str(&buf).context("Invalid secrets.json")?;
    Ok(parsed)
}

fn ensure_dir(dir: &Path) -> Result<()> {
    if dir.exists() {
        ensure_safe_dir(dir)?;
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

fn ensure_safe_dir(dir: &Path) -> Result<()> {
    let meta = fs::metadata(dir)?;
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(anyhow!(
            "Unsafe permissions on config directory {} (mode {:o}); expected 700",
            dir.display(),
            mode
        ));
    }
    Ok(())
}

fn ensure_safe_file(path: &Path) -> Result<()> {
    let meta = fs::metadata(path)?;
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(anyhow!(
            "Unsafe permissions on {} (mode {:o}); expected 600",
            path.display(),
            mode
        ));
    }
    Ok(())
}

fn write_atomic_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| anyhow!("Invalid path: {}", path.display()))?;
    let tmp_path = dir.join(format!(
        ".{}.tmp",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("file")
    ));
    let data = serde_json::to_vec_pretty(value)?;

    {
        let mut f = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&tmp_path)?;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))?;
        f.write_all(&data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp_path, path)?;
    let dir_f = File::open(dir)?;
    dir_f.sync_all()?;
    Ok(())
}
