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
    pg_port: Option<u16>,
) -> Vec<ToolTip> {
    let ver = active_version.unwrap_or(match tool {
        ToolId::Node => "22",
        ToolId::Pnpm => "12",
        ToolId::Python => "3.12",
        ToolId::Php => "8.4",
        ToolId::Postgres => "17",
    });
    let port = pg_port.unwrap_or(5432);

    match tool {
        ToolId::Python => python_tips(ver),
        ToolId::Postgres => postgres_tips(ver, port),
        ToolId::Php => php_tips(ver),
        ToolId::Node => node_tips(ver),
        ToolId::Pnpm => pnpm_tips(ver),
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
