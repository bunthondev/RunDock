use crate::providers::ToolId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolTip {
    pub id: String,
    pub title: String,
    pub category: String,
    pub summary: String,
    pub command: Option<String>,
    pub note: Option<String>,
}

/// Returns practical, curated tips & tricks for `tool`, dynamically customized with
/// the currently active version and (for PostgreSQL) configured port.
pub fn tips_for_tool(
    tool: ToolId,
    active_version: Option<&str>,
    service_port: Option<u16>,
) -> Vec<ToolTip> {
    let ver = active_version.unwrap_or(match tool {
        ToolId::Node => "22",
        ToolId::Python => "3.12",
        ToolId::Php => "8.4",
        ToolId::Go => "1.26",
        ToolId::Bun => "1.3",
        ToolId::Deno => "2",
        ToolId::Java => "21",
        ToolId::Pnpm => "12",
        ToolId::Yarn => "4",
        ToolId::Composer => "2",
        ToolId::Uv => "0.11",
        ToolId::Postgres => "17",
        ToolId::Caddy => "2",
        ToolId::Mailpit => "1",
        ToolId::Nginx => "1.27",
    });

    match tool {
        ToolId::Python => python_tips(ver),
        ToolId::Postgres => postgres_tips(ver, service_port.unwrap_or(5432)),
        ToolId::Php => php_tips(ver),
        ToolId::Node => node_tips(ver),
        ToolId::Pnpm => pnpm_tips(ver),
        ToolId::Go => go_tips(ver),
        ToolId::Bun => bun_tips(ver),
        ToolId::Deno => deno_tips(ver),
        ToolId::Java => java_tips(ver),
        ToolId::Yarn => yarn_tips(ver),
        ToolId::Composer => composer_tips(ver),
        ToolId::Uv => uv_tips(ver),
        ToolId::Caddy => caddy_tips(ver, service_port.unwrap_or(8080)),
        ToolId::Mailpit => mailpit_tips(service_port.unwrap_or(1025)),
        ToolId::Nginx => nginx_tips(ver, service_port.unwrap_or(8081)),
    }
}

fn python_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "py-venv".into(),
            title: "Use a virtual environment (venv) per project".into(),
            category: "Environment".into(),
            summary: "Always isolate project packages inside a local `.venv` instead of installing into the global Python interpreter.".into(),
            command: Some("python3 -m venv .venv && source .venv/bin/activate".into()),
            note: Some("Add `.venv/` to your `.gitignore`. Run `deactivate` when done.".into()),
        },
        ToolTip {
            id: "py-pip-req".into(),
            title: "Upgrade pip & install requirements cleanly".into(),
            category: "Packages".into(),
            summary: "Invoke pip via `python -m pip` so packages are guaranteed to install into the active interpreter/venv.".into(),
            command: Some("python -m pip install --upgrade pip && python -m pip install -r requirements.txt".into()),
            note: Some("Using `python -m pip` avoids mismatches when multiple Python versions exist on PATH.".into()),
        },
        ToolTip {
            id: "py-freeze".into(),
            title: "Export & recreate locked dependencies".into(),
            category: "Packages".into(),
            summary: "Snapshot installed packages inside your active venv to share reproducible environments.".into(),
            command: Some("python -m pip freeze > requirements.txt".into()),
            note: Some("To rebuild a broken venv from scratch: `deactivate && rm -rf .venv && python3 -m venv .venv`.".into()),
        },
        ToolTip {
            id: "py-pin".into(),
            title: "Pin Python version per project".into(),
            category: "ManageApps".into(),
            summary: "Lock a project folder to a specific Python version so `python3` switches automatically when you `cd` into it.".into(),
            command: Some(format!("manage-apps use python {ver} --local")),
            note: Some("ManageApps also auto-detects `.python-version` and `.tool-versions` files.".into()),
        },
        ToolTip {
            id: "py-inspect".into(),
            title: "Verify active interpreter & site-packages path".into(),
            category: "Debug".into(),
            summary: "Quickly confirm whether you're running inside `.venv`, Homebrew Python, or a standalone ManageApps build.".into(),
            command: Some("python3 -c \"import sys, site; print(sys.executable); print(sys.version); print(site.getsitepackages())\"".into()),
            note: None,
        },
        ToolTip {
            id: "py-http".into(),
            title: "Instant local static file server".into(),
            category: "Workflow".into(),
            summary: "Serve any directory locally over HTTP in one command without installing extra tools.".into(),
            command: Some("python3 -m http.server 8000 --bind 127.0.0.1".into()),
            note: None,
        },
    ]
}

fn postgres_tips(ver: &str, port: u16) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "pg-psql-connect".into(),
            title: "Connect to your local database with psql".into(),
            category: "psql".into(),
            summary: "Open an interactive SQL session against your local PostgreSQL instance using explicit host and port.".into(),
            command: Some(format!("psql -h 127.0.0.1 -p {port} -U postgres -d postgres")),
            note: Some(format!("Connection URL: postgresql://postgres@127.0.0.1:{port}/postgres")),
        },
        ToolTip {
            id: "pg-psql-meta".into(),
            title: "Essential psql slash commands".into(),
            category: "psql".into(),
            summary: "Fast introspection commands inside an interactive `psql` prompt.".into(),
            command: Some("\\l        -- list databases\n\\c mydb   -- switch database\n\\dt       -- list tables\n\\d users  -- inspect table columns & indexes\n\\du       -- list users/roles\n\\x        -- toggle expanded row view\n\\timing   -- show query execution time\n\\q        -- quit".into()),
            note: Some("Run `\\e` inside psql to edit a long SQL query in your default `$EDITOR`.".into()),
        },
        ToolTip {
            id: "pg-createdb".into(),
            title: "Create or drop databases from the shell".into(),
            category: "Database".into(),
            summary: "Use PostgreSQL's built-in CLI wrappers without even opening a SQL prompt.".into(),
            command: Some(format!(
                "createdb -h 127.0.0.1 -p {port} -U postgres myapp_dev\ndropdb   -h 127.0.0.1 -p {port} -U postgres --if-exists myapp_dev"
            )),
            note: None,
        },
        ToolTip {
            id: "pg-dump-restore".into(),
            title: "Backup & restore with custom-format dumps".into(),
            category: "Backup".into(),
            summary: "Custom format (`-Fc`) is compressed and supports parallel or selective restore via `pg_restore`.".into(),
            command: Some(format!(
                "pg_dump -h 127.0.0.1 -p {port} -U postgres -Fc myapp_dev > backup.dump\npg_restore -h 127.0.0.1 -p {port} -U postgres -d myapp_dev --clean --if-exists backup.dump"
            )),
            note: Some("For plain SQL dumps use `pg_dump ... > backup.sql` and restore with `psql -f backup.sql`.".into()),
        },
        ToolTip {
            id: "pg-multi-port".into(),
            title: "Run multiple PostgreSQL versions side-by-side".into(),
            category: "ManageApps".into(),
            summary: "Assign a unique port to each installed PostgreSQL version so you can run PG 16 and PG 17 simultaneously.".into(),
            command: Some(format!(
                "manage-apps pg port {ver} {port}\nmanage-apps pg start {ver}\nmanage-apps pg status {ver}"
            )),
            note: Some("Each ManageApps cluster stores isolated data in `~/.manage-apps/data/postgres/<version>`.".into()),
        },
        ToolTip {
            id: "pg-activity".into(),
            title: "Inspect active queries & kill stuck connections".into(),
            category: "Debug".into(),
            summary: "Find slow queries or idle sessions blocking `DROP DATABASE` or migrations.".into(),
            command: Some("SELECT pid, usename, datname, state, left(query, 80)\nFROM pg_stat_activity\nWHERE datname = 'myapp_dev';".into()),
            note: Some("Terminate a blocking PID with `SELECT pg_terminate_backend(<pid>);`.".into()),
        },
    ]
}

fn php_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "php-server".into(),
            title: "Start PHP's built-in local dev server".into(),
            category: "Workflow".into(),
            summary: "Run a quick local HTTP server pointing at your `public/` document root without configuring Nginx/Apache.".into(),
            command: Some("php -S 127.0.0.1:8000 -t public".into()),
            note: Some("Great for local testing and APIs; for Laravel you can also use `php artisan serve`.".into()),
        },
        ToolTip {
            id: "php-ini-ext".into(),
            title: "Inspect loaded php.ini & installed extensions".into(),
            category: "Debug".into(),
            summary: "See which `php.ini` files are parsed and verify extensions like `pdo_pgsql`, `intl`, `curl`, or `opcache`.".into(),
            command: Some("php --ini && php -m".into()),
            note: Some("Homebrew PHP configs live under `/opt/homebrew/etc/php/<major.minor>/php.ini`.".into()),
        },
        ToolTip {
            id: "php-pin".into(),
            title: "Pin PHP version per project".into(),
            category: "ManageApps".into(),
            summary: "Keep legacy PHP 7.4/8.2 apps working alongside modern PHP 8.4/8.5 projects automatically.".into(),
            command: Some(format!("manage-apps use php {ver} --local")),
            note: Some("ManageApps shims also auto-detect `.php-version` and `.tool-versions`.".into()),
        },
        ToolTip {
            id: "php-composer".into(),
            title: "Run Composer with the exact active PHP version".into(),
            category: "Packages".into(),
            summary: "Ensure Composer checks platform requirements against your selected PHP shim instead of a hardcoded system binary.".into(),
            command: Some("php \"$(which composer)\" install".into()),
            note: Some("If Composer hits memory limits, prefix with `COMPOSER_MEMORY_LIMIT=-1`.".into()),
        },
        ToolTip {
            id: "php-memory".into(),
            title: "Override php.ini settings for a single command".into(),
            category: "Debug".into(),
            summary: "Pass `-d` flags to raise `memory_limit` or enable full error display temporarily without editing `php.ini`.".into(),
            command: Some("php -d memory_limit=1G -d display_errors=1 script.php".into()),
            note: None,
        },
        ToolTip {
            id: "php-lint".into(),
            title: "Syntax check files & open interactive REPL".into(),
            category: "Workflow".into(),
            summary: "Check PHP syntax without executing code (`-l`) or test snippets interactively (`-a`).".into(),
            command: Some("php -l src/index.php\nphp -a".into()),
            note: None,
        },
    ]
}

fn node_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "node-watch-env".into(),
            title: "Native --watch & --env-file (zero dependencies)".into(),
            category: "Workflow".into(),
            summary: "Modern Node.js natively reloads on file changes and loads `.env` files without needing `nodemon` or `dotenv`.".into(),
            command: Some("node --watch --env-file=.env src/index.js".into()),
            note: Some("Use `--env-file-if-exists=.env` so CI or fresh clones don't fail if `.env` is absent.".into()),
        },
        ToolTip {
            id: "node-pin".into(),
            title: "Pin Node version per project".into(),
            category: "ManageApps".into(),
            summary: "Lock a repository's Node version in `.manage-apps.toml` so switching directories auto-switches `node`, `npm`, and `npx`.".into(),
            command: Some(format!("manage-apps use node {ver} --local")),
            note: Some("ManageApps also auto-detects `.nvmrc`, `.node-version`, and `.tool-versions`.".into()),
        },
        ToolTip {
            id: "node-ts".into(),
            title: "Run TypeScript files natively".into(),
            category: "Workflow".into(),
            summary: "Node 22.6+ / 24+ executes `.ts` files directly via built-in type stripping without a separate build step.".into(),
            command: Some("node src/script.ts".into()),
            note: Some("Works for standard type annotations; use `tsx` or `tsc` if you rely on enums or namespaces.".into()),
        },
        ToolTip {
            id: "node-memory".into(),
            title: "Raise V8 heap limit for heavy builds".into(),
            category: "Debug".into(),
            summary: "Fix `JavaScript heap out of memory` errors in large TypeScript, Vite, or Next.js builds.".into(),
            command: Some("NODE_OPTIONS=\"--max-old-space-size=4096\" npm run build".into()),
            note: None,
        },
        ToolTip {
            id: "node-inspect".into(),
            title: "Debug with Chrome DevTools inspector".into(),
            category: "Debug".into(),
            summary: "Attach breakpoints, inspect memory snapshots, and profile CPU directly from `chrome://inspect`.".into(),
            command: Some("node --inspect-brk src/index.js".into()),
            note: None,
        },
        ToolTip {
            id: "node-which".into(),
            title: "Verify resolved Node path & global packages".into(),
            category: "Environment".into(),
            summary: "Check which Node installation ManageApps resolved in the current folder and inspect globally installed CLIs.".into(),
            command: Some("manage-apps which node && node -v && npm ls -g --depth=0".into()),
            note: None,
        },
    ]
}

fn pnpm_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "pnpm-pkg-manager".into(),
            title: "Pin pnpm in package.json (auto-detected)".into(),
            category: "ManageApps".into(),
            summary: "Declare `packageManager` in `package.json` so both ManageApps shims and teammates use the exact same pnpm version.".into(),
            command: Some(format!("\"packageManager\": \"pnpm@{ver}\"")),
            note: Some("You can also pin via `manage-apps use pnpm --local` in `.manage-apps.toml`.".into()),
        },
        ToolTip {
            id: "pnpm-filter".into(),
            title: "Target packages in a monorepo with --filter".into(),
            category: "Workflow".into(),
            summary: "Run scripts or add dependencies to one workspace package (or a package plus its dependencies with `...`).".into(),
            command: Some("pnpm --filter web dev\npnpm --filter web... build".into()),
            note: Some("Use `-r` (`pnpm -r test`) to run a script across every workspace package.".into()),
        },
        ToolTip {
            id: "pnpm-dlx".into(),
            title: "Run one-off CLIs cleanly with pnpm dlx".into(),
            category: "Workflow".into(),
            summary: "Execute package binaries (like scaffolding tools) in an isolated temp cache without installing them globally.".into(),
            command: Some("pnpm dlx create-vite@latest".into()),
            note: None,
        },
        ToolTip {
            id: "pnpm-store".into(),
            title: "Check & prune the global content-addressable store".into(),
            category: "Maintenance".into(),
            summary: "Reclaim gigabytes of disk space from orphaned packages no longer referenced by any project.".into(),
            command: Some("pnpm store status && pnpm store prune".into()),
            note: Some("Run `pnpm store path` to see where pnpm stores hardlinked packages on disk.".into()),
        },
        ToolTip {
            id: "pnpm-why-up".into(),
            title: "Trace dependency trees & upgrade interactively".into(),
            category: "Packages".into(),
            summary: "Find out why a transitive package is installed or interactively pick packages to upgrade.".into(),
            command: Some("pnpm why <package>\npnpm update --interactive --latest".into()),
            note: None,
        },
        ToolTip {
            id: "pnpm-frozen".into(),
            title: "Reproducible installs for CI & clean checkouts".into(),
            category: "Workflow".into(),
            summary: "Fail fast if `pnpm-lock.yaml` is out of sync with `package.json` instead of silently modifying the lockfile.".into(),
            command: Some("pnpm install --frozen-lockfile".into()),
            note: None,
        },
    ]
}

fn go_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "go-mod-init".into(),
            title: "Initialize a module & tidy dependencies".into(),
            category: "Workflow".into(),
            summary: "Start a new Go module cleanly and prune unused requirements from `go.mod` / `go.sum`.".into(),
            command: Some("go mod init github.com/you/myapp && go mod tidy".into()),
            note: Some("ManageApps shims auto-detect the `go X.Y` directive inside `go.mod` as well as `.go-version`.".into()),
        },
        ToolTip {
            id: "go-test-race".into(),
            title: "Run tests with the race detector & coverage".into(),
            category: "Debug".into(),
            summary: "Catch concurrency bugs early during local development with Go's built-in race detector.".into(),
            command: Some("go test -race -v -cover ./...".into()),
            note: None,
        },
        ToolTip {
            id: "go-cross".into(),
            title: "Cross-compile a static Linux binary from macOS".into(),
            category: "Build".into(),
            summary: "Build a zero-dependency Linux container binary in seconds directly from Apple Silicon.".into(),
            command: Some("CGO_ENABLED=0 GOOS=linux GOARCH=amd64 go build -ldflags=\"-s -w\" -o app ./cmd/server".into()),
            note: None,
        },
        ToolTip {
            id: "go-pin".into(),
            title: "Pin Go version per project".into(),
            category: "ManageApps".into(),
            summary: "Lock a repository to a specific Go toolchain version in `.manage-apps.toml`.".into(),
            command: Some(format!("manage-apps use go {ver} --local")),
            note: None,
        },
        ToolTip {
            id: "go-env".into(),
            title: "Inspect GOROOT, GOPATH, and module cache".into(),
            category: "Environment".into(),
            summary: "Check active Go environment settings or clean the module/build cache to reclaim disk space.".into(),
            command: Some("go env GOROOT GOPATH GOMODCACHE\ngo clean -cache -testcache".into()),
            note: None,
        },
    ]
}

fn bun_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "bun-run-hot".into(),
            title: "Hot-reload TypeScript servers natively".into(),
            category: "Workflow".into(),
            summary: "Bun executes `.ts`/`.tsx` out of the box, loads `.env` automatically, and reloads on file edits.".into(),
            command: Some("bun --hot src/index.ts".into()),
            note: Some("Use `--watch` for full process restarts instead of in-place hot reload.".into()),
        },
        ToolTip {
            id: "bun-install".into(),
            title: "Ultra-fast dependency installs & bunx".into(),
            category: "Packages".into(),
            summary: "Install `package.json` dependencies from Bun's global cache or run one-off CLIs with `bunx`.".into(),
            command: Some("bun install --frozen-lockfile\nbunx create-next-app@latest".into()),
            note: None,
        },
        ToolTip {
            id: "bun-test".into(),
            title: "Run Jest-compatible tests natively".into(),
            category: "Debug".into(),
            summary: "Use Bun's built-in test runner without installing Jest or Vitest.".into(),
            command: Some("bun test --watch".into()),
            note: None,
        },
        ToolTip {
            id: "bun-pin".into(),
            title: "Pin Bun version per project".into(),
            category: "ManageApps".into(),
            summary: "Pin Bun via `.manage-apps.toml` (ManageApps also detects `.bun-version` and Proto installs).".into(),
            command: Some(format!("manage-apps use bun {ver} --local")),
            note: None,
        },
    ]
}

fn deno_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "deno-run".into(),
            title: "Run TypeScript with explicit security permissions".into(),
            category: "Workflow".into(),
            summary: "Grant only the network, env, or read permissions your script actually needs.".into(),
            command: Some("deno run --watch --allow-net --allow-env --allow-read src/main.ts".into()),
            note: Some("Use `-A` (`--allow-all`) for trusted local scripts.".into()),
        },
        ToolTip {
            id: "deno-tooling".into(),
            title: "Built-in formatter, linter, type-checker & tests".into(),
            category: "Debug".into(),
            summary: "Deno ships zero-config `fmt`, `lint`, `check`, and `test` subcommands.".into(),
            command: Some("deno fmt && deno lint && deno check src/main.ts && deno test".into()),
            note: None,
        },
        ToolTip {
            id: "deno-compile".into(),
            title: "Compile a TypeScript app into a standalone binary".into(),
            category: "Build".into(),
            summary: "Bundle your Deno script and runtime into a single self-contained executable.".into(),
            command: Some("deno compile --allow-net --output mytool src/main.ts".into()),
            note: None,
        },
        ToolTip {
            id: "deno-pin".into(),
            title: "Pin Deno version per project".into(),
            category: "ManageApps".into(),
            summary: "Lock a project folder to a specific Deno version (also auto-detects `.deno-version`).".into(),
            command: Some(format!("manage-apps use deno {ver} --local")),
            note: None,
        },
    ]
}

fn java_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "java-home".into(),
            title: "Export JAVA_HOME from the active ManageApps JDK".into(),
            category: "Environment".into(),
            summary: "Tools like Maven, Gradle, and Android SDK look for `JAVA_HOME`. Derive it cleanly from the active `java` shim.".into(),
            command: Some("export JAVA_HOME=\"$(dirname \"$(dirname \"$(manage-apps which java)\")\")\"\necho \"$JAVA_HOME\" && java -version".into()),
            note: None,
        },
        ToolTip {
            id: "java-single-file".into(),
            title: "Run single-file Java scripts directly (JDK 11+)".into(),
            category: "Workflow".into(),
            summary: "Execute a `.java` file in one step without manually running `javac` first.".into(),
            command: Some("java Hello.java".into()),
            note: Some("Use `jshell` for an interactive Java REPL.".into()),
        },
        ToolTip {
            id: "java-pin".into(),
            title: "Pin Java LTS version per project (17 vs 21 vs 25)".into(),
            category: "ManageApps".into(),
            summary: "Keep Spring Boot / Android projects on JDK 17 while newer services run JDK 21 or 25.".into(),
            command: Some(format!("manage-apps use java {ver} --local")),
            note: Some("ManageApps also detects `.java-version` and `.tool-versions`.".into()),
        },
        ToolTip {
            id: "java-heap".into(),
            title: "Tune JVM heap & print active GC flags".into(),
            category: "Debug".into(),
            summary: "Set initial/max heap sizes or inspect default ergonomic settings.".into(),
            command: Some("java -Xms512m -Xmx2g -XX:+PrintFlagsFinal -version | grep -i HeapSize".into()),
            note: None,
        },
    ]
}

fn yarn_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "yarn-pkg-manager".into(),
            title: "Pin Yarn version in package.json".into(),
            category: "ManageApps".into(),
            summary: "Add `packageManager` so ManageApps shims and Corepack automatically pick the exact Yarn Berry version.".into(),
            command: Some(format!("\"packageManager\": \"yarn@{ver}\"")),
            note: None,
        },
        ToolTip {
            id: "yarn-workspaces".into(),
            title: "Run commands across Yarn workspaces".into(),
            category: "Workflow".into(),
            summary: "Target one workspace package or iterate across all packages cleanly.".into(),
            command: Some("yarn workspace @myorg/web dev\nyarn workspaces foreach -A run build".into()),
            note: None,
        },
        ToolTip {
            id: "yarn-why".into(),
            title: "Inspect why a package is installed & dedupe lockfile".into(),
            category: "Packages".into(),
            summary: "Audit transitive dependencies and collapse duplicate versions in `yarn.lock`.".into(),
            command: Some("yarn why <package>\nyarn dedupe".into()),
            note: None,
        },
        ToolTip {
            id: "yarn-immutable".into(),
            title: "Immutable installs for CI".into(),
            category: "Workflow".into(),
            summary: "Ensure `yarn.lock` is never modified unexpectedly during CI builds.".into(),
            command: Some("yarn install --immutable".into()),
            note: None,
        },
    ]
}

fn composer_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "composer-php-shim".into(),
            title: "Run Composer with your selected ManageApps PHP version".into(),
            category: "Environment".into(),
            summary: "Composer uses `#!/usr/bin/env php`, so having `~/.manage-apps/shims` on PATH automatically pairs Composer with your active PHP version.".into(),
            command: Some("composer --version && php -v".into()),
            note: Some("If a package complains about PHP platform mismatch, check `composer check-platform-reqs`.".into()),
        },
        ToolTip {
            id: "composer-autoload".into(),
            title: "Regenerate optimized PSR-4 autoloader".into(),
            category: "Workflow".into(),
            summary: "Rebuild class maps after moving classes or before deploying to production.".into(),
            command: Some("composer dump-autoload -o".into()),
            note: None,
        },
        ToolTip {
            id: "composer-memory".into(),
            title: "Bypass PHP memory limits during heavy updates".into(),
            category: "Debug".into(),
            summary: "Avoid `Allowed memory size exhausted` errors on large Symfony/Laravel dependency graphs.".into(),
            command: Some("COMPOSER_MEMORY_LIMIT=-1 composer update".into()),
            note: None,
        },
        ToolTip {
            id: "composer-pin".into(),
            title: "Pin Composer version per project".into(),
            category: "ManageApps".into(),
            summary: "Use Composer 2.2 LTS for older PHP 7.4 projects while keeping Composer 2.x latest globally.".into(),
            command: Some(format!("manage-apps use composer {ver} --local")),
            note: None,
        },
    ]
}

fn uv_tips(ver: &str) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "uv-init-venv".into(),
            title: "Create a lightning-fast Python venv & sync dependencies".into(),
            category: "Environment".into(),
            summary: "`uv` replaces `venv` + `pip` + `pip-tools` at 10-100x speed with lockfile support (`uv.lock`).".into(),
            command: Some("uv venv .venv && source .venv/bin/activate\nuv pip install -r requirements.txt".into()),
            note: Some("For modern `pyproject.toml` projects, just run `uv init`, `uv add requests`, and `uv run python app.py`.".into()),
        },
        ToolTip {
            id: "uv-uvx".into(),
            title: "Run Python CLI tools ephemerally with uvx".into(),
            category: "Workflow".into(),
            summary: "Execute linters/formatters like `ruff`, `black`, or `httpie` in isolated temp environments without polluting your venv.".into(),
            command: Some("uvx ruff check .\nuvx pytest".into()),
            note: None,
        },
        ToolTip {
            id: "uv-pin".into(),
            title: "Pin uv version per project".into(),
            category: "ManageApps".into(),
            summary: "Ensure consistent lockfile resolution across teammates.".into(),
            command: Some(format!("manage-apps use uv {ver} --local")),
            note: None,
        },
        ToolTip {
            id: "uv-cache".into(),
            title: "Prune unused uv wheel cache".into(),
            category: "Maintenance".into(),
            summary: "Keep your disk tidy by clearing old cached wheels.".into(),
            command: Some("uv cache prune".into()),
            note: None,
        },
    ]
}

fn caddy_tips(ver: &str, port: u16) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "caddy-file-server".into(),
            title: "Serve any local folder instantly with browse UI".into(),
            category: "Workflow".into(),
            summary: "Spin up an instant file server with directory listing on a chosen port.".into(),
            command: Some(format!("caddy file-server --listen 127.0.0.1:{port} --browse")),
            note: Some("Or start the managed Caddy service above to serve `~/.manage-apps/data/caddy/<ver>/www`.".into()),
        },
        ToolTip {
            id: "caddy-proxy".into(),
            title: "One-line local HTTPS reverse proxy".into(),
            category: "Workflow".into(),
            summary: "Proxy a local Node, PHP, or Go backend behind a clean port or local domain with automatic local TLS.".into(),
            command: Some(format!("caddy reverse-proxy --from :{} --to 127.0.0.1:3000", port)),
            note: Some("Use `--from https://myapp.localhost` for automatic locally-trusted HTTPS!".into()),
        },
        ToolTip {
            id: "caddy-fmt".into(),
            title: "Format & validate a Caddyfile before reloading".into(),
            category: "Debug".into(),
            summary: "Check syntax and keep your `Caddyfile` cleanly formatted.".into(),
            command: Some("caddy fmt --overwrite Caddyfile && caddy validate --config Caddyfile".into()),
            note: Some(format!("Managed service CLI: `manage-apps service start caddy {ver}`")),
        },
    ]
}

fn mailpit_tips(smtp_port: u16) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "mailpit-env".into(),
            title: "Configure Laravel / Node / Python SMTP settings".into(),
            category: "Environment".into(),
            summary: "Point your local app's `.env` at Mailpit so every outgoing email is captured in the local web inbox instead of sent to real users.".into(),
            command: Some(format!(
                "MAIL_MAILER=smtp\nMAIL_HOST=127.0.0.1\nMAIL_PORT={smtp_port}\nMAIL_USERNAME=null\nMAIL_PASSWORD=null\nMAIL_ENCRYPTION=null"
            )),
            note: Some("Open the Web Inbox UI at http://127.0.0.1:8025 (or your configured UI port) after starting Mailpit.".into()),
        },
        ToolTip {
            id: "mailpit-test".into(),
            title: "Send a quick test email from the terminal".into(),
            category: "Debug".into(),
            summary: "Verify Mailpit is accepting SMTP messages right away with `curl`.".into(),
            command: Some(format!(
                "printf 'Subject: Test\\r\\n\\r\\nHello from ManageApps!' | curl --url smtp://127.0.0.1:{smtp_port} --mail-from dev@local.test --mail-rcpt you@local.test --upload-file -"
            )),
            note: None,
        },
        ToolTip {
            id: "mailpit-api".into(),
            title: "Query captured emails via REST API (great for E2E tests)".into(),
            category: "Workflow".into(),
            summary: "Read latest emails or assert verification links programmatically in Playwright/Cypress tests.".into(),
            command: Some("curl -s http://127.0.0.1:8025/api/v1/messages | head -c 400".into()),
            note: None,
        },
    ]
}

fn nginx_tips(ver: &str, port: u16) -> Vec<ToolTip> {
    vec![
        ToolTip {
            id: "nginx-isolated".into(),
            title: "Isolated ManageApps Nginx config (no sudo needed)".into(),
            category: "ManageApps".into(),
            summary: "ManageApps generates a clean, non-root `nginx.conf` inside `~/.manage-apps/data/nginx/<version>/` so it never conflicts with Homebrew's `/opt/homebrew/etc/nginx`.".into(),
            command: Some(format!(
                "manage-apps service start nginx {ver}\ncurl -i http://127.0.0.1:{port}"
            )),
            note: Some("Edit `~/.manage-apps/data/nginx/<ver>/www/index.html` or customize its port above.".into()),
        },
        ToolTip {
            id: "nginx-test".into(),
            title: "Test an nginx.conf before reloading".into(),
            category: "Debug".into(),
            summary: "Always validate syntax and upstream blocks with `-t` before restarting.".into(),
            command: Some(format!(
                "nginx -t -c ~/.manage-apps/data/nginx/{ver}/nginx.conf"
            )),
            note: None,
        },
        ToolTip {
            id: "nginx-proxy-snippet".into(),
            title: "Reverse proxy location snippet for Node / Python / Go apps".into(),
            category: "Workflow".into(),
            summary: "Forward HTTP and WebSocket headers cleanly to a local backend.".into(),
            command: Some("location / {\n    proxy_pass http://127.0.0.1:3000;\n    proxy_set_header Host $host;\n    proxy_set_header X-Real-IP $remote_addr;\n    proxy_set_header Upgrade $http_upgrade;\n    proxy_set_header Connection \"upgrade\";\n}".into()),
            note: None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_tools_have_tips_with_interpolation() {
        for &tool in ToolId::all() {
            let tips = tips_for_tool(tool, Some("9.9.9"), Some(5439));
            assert!(!tips.is_empty(), "expected tips for {tool}");
        }
        let pg_tips = tips_for_tool(ToolId::Postgres, Some("17"), Some(5439));
        assert!(
            pg_tips
                .iter()
                .any(|t| t.command.as_deref().unwrap_or("").contains("5439"))
        );
        let py_tips = tips_for_tool(ToolId::Python, Some("3.12.13"), None);
        assert!(
            py_tips
                .iter()
                .any(|t| t.command.as_deref().unwrap_or("").contains("venv"))
        );
    }
}
