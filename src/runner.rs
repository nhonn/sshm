use anyhow::{anyhow, Context, Result};
use std::process::{Command, ExitStatus, Stdio};

pub fn run_cli(cli: &str) -> Result<ExitStatus> {
    let argv = shell_words::split(cli).context("Invalid CLI string")?;
    let program = argv.first().ok_or_else(|| anyhow!("cli is empty"))?;
    let mut cmd = Command::new(program);
    if argv.len() > 1 {
        cmd.args(&argv[1..]);
    }
    cmd.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    let status = cmd
        .status()
        .with_context(|| format!("Failed to spawn {}", program))?;
    if status.success() {
        Ok(status)
    } else {
        Err(anyhow!("command exited with {}", status))
    }
}

