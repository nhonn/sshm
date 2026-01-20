use crate::model::Host;
use anyhow::{Context, Result};
use std::{
    path::Path,
    process::{Command, Stdio},
};

pub fn connect(host: &Host) -> Result<()> {
    let mut cmd = Command::new("ssh");
    if let Some(port) = host.port {
        cmd.arg("-p").arg(port.to_string());
    }
    if let Some(identity_file) = &host.identity_file {
        if !Path::new(identity_file).exists() {
            eprintln!("Warning: identity file not found: {}", identity_file);
        }
        cmd.arg("-i").arg(identity_file);
    }
    cmd.arg(format!("{}@{}", host.user, host.host));
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    let status = cmd.status().context("Failed to spawn ssh")?;
    if status.success() {
        Ok(())
    } else {
        Err(anyhow::anyhow!("ssh exited with {}", status))
    }
}
