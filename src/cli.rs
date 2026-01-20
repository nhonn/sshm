use crate::{
    storage::{CommandStore, HostStore},
    tui::run_tui,
};
use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "sshm", version, about)]
struct App {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    Connect {
        name: String,
    },
    List {
        #[arg(long)]
        tag: Option<String>,
    },
    Remove {
        name: String,
    },
    Add {
        #[arg(long)]
        name: String,
        #[arg(long)]
        host: String,
        #[arg(long)]
        user: String,
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        identity_file: Option<String>,
        #[arg(long)]
        tag: Vec<String>,
    },
    Cmd {
        #[command(subcommand)]
        command: CmdCommand,
    },
    Password {
        #[command(subcommand)]
        command: PasswordCommand,
    },
}

#[derive(Subcommand, Debug)]
enum CmdCommand {
    Add {
        #[arg(long)]
        name: String,
        #[arg(long)]
        cli: String,
    },
    List,
    Show {
        name: String,
    },
    Set {
        name: String,
        #[arg(long)]
        cli: String,
    },
    Remove {
        name: String,
    },
    Run {
        name: String,
    },
}

#[derive(Subcommand, Debug)]
enum PasswordCommand {
    Set { name: String },
    Clear { name: String },
}

pub fn run() -> Result<()> {
    let app = App::parse();
    match app.command {
        None => run_tui(),
        Some(Command::List { tag }) => {
            let store = HostStore::load_default()?;
            let hosts = store.list(tag.as_deref());
            for host in hosts {
                let port = host.port_or_default();
                let mut line = format!("{}\t{}@{}:{}", host.name, host.user, host.host, port);
                if let Some(tags) = &host.tags {
                    if !tags.is_empty() {
                        line.push('\t');
                        line.push_str(&tags.join(","));
                    }
                }
                println!("{}", line);
            }
            Ok(())
        }
        Some(Command::Connect { name }) => {
            let store = HostStore::load_default()?;
            let host = store
                .get(&name)
                .with_context(|| format!("Host not found: {}", name))?;
            crate::ssh::connect(&host)
        }
        Some(Command::Remove { name }) => {
            let mut store = HostStore::load_default()?;
            store
                .remove(&name)
                .with_context(|| format!("Host not found: {}", name))?;
            store.save()?;
            Ok(())
        }
        Some(Command::Add {
            name,
            host,
            user,
            port,
            identity_file,
            tag,
        }) => {
            let mut store = HostStore::load_default()?;
            let new_host = crate::model::Host::new(
                name,
                host,
                user,
                port,
                identity_file,
                None,
                if tag.is_empty() { None } else { Some(tag) },
            )?;
            store.add(new_host).map_err(|e| anyhow!(e))?;
            store.save()?;
            Ok(())
        }
        Some(Command::Cmd { command }) => match command {
            CmdCommand::Add { name, cli } => {
                let mut store = CommandStore::load_default()?;
                let preset = crate::model::CommandPreset::new(name, cli)?;
                store.add(preset).map_err(|e| anyhow!(e))?;
                store.save()?;
                Ok(())
            }
            CmdCommand::List => {
                let store = CommandStore::load_default()?;
                for preset in store.list() {
                    println!("{}\t{}", preset.name, preset.cli);
                }
                Ok(())
            }
            CmdCommand::Show { name } => {
                let store = CommandStore::load_default()?;
                let preset = store
                    .get(&name)
                    .with_context(|| format!("Command not found: {}", name))?;
                println!("{}", preset.cli);
                Ok(())
            }
            CmdCommand::Set { name, cli } => {
                let mut store = CommandStore::load_default()?;
                let existing = store
                    .get(&name)
                    .with_context(|| format!("Command not found: {}", name))?;
                store.upsert(crate::model::CommandPreset {
                    name,
                    cli,
                    created_at: existing.created_at,
                });
                store.save()?;
                Ok(())
            }
            CmdCommand::Remove { name } => {
                let mut store = CommandStore::load_default()?;
                store
                    .remove(&name)
                    .with_context(|| format!("Command not found: {}", name))?;
                store.save()?;
                Ok(())
            }
            CmdCommand::Run { name } => {
                let store = CommandStore::load_default()?;
                let preset = store
                    .get(&name)
                    .with_context(|| format!("Command not found: {}", name))?;
                crate::runner::run_cli(&preset.cli).map(|_| ())
            }
        },
        Some(Command::Password { command }) => match command {
            PasswordCommand::Set { name } => {
                let store = HostStore::load_default()?;
                let host = store
                    .get(&name)
                    .with_context(|| format!("Host not found: {}", name))?;
                crate::secrets::prompt_and_set_password(&host)
            }
            PasswordCommand::Clear { name } => {
                let store = HostStore::load_default()?;
                let host = store
                    .get(&name)
                    .with_context(|| format!("Host not found: {}", name))?;
                crate::secrets::clear_password(&host)
            }
        },
    }
}
