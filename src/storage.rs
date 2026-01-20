use crate::model::{CommandPreset, Host};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize, Deserialize)]
struct HostsFile {
    hosts: Vec<Host>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CommandsFile {
    commands: Vec<CommandPreset>,
}

pub struct HostStore {
    config_dir: PathBuf,
    hosts_path: PathBuf,
    hosts_by_name: BTreeMap<String, Host>,
}

impl HostStore {
    pub fn load_default() -> Result<Self> {
        let config_dir = crate::paths::config_dir()?;
        let hosts_path = crate::paths::hosts_path()?;
        ensure_dir(&config_dir)?;
        if !hosts_path.exists() {
            write_atomic_json(&hosts_path, &HostsFile { hosts: vec![] })?;
        }
        ensure_safe_file(&hosts_path)?;

        let mut store = Self {
            config_dir,
            hosts_path,
            hosts_by_name: BTreeMap::new(),
        };
        store.reload()?;
        Ok(store)
    }

    pub fn reload(&mut self) -> Result<()> {
        let mut f = File::open(&self.hosts_path)?;
        let mut buf = String::new();
        f.read_to_string(&mut buf)?;
        let parsed: HostsFile = serde_json::from_str(&buf).context("Invalid hosts.json")?;
        let mut map = BTreeMap::new();
        for h in parsed.hosts {
            map.insert(h.name.clone(), h);
        }
        self.hosts_by_name = map;
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        ensure_dir(&self.config_dir)?;
        let hosts: Vec<Host> = self.hosts_by_name.values().cloned().collect();
        write_atomic_json(&self.hosts_path, &HostsFile { hosts })?;
        ensure_safe_file(&self.hosts_path)?;
        Ok(())
    }

    pub fn list(&self, tag: Option<&str>) -> Vec<Host> {
        let mut hosts: Vec<Host> = self.hosts_by_name.values().cloned().collect();
        if let Some(t) = tag {
            hosts.retain(|h| {
                h.tags
                    .as_ref()
                    .is_some_and(|tags| tags.iter().any(|x| x == t))
            });
        }
        hosts
    }

    pub fn get(&self, name: &str) -> Option<Host> {
        self.hosts_by_name.get(name).cloned()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.hosts_by_name.contains_key(name)
    }

    pub fn add(&mut self, host: Host) -> std::result::Result<(), String> {
        if self.hosts_by_name.contains_key(&host.name) {
            return Err(format!("Duplicate host name: {}", host.name));
        }
        self.hosts_by_name.insert(host.name.clone(), host);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> Option<Host> {
        self.hosts_by_name.remove(name)
    }
}

pub struct CommandStore {
    config_dir: PathBuf,
    commands_path: PathBuf,
    commands_by_name: BTreeMap<String, CommandPreset>,
}

impl CommandStore {
    pub fn load_default() -> Result<Self> {
        let config_dir = crate::paths::config_dir()?;
        let commands_path = crate::paths::commands_path()?;
        ensure_dir(&config_dir)?;
        if !commands_path.exists() {
            write_atomic_json(&commands_path, &CommandsFile { commands: vec![] })?;
        }
        ensure_safe_file(&commands_path)?;

        let mut store = Self {
            config_dir,
            commands_path,
            commands_by_name: BTreeMap::new(),
        };
        store.reload()?;
        Ok(store)
    }

    pub fn reload(&mut self) -> Result<()> {
        let mut f = File::open(&self.commands_path)?;
        let mut buf = String::new();
        f.read_to_string(&mut buf)?;
        let parsed: CommandsFile = serde_json::from_str(&buf).context("Invalid commands.json")?;
        let mut map = BTreeMap::new();
        for c in parsed.commands {
            map.insert(c.name.clone(), c);
        }
        self.commands_by_name = map;
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        ensure_dir(&self.config_dir)?;
        let commands: Vec<CommandPreset> = self.commands_by_name.values().cloned().collect();
        write_atomic_json(&self.commands_path, &CommandsFile { commands })?;
        ensure_safe_file(&self.commands_path)?;
        Ok(())
    }

    pub fn list(&self) -> Vec<CommandPreset> {
        self.commands_by_name.values().cloned().collect()
    }

    pub fn get(&self, name: &str) -> Option<CommandPreset> {
        self.commands_by_name.get(name).cloned()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.commands_by_name.contains_key(name)
    }

    pub fn add(&mut self, command: CommandPreset) -> std::result::Result<(), String> {
        if self.commands_by_name.contains_key(&command.name) {
            return Err(format!("Duplicate command name: {}", command.name));
        }
        self.commands_by_name.insert(command.name.clone(), command);
        Ok(())
    }

    pub fn upsert(&mut self, command: CommandPreset) {
        self.commands_by_name.insert(command.name.clone(), command);
    }

    pub fn remove(&mut self, name: &str) -> Option<CommandPreset> {
        self.commands_by_name.remove(name)
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn enforces_safe_dir_permissions() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("sshm");
        fs::create_dir_all(&path).unwrap();

        fs::set_permissions(&path, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(ensure_safe_dir(&path).is_err());

        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(ensure_safe_dir(&path).is_ok());
    }

    #[test]
    fn enforces_safe_file_permissions() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("hosts.json");
        {
            let _ = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&path)
                .unwrap();
        }

        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(ensure_safe_file(&path).is_err());

        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(ensure_safe_file(&path).is_ok());
    }

    #[test]
    fn atomic_write_creates_600_file() {
        #[derive(Serialize)]
        struct X {
            a: i32,
        }

        let dir = tempdir().unwrap();
        let path = dir.path().join("x.json");
        write_atomic_json(&path, &X { a: 1 }).unwrap();

        let meta = fs::metadata(&path).unwrap();
        let mode = meta.permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let mut s = String::new();
        File::open(&path).unwrap().read_to_string(&mut s).unwrap();
        assert!(s.contains("\"a\": 1"));
    }
}
