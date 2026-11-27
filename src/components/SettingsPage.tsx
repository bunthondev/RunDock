import { useEffect, useState } from "react";
import {
  CheckCircle2,
  Copy,
  Download,
  RefreshCw,
  Terminal,
  Upload,
  Wrench,
  XCircle,
} from "lucide-react";
import { api } from "../api";
import type { DoctorReport } from "../types";

interface SettingsPageProps {
  doctor: DoctorReport | null;
  onChanged: () => Promise<void>;
  onNotify: (msg: string, type?: "success" | "error") => void;
}

export function SettingsPage({ doctor, onChanged, onNotify }: SettingsPageProps) {
  const [busy, setBusy] = useState(false);
  const [keepInTray, setKeepInTray] = useState(true);
  const [appVersion, setAppVersion] = useState("");
  const [snapshotJson, setSnapshotJson] = useState("");

  useEffect(() => {
    void api
      .appVersion()
      .then(setAppVersion)
      .catch(() => {});
    void api
      .getKeepInTray()
      .then(setKeepInTray)
      .catch(() => {});
  }, []);

  const handleToggleTray = async () => {
    const next = !keepInTray;
    setBusy(true);
    try {
      const saved = await api.setKeepInTray(next);
      setKeepInTray(saved);
      onNotify(
        saved
          ? "Closing the window will keep RunDock in the menu bar"
          : "Closing the window will quit RunDock",
        "success"
      );
    } catch (err) {
      onNotify(`Failed to update preference: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  const handleCheckUpdates = async () => {
    try {
      await api.checkForUpdates();
    } catch (err) {
      onNotify(`Failed to check for updates: ${String(err)}`, "error");
    }
  };

  const handleRebuildShims = async () => {
    setBusy(true);
    try {
      const shims = await api.rebuildShims();
      onNotify(`Rebuilt ${shims.length} shims`, "success");
      await onChanged();
    } catch (err) {
      onNotify(`Failed to rebuild shims: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  const handleInstallCli = async () => {
    setBusy(true);
    try {
      const dest = await api.installCliBinary();
      onNotify(`Installed CLI to ${dest}`, "success");
      await onChanged();
    } catch (err) {
      onNotify(String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const handleConfigureZsh = async () => {
    setBusy(true);
    try {
      const rc = await api.configureShellZshrc();
      onNotify(`Updated ${rc}. Open a new terminal or run 'source ~/.zshrc'.`, "success");
      await onChanged();
    } catch (err) {
      onNotify(`Failed to update ~/.zshrc: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  const handleExportSetup = async () => {
    setBusy(true);
    try {
      const json = await api.exportSetupJson();
      setSnapshotJson(json);
      await navigator.clipboard.writeText(json).catch(() => {});
      onNotify("Exported setup snapshot & copied to clipboard", "success");
    } catch (err) {
      onNotify(`Export failed: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  const handleImportSetup = async () => {
    const trimmed = snapshotJson.trim();
    if (!trimmed) {
      onNotify("Paste an exported RunDock JSON snapshot first", "error");
      return;
    }
    setBusy(true);
    try {
      const snap = await api.importSetupJson(trimmed);
      onNotify(
        `Imported ${Object.keys(snap.defaults).length} default(s) & ${snap.projects.length} project(s)`,
        "success"
      );
      await onChanged();
    } catch (err) {
      onNotify(`Import failed: ${String(err)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="page-header">
        <div>
          <h1 className="page-title">Shell & Setup</h1>
          <p className="page-subtitle">
            Configure PATH shims and the companion <span className="mono">rundock</span> CLI.
          </p>
        </div>
        <div className="version-actions">
          <button className="btn" disabled={busy} onClick={handleRebuildShims}>
            <RefreshCw size={14} />
            Rebuild Shims
          </button>
          <button className="btn btn-primary" disabled={busy} onClick={handleConfigureZsh}>
            <Terminal size={14} />
            Auto-Configure ~/.zshrc
          </button>
        </div>
      </div>

      {doctor && (
        <div className="card">
          <div className="section-header">
            <h2 className="section-title">Environment Health</h2>
            {!doctor.cli_installed && (
              <button className="btn btn-sm" disabled={busy} onClick={handleInstallCli}>
                <Wrench size={13} />
                Install CLI Binary
              </button>
            )}
          </div>

          <div className="version-list">
            <div className="version-row">
              <span>Platform</span>
              <span className="mono">{doctor.platform}</span>
            </div>
            <div className="version-row">
              <span>Storage Directory</span>
              <span className="mono">{doctor.home_dir}</span>
            </div>
            <div className="version-row">
              <span>Shims Directory</span>
              <span className="mono">
                {doctor.shims_dir} ({doctor.shim_count} shims)
              </span>
            </div>
            <div className="version-row">
              <div>
                <div>Shims in PATH</div>
                {!doctor.shims_on_path && doctor.shell_rc_configured && (
                  <div style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 2 }}>
                    Active in new terminals (run <span className="mono">source ~/.zshrc</span> in open shells)
                  </div>
                )}
              </div>
              {doctor.shims_on_path ? (
                <span className="pill pill-active">
                  <CheckCircle2 size={12} /> Active
                </span>
              ) : doctor.shell_rc_configured ? (
                <span className="pill pill-active">
                  <CheckCircle2 size={12} /> Configured ({doctor.configured_shell_files.join(", ")})
                </span>
              ) : (
                <span className="pill pill-warn">
                  <XCircle size={12} /> Not configured
                </span>
              )}
            </div>
            <div className="version-row">
              <span>CLI Binary ({doctor.cli_path})</span>
              {doctor.cli_installed ? (
                <span className="pill pill-active">
                  <CheckCircle2 size={12} /> Installed
                </span>
              ) : (
                <span className="pill pill-warn">Not installed yet</span>
              )}
            </div>
          </div>
        </div>
      )}

      <div className="card">
        <div className="section-header">
          <h2 className="section-title">Menu Bar & System Tray</h2>
        </div>
        <div className="version-row">
          <div>
            <div style={{ fontWeight: 550 }}>Keep running in menu bar when closing window</div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 2 }}>
              Quick-switch Node, pnpm, Python, PHP, and PostgreSQL versions or start/stop
              PostgreSQL clusters directly from the macOS menu bar. Use &ldquo;Quit RunDock&rdquo;
              in the menu bar to exit completely.
            </div>
          </div>
          <button
            className={`btn btn-sm ${keepInTray ? "btn-primary" : ""}`}
            disabled={busy}
            onClick={handleToggleTray}
          >
            {keepInTray ? "Enabled" : "Disabled"}
          </button>
        </div>
      </div>

      <div className="card">
        <div className="section-header">
          <h2 className="section-title">Updates</h2>
        </div>
        <div className="version-row">
          <div>
            <div style={{ fontWeight: 550 }}>
              Installed version: {appVersion ? `RunDock ${appVersion}` : "—"}
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 2 }}>
              RunDock checks GitHub for a new release once a day at launch. Signed updates
              install in place and RunDock reopens by itself.
            </div>
          </div>
          <button className="btn btn-sm" onClick={handleCheckUpdates}>
            <RefreshCw size={14} />
            Check for Updates
          </button>
        </div>
      </div>

      <div className="card">
        <div className="section-header">
          <h2 className="section-title">Manual Shell Configuration</h2>
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          {(doctor?.shell_snippets ?? []).map((item) => (
            <div key={item.shell}>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  marginBottom: 6,
                }}
              >
                <span style={{ fontWeight: 550 }}>
                  {item.shell}{" "}
                  <span className="mono" style={{ fontSize: 12, color: "var(--text-muted)" }}>
                    ({item.rc_file})
                  </span>
                </span>
                <button
                  className="btn btn-sm"
                  onClick={() => {
                    void navigator.clipboard.writeText(item.snippet);
                    onNotify(`Copied ${item.shell} snippet`, "success");
                  }}
                >
                  <Copy size={12} />
                  Copy
                </button>
              </div>
              <pre className="code-block">{item.snippet}</pre>
            </div>
          ))}
        </div>
      </div>

      <div className="card">
        <div className="section-header">
          <h2 className="section-title">Export & Import Setup</h2>
          <div className="version-actions">
            <button className="btn btn-sm" disabled={busy} onClick={handleExportSetup}>
              <Download size={13} />
              Export JSON
            </button>
            <button
              className="btn btn-primary btn-sm"
              disabled={busy || !snapshotJson.trim()}
              onClick={handleImportSetup}
            >
              <Upload size={13} />
              Import JSON
            </button>
          </div>
        </div>
        <p style={{ fontSize: 12.5, color: "var(--text-secondary)", marginBottom: 10 }}>
          Sync your global runtime defaults, service ports, and registered projects across Macs
          (also available via <span className="mono">rundock export</span> /{" "}
          <span className="mono">rundock import</span>).
        </p>
        <textarea
          className="textarea"
          placeholder='Click "Export JSON" to generate a snapshot, or paste an exported snapshot here to import...'
          value={snapshotJson}
          onChange={(e) => setSnapshotJson(e.target.value)}
        />
      </div>

      <div className="card">
        <div className="section-header">
          <h2 className="section-title">CLI Quick Reference</h2>
        </div>
        <pre className="code-block">{`# Install runtimes, package managers & services
rundock install node 22
rundock install go latest
rundock install bun latest
rundock install caddy latest
rundock install mailpit latest

# Switch global or project-local versions
rundock use php 8.4 --local
rundock tips python

# Manage local services & inspect listening ports
rundock pg start 17
rundock service start mailpit latest
rundock ports`}</pre>
      </div>
    </>
  );
}
