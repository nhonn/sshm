# SSHM — Product Requirements Document (PRD)

## 1. Purpose & Vision

**Problem**
Managing multiple VPS SSH connections is slow and error-prone:

* Remembering IPs, users, ports
* Securely handling passwords
* Switching environments quickly

**Solution**
A fast, macOS-native terminal application to:

* Store SSH hosts and metadata
* Securely manage credentials (SSH keys + encrypted passwords)
* Launch SSH sessions instantly via TUI or CLI

**Design Philosophy**

* Terminal-first
* Minimal abstraction over system `ssh`
* Secure by default
* No cloud dependencies
* Extremely fast startup

---

## 2. Target User

* Single user
* macOS only
* Comfortable with terminal & SSH
* Manages multiple VPS (cloud, personal projects)

Non-goals:

* Team usage
* Collaboration
* Cross-device sync

---

## 3. Core Features (MVP)

### 3.1 Host Management

Each SSH host stores:

| Field         | Required | Notes                        |
| ------------- | -------- | ---------------------------- |
| name          | Yes      | Unique identifier            |
| host          | Yes      | IP or domain                 |
| user          | Yes      | SSH username                 |
| port          | No       | Default 22                   |
| identity_file | No       | Path to SSH key              |
| password_ref  | No       | Encrypted password reference |
| tags          | No       | Array of strings             |
| created_at    | Yes      | Metadata                     |

---

### 3.2 Credential Storage

#### SSH Keys (Primary)

* App stores key *paths only*
* Authentication delegated to system `ssh` / `ssh-agent`
* Key contents never read

#### Passwords (Secondary)

* Stored encrypted locally
* Separate from main config
* Decrypted only in-memory
* macOS-native crypto APIs preferred

Security rules:

* No plaintext secrets
* No logging of secrets
* Best-effort memory zeroing

---

### 3.3 Data Storage

Directory:

```
~/.config/sshm/
```

Files:

* `hosts.json` — host metadata
* `secrets.json` — encrypted credentials

Requirements:

* Atomic writes
* File permissions enforced (0600)
* Human-readable but structured

---

### 3.4 Terminal UI (Primary Interface)

Launch:

```bash
sshm
```

Behavior:

* Full-screen TUI
* Search-as-you-type
* Fuzzy matching on name, host, tags

Controls:

* Arrow keys: navigate
* `/`: search
* Enter: connect
* Esc: exit

Display example:

```
▶ prod-api (aws, prod)
  staging-db (hetzner)
  personal-vps (sideproject)
```

---

### 3.5 CLI Commands (Secondary Interface)

Examples:

```bash
sshm connect prod-api
sshm add
sshm list --tag prod
sshm remove staging-db
```

Requirements:

* Scriptable
* Non-interactive by default
* Clear error messages

---

### 3.6 SSH Execution

* Uses system `ssh` binary
* No custom SSH implementation
* STDIN/STDOUT fully attached
* Respects existing `.ssh/config` and `ssh-agent`

---

### 3.7 Tags

* Free-form strings
* Used for filtering and search
* No hierarchy
* No enforced taxonomy

---

## 4. Explicit Non-Goals

To prevent scope creep:

* SSH protocol implementation
* Cross-platform support
* Cloud sync
* GUI application
* Plugin system
* Port forwarding presets (future)

---

## 5. Security Requirements

* Secrets never logged or printed
* Encrypted storage only
* Runtime-only decryption
* Strict file permissions
* Refuse to run on unsafe permissions

---

## 6. Performance Requirements

| Metric         | Target             |
| -------------- | ------------------ |
| Cold start     | < 100ms            |
| TUI open       | < 150ms            |
| Search latency | Instant            |
| SSH spawn      | Same as native ssh |

---

## 7. Error Handling & UX

Principles:

* Errors explain cause and fix
* No panics during normal use
* Input validation on add/edit

Examples:

* Duplicate host names rejected
* Missing key path warns user
* SSH errors passed through clearly

---

## 8. Deferred Features (Future)

* Jump hosts (`ProxyJump`)
* Clipboard helpers
* Session history
* Import from `.ssh/config`
* Master password
* Git-based sync

Architecture must not block these.

---

## 9. Distribution

* Single static binary
* Install via direct copy or Homebrew
* No installer
* No background services

---

## 10. Success Criteria

The tool is successful if:

* Any VPS is reachable in <3 keystrokes
* IPs are never typed manually
* SSH passwords are never stored insecurely
* Aliases become unnecessary

---

## 11. Final Notes

* JSON is sufficient for personal use
* Spawning system `ssh` is the correct choice
* TUI is worth the complexity
* macOS-only enables stronger security
* Reliability > features
