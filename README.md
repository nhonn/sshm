# sshm

Terminal-first SSH host manager for macOS.

## Install

```bash
cargo install --path .
```

## Usage

```bash
sshm
sshm list
sshm connect <name>
sshm add --name <name> --host <ip-or-domain> --user <user> [--port <port>] [--identity-file <path>] [--tag <tag> ...]
sshm remove <name>
sshm password set <name>
sshm password clear <name>
```

## Data

Directory:

```text
~/.config/sshm/
```

Files:

- `hosts.json` stores host metadata
- `secrets.json` stores password references (password material is in the macOS Keychain)

