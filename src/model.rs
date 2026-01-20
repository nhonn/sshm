use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub host: String,
    pub user: String,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
    pub password_ref: Option<String>,
    pub tags: Option<Vec<String>>,
    pub created_at: DateTime<Utc>,
}

impl Host {
    pub fn new(
        name: String,
        host: String,
        user: String,
        port: Option<u16>,
        identity_file: Option<String>,
        password_ref: Option<String>,
        tags: Option<Vec<String>>,
    ) -> Result<Self> {
        if name.trim().is_empty() {
            return Err(anyhow!("name is required"));
        }
        if host.trim().is_empty() {
            return Err(anyhow!("host is required"));
        }
        if user.trim().is_empty() {
            return Err(anyhow!("user is required"));
        }
        if let Some(p) = port {
            if p == 0 {
                return Err(anyhow!("port must be between 1 and 65535"));
            }
        }
        Ok(Self {
            name,
            host,
            user,
            port,
            identity_file,
            password_ref,
            tags,
            created_at: Utc::now(),
        })
    }

    pub fn port_or_default(&self) -> u16 {
        self.port.unwrap_or(22)
    }

    pub fn searchable_text(&self) -> String {
        let mut out = format!("{} {} {}", self.name, self.host, self.user);
        if let Some(tags) = &self.tags {
            for t in tags {
                out.push(' ');
                out.push_str(t);
            }
        }
        out
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandPreset {
    pub name: String,
    pub cli: String,
    pub created_at: DateTime<Utc>,
}

impl CommandPreset {
    pub fn new(name: String, cli: String) -> Result<Self> {
        if name.trim().is_empty() {
            return Err(anyhow!("name is required"));
        }
        if cli.trim().is_empty() {
            return Err(anyhow!("cli is required"));
        }
        Ok(Self {
            name,
            cli,
            created_at: Utc::now(),
        })
    }

    pub fn searchable_text(&self) -> String {
        format!("{} {}", self.name, self.cli)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_new_validates_required_fields() {
        assert!(Host::new(
            "".to_string(),
            "example.com".to_string(),
            "root".to_string(),
            None,
            None,
            None,
            None
        )
        .is_err());
        assert!(Host::new(
            "a".to_string(),
            "".to_string(),
            "root".to_string(),
            None,
            None,
            None,
            None
        )
        .is_err());
        assert!(Host::new(
            "a".to_string(),
            "example.com".to_string(),
            "".to_string(),
            None,
            None,
            None,
            None
        )
        .is_err());
    }

    #[test]
    fn host_json_roundtrip() {
        let host = Host::new(
            "prod-api".to_string(),
            "1.2.3.4".to_string(),
            "ubuntu".to_string(),
            Some(2222),
            Some("/tmp/id_ed25519".to_string()),
            Some("host:prod-api".to_string()),
            Some(vec!["prod".to_string(), "aws".to_string()]),
        )
        .unwrap();

        let json = serde_json::to_string(&host).unwrap();
        let parsed: Host = serde_json::from_str(&json).unwrap();
        assert_eq!(host, parsed);
    }

    #[test]
    fn command_preset_new_validates_required_fields() {
        assert!(CommandPreset::new("".to_string(), "/bin/echo hi".to_string()).is_err());
        assert!(CommandPreset::new("hi".to_string(), "".to_string()).is_err());
    }

    #[test]
    fn command_preset_json_roundtrip() {
        let preset =
            CommandPreset::new("hello".to_string(), "/bin/echo hello".to_string()).unwrap();
        let json = serde_json::to_string(&preset).unwrap();
        let parsed: CommandPreset = serde_json::from_str(&json).unwrap();
        assert_eq!(preset, parsed);
    }
}
