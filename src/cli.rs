use crate::{storage::HostStore, tui::run_tui};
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
    Connect { name: String },
    List {
        #[arg(long)]
        tag: Option<String>,
    },
    Remove { name: String },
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
    Password {
        #[command(subcommand)]
        command: PasswordCommand,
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
