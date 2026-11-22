# ManageApps

A fast, self-contained **Rust** version & local service manager (Desktop GUI + CLI + PATH shims) for managing multiple versions of:

- **Node.js** (`nodejs.org/dist`)
- **pnpm** (GitHub Releases standalone binaries)
- **Python** (`astral-sh/python-build-standalone`)
- **PHP** (`dl.static-php.dev` static-php-cli common builds)
- **PostgreSQL** (`theseus-rs/postgresql-binaries` + per-version cluster `init`/`start`/`stop`/`port`/`logs`)

Zero Homebrew dependency — everything downloads cleanly into `~/.manage-apps/` (overridable via `MANAGE_APPS_HOME`) with instant global and per-project version switching.

## Architecture

```text
manage-apps/
├── crates/core/     # Shared Rust engine (providers, downloads, shims, config, Postgres clusters)
├── crates/cli/      # Fast CLI binary (`manage-apps`) & ultra-fast synchronous shim dispatcher
├── src-tauri/       # Tauri v2 desktop backend consuming `manage-apps-core`
└── src/             # React + TypeScript desktop UI
```

## Quick Start

### 1. Build & Set Up the CLI

```bash
cargo build --release -p manage-apps-cli
./target/release/manage-apps setup --shell
source ~/.zshrc
```

### 2. Run the Desktop App (Dev Mode)

```bash
pnpm install
pnpm tauri:dev
```

### 3. CLI Usage Examples

```bash
# Discover remote versions
manage-apps ls-remote node --limit 15
manage-apps ls-remote php --limit 15
manage-apps ls-remote python
manage-apps ls-remote pnpm
manage-apps ls-remote postgres

# Install versions
manage-apps install node 22
manage-apps install pnpm latest
manage-apps install python 3.12
manage-apps install php 8.4
manage-apps install postgres 17

# Switch global or project-local versions
manage-apps use node 22
manage-apps use php 8.4 --local     # writes .manage-apps.toml in CWD
manage-apps current                 # shows active versions & source files

# Multi-version PostgreSQL clusters
manage-apps pg init 17 --port 5432
manage-apps pg start 17
manage-apps pg status 17
manage-apps pg stop 17
```

## Per-Project Auto-Switching

Shims walk up from your current working directory checking in priority order:

1. `.manage-apps.toml`
2. `.tool-versions` (asdf / mise compatible)
3. Ecosystem files: `.node-version`, `.nvmrc`, `.python-version`, `.php-version`, and `package.json` (`packageManager: "pnpm@..."`)
4. Global defaults in `~/.manage-apps/config.toml`
