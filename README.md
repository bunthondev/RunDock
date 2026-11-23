<div align="center">
  <img src="src-tauri/icons/icon.png" alt="RunDock Icon" width="84" height="84" />
  <h1>RunDock</h1>
  <p>
    <strong>A fast, Rust-powered desktop app, macOS menu bar switcher, CLI, and PATH shim manager for your entire local dev stack.</strong>
  </p>

  <p>
    <a href="https://bunthondev.github.io/RunDock/"><img src="https://img.shields.io/badge/Website-GitHub%20Pages-3b82f6?style=for-the-badge&logo=githubpages&logoColor=white" alt="Website" /></a>
    <a href="https://github.com/bunthondev/RunDock/releases/latest"><img src="https://img.shields.io/github/v/release/bunthondev/RunDock?style=for-the-badge&color=22c55e" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/Built%20with-Rust%20%2B%20Tauri%20v2-orange?style=for-the-badge&logo=rust&logoColor=white" alt="Rust + Tauri v2" />
    <img src="https://img.shields.io/badge/macOS-Apple%20Silicon%20%26%20Intel-111827?style=for-the-badge&logo=apple&logoColor=white" alt="macOS" />
  </p>

  <p>
    <a href="https://bunthondev.github.io/RunDock/">Website</a> ·
    <a href="https://github.com/bunthondev/RunDock/releases/latest">Download Latest Release</a> ·
    <a href="#supported-tools--services">Supported Stack</a> ·
    <a href="#cli-reference">CLI Reference</a>
  </p>
</div>

<br />

![RunDock Overview](docs/screenshots/overview.png)

---

## Why RunDock?

Switching between PHP `7.4` / `8.4` / `8.5`, Node `20` / `22`, Python `3.12` / `3.14`, multiple PostgreSQL clusters, and local services shouldn't require juggling five version managers and slow `brew unlink && brew link` commands.

- **Zero-friction Auto-Discovery**: Immediately detects and switches your existing **Homebrew**, **NVM**, **Proto**, **Corepack**, **Postgres.app**, and standalone local installs — alongside RunDock's own self-contained downloads in `~/.rundock/`.
- **Instant Global & Per-Project Switching**: Ultra-fast synchronous Rust shims (`< 2ms` dispatch) auto-detect `.rundock.toml`, `.tool-versions`, `.nvmrc`, `.node-version`, `.php-version`, `.python-version`, `.go-version`, `go.mod`, `.bun-version`, `.deno-version`, `.java-version`, and `package.json` (`packageManager`).
- **Native macOS Menu Bar Switcher**: Quick-switch runtimes and start/stop local services right from your macOS menu bar without leaving your editor.
- **Separated Started / Stopped Service Controls**: Manage **PostgreSQL**, **Caddy**, **Mailpit**, and **Nginx** with clear **`STARTED`** / **`STOPPED`** status flags, custom ports, copyable connection URLs, and live log viewers.
- **Built-in Port & Process Monitor**: See every listening TCP port (`3000`, `5173`, `5432`, `8000`, `8025`, `8080`) and stop or kill stuck dev servers in one click.
- **Curated Tips & Tricks**: Every runtime and service includes searchable, copy-ready command cheatsheets (Python `venv`, `psql` slash commands & `pg_dump`, PHP built-in server, Mailpit SMTP `.env`, etc.) interpolated with your active version and port.
- **Safe Uninstall & Portable Setup Sync**: Source-aware uninstall with confirmation previews for every tool, plus JSON export/import to replicate your setup across Macs.

---

## Screenshots

### Multi-Version PostgreSQL (Separated Started vs. Stopped)
![PostgreSQL Service Management](docs/screenshots/postgres.png)

### Per-Tool Tips & Tricks Cheatsheets
![Python Tips and Tricks](docs/screenshots/tips.png)

### Live Port & Process Monitor
![Ports and Processes Monitor](docs/screenshots/ports.png)

---

## Supported Tools & Services

| Category | Tools | Auto-Discovered Sources | Standalone Downloads |
| :--- | :--- | :--- | :--- |
| **Runtimes** | **Node.js**, **Python**, **PHP**, **Go**, **Bun**, **Deno**, **Java (JDK)** | Homebrew, NVM, Proto, `~/.bun`, `~/.deno` | `nodejs.org`, `python-build-standalone`, `static-php-cli`, `go.dev`, `oven-sh/bun`, `denoland/deno`, Adoptium Temurin |
| **Package Managers** | **pnpm**, **Yarn**, **Composer**, **uv** | Corepack (`pnpm`, `yarn`), Homebrew, `/usr/local/bin/composer`, `~/.local/bin/uv` | GitHub Releases (`pnpm`, `uv`), `@yarnpkg/cli-dist`, `getcomposer.org` |
| **Local Services** | **PostgreSQL**, **Caddy**, **Mailpit**, **Nginx** | Postgres.app (`var-*` clusters & ports), Homebrew (`nginx`, `caddy`, `mailpit`, `postgresql@*`) | `theseus-rs/postgresql-binaries`, `caddyserver/caddy`, `axllent/mailpit` |

---

## Installation

### Option 1 — Download Prebuilt macOS Release (Recommended)

1. Download **`RunDock_<version>_aarch64.dmg`** from the [Latest GitHub Release](https://github.com/bunthondev/RunDock/releases/latest) (or via [bunthondev.github.io/RunDock](https://bunthondev.github.io/RunDock/)).
2. Drag **RunDock.app** into **Applications** and open it.
3. Open **Shell & Setup** inside RunDock and click **Auto-Configure ~/.zshrc**.

*(Optional CLI download: grab `rundock-<version>-aarch64-apple-darwin.tar.gz` from the same release, extract `rundock`, and run `./rundock setup --shell`.)*

### Option 2 — Build from Source

Prerequisites: [Rust](https://rustup.rs) (`1.85+`), Node.js, and `pnpm`.

```bash
git clone https://github.com/bunthondev/RunDock.git
cd RunDock

# 1. Build & install the `rundock` CLI + PATH shims
cargo build --release -p rundock-cli
./target/release/rundock setup --shell
source ~/.zshrc

# 2. Run the Desktop + Menu Bar app in dev mode
pnpm install
pnpm tauri:dev

# Or build a distributable macOS .app / .dmg bundle
pnpm tauri:build
```

---

## CLI Reference

```bash
# Discover & inspect versions
rundock ls                          # list all installed & discovered versions
rundock current                     # show active versions in the current directory
rundock ls-remote php --limit 15    # browse downloadable upstream releases

# Install, switch & uninstall
rundock install node 22
rundock install mailpit latest
rundock use php 8.4                 # set global default
rundock use python 3.12 --local     # pin per-project in .rundock.toml
rundock uninstall php 7.4           # source-aware uninstall

# PostgreSQL clusters & local services
rundock pg status 15
rundock pg start 15
rundock pg port 16 5433
rundock service start caddy latest
rundock service start mailpit latest
rundock service logs mailpit latest

# Workflow helpers
rundock ports                       # list active TCP listening ports
rundock ports --kill 48210          # stop a process cleanly (add --force for SIGKILL)
rundock tips python                 # print curated Python tips & venv commands
rundock export -o rundock.json      # export defaults, ports & projects
rundock import rundock.json         # restore on another machine
rundock doctor                      # verify PATH, CLI, and shims health
```

---

## Per-Project Auto-Switching Priority

When you execute a shimmed command (`node`, `php`, `python3`, `pnpm`, `go`, `psql`, etc.), RunDock walks upward from your working directory checking:

1. `.rundock.toml` (native multi-tool project config)
2. `.tool-versions` (`asdf` / `mise` compatible)
3. Ecosystem files: `.nvmrc`, `.node-version`, `.python-version`, `.php-version`, `.go-version`, `go.mod`, `.bun-version`, `.deno-version`, `.java-version`, and `package.json` (`"packageManager"`)
4. Global defaults in `~/.rundock/config.toml`
5. Detected live system active version (Homebrew / NVM / Corepack / Proto / Postgres.app)

---

## Architecture

```text
RunDock/
├── crates/core/          # `rundock-core` — providers, auto-discovery, shims, services, ports, tips
├── crates/cli/           # `rundock-cli`  — `rundock` CLI & fast synchronous shim dispatcher
├── src-tauri/            # `rundock-desktop` — Tauri v2 backend & macOS menu bar tray
├── src/                  # React + TypeScript desktop UI
├── docs/                 # GitHub Pages landing site & README screenshots
└── .github/workflows/    # Automated GitHub Release pipeline
```

## License

MIT
