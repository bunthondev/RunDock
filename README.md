# RunDock

A fast, Rust-powered desktop app, menu bar switcher, CLI (`rundock`), and PATH shim manager for your full local dev stack:

- **Runtimes**: Node.js, Python, PHP, Go, Bun, Deno, Java (OpenJDK)
- **Package Managers**: pnpm, Yarn, Composer, uv
- **Local Services**: PostgreSQL, Caddy, Mailpit, Nginx *(Start / Stop / Ports / Logs)*
- **Auto-Discovery**: Seamlessly detects and switches existing **Homebrew**, **NVM**, **Proto**, **Corepack**, **Postgres.app**, and local system installs alongside self-contained downloads in `~/.rundock/` (`RUNDOCK_HOME`).
- **Workflow Tools**: Per-project version pinning (`.rundock.toml`, `.tool-versions`, `.nvmrc`, `.php-version`, `.python-version`, `go.mod`, `package.json`), live **Port & Process Monitor**, **Tips & Tricks** cheatsheets, **macOS Menu Bar** quick switcher, and **Setup Export/Import**.

## Architecture

```text
├── crates/core/     # `rundock-core` — providers, discovery, downloads, shims, services, ports, tips
├── crates/cli/      # `rundock-cli`  — `rundock` CLI & ultra-fast synchronous shim dispatcher
├── src-tauri/       # `rundock-desktop` — Tauri v2 backend & macOS menu bar tray
└── src/             # React + TypeScript desktop UI
```

## Quick Start

### 1. Build & Set Up the CLI

```bash
cargo build --release -p rundock-cli
./target/release/rundock setup --shell
source ~/.zshrc
```

### 2. Launch the Desktop App (Dev Mode)

```bash
pnpm install
pnpm tauri:dev
```

*(Build a macOS `.app`/`.dmg` bundle anytime with `pnpm tauri:build`.)*

### 3. CLI Quick Reference

```bash
# Inspect installed & active versions
rundock ls
rundock current

# Install or uninstall any version
rundock install node 22
rundock install mailpit latest
rundock uninstall php 7.4

# Switch globally or per-project (.rundock.toml)
rundock use php 8.4
rundock use python 3.12 --local

# Manage local services & inspect ports
rundock pg start 15
rundock service start caddy latest
rundock ports

# Curated cheatsheets & portable setup backups
rundock tips python
rundock tips postgres
rundock export -o rundock-setup.json
rundock import rundock-setup.json
```
