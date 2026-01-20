use anyhow::{anyhow, Result};
use std::{env, path::PathBuf};

pub fn config_dir() -> Result<PathBuf> {
    let home = env::var_os("HOME").ok_or_else(|| anyhow!("HOME is not set"))?;
    Ok(PathBuf::from(home).join(".config").join("sshm"))
}

pub fn hosts_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("hosts.json"))
}

pub fn secrets_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("secrets.json"))
}

pub fn commands_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("commands.json"))
}
