import { useEffect, useMemo, useState } from "react";
import {
  Check,
  Copy,
  Download,
  FileText,
  Layers,
  Lightbulb,
  Loader2,
  Play,
  RefreshCw,
  Search,
  Square,
  Trash2,
  X,
} from "lucide-react";
import { api } from "../api";
import { TipsSection } from "./TipsSection";
import {
  SOURCE_LABEL,
  TOOL_ACCENT,
  formatBytes,
  type InstallProgress,
  type InstallSource,
  type PostgresServiceStatus,
  type RemoteVersion,
  type ToolOverview,
} from "../types";

function sourcePillClass(source: InstallSource): string {
  switch (source) {
    case "homebrew":
      return "pill pill-brew";
    case "nvm":
      return "pill pill-nvm";
    case "corepack":
      return "pill pill-corepack";
    case "postgres_app":
      return "pill pill-pgapp";
    default:
      return "pill";
  }
}

interface ToolPageProps {
  overview: ToolOverview;
  activeProgress: InstallProgress | null;
  onChanged: () => Promise<void>;
  onNotify: (msg: string, type?: "success" | "error") => void;
}

export function ToolPage({
  overview,
  activeProgress,
  onChanged,
  onNotify,
}: ToolPageProps) {
  const tool = overview.metadata.id;
  const accent = TOOL_ACCENT[tool];
  const [remote, setRemote] = useState<RemoteVersion[]>([]);
  const [loadingRemote, setLoadingRemote] = useState(false);
  const [busyVersion, setBusyVersion] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<"versions" | "tips">("versions");
  const [search, setSearch] = useState("");
  const [ltsOnly, setLtsOnly] = useState(false);
  const [portDrafts, setPortDrafts] = useState<Record<string, string>>({});
  const [logsModal, setLogsModal] = useState<{ version: string; content: string } | null>(
    null
  );

  const installedSet = useMemo(
    () => new Set(overview.installed.map((v) => v.version)),
    [overview.installed]
  );

  const pgByVersion = useMemo(() => {
    const m = new Map<string, PostgresServiceStatus>();
    for (const s of overview.postgres_services) {
      m.set(s.version, s);
    }
    return m;
  }, [overview.postgres_services]);

  const loadRemote = async (forceRefresh = false) => {
    setLoadingRemote(true);
    try {
      const list = await api.getRemoteVersions(tool, forceRefresh);
      setRemote(list);
    } catch (err) {
      onNotify(`Failed to load ${overview.metadata.name} versions: ${String(err)}`, "error");
    } finally {
      setLoadingRemote(false);
    }
  };

  useEffect(() => {
    setActiveTab("versions");
    setSearch("");
    setLtsOnly(false);
    void loadRemote(false);
  }, [tool]);

  const filteredRemote = useMemo(() => {
    const q = search.trim().toLowerCase();
    return remote.filter((v) => {
      if (ltsOnly && !v.lts) return false;
      if (!q) return true;
      return (
        v.version.toLowerCase().includes(q) ||
        (v.lts?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [remote, search, ltsOnly]);

  const handleInstall = async (version: string) => {
    setBusyVersion(version);
    try {
      const res = await api.installVersion(tool, version);
      onNotify(`Installed ${overview.metadata.name} ${res.version}`, "success");
      await onChanged();
    } catch (err) {
      onNotify(`Install failed: ${String(err)}`, "error");
    } finally {
      setBusyVersion(null);
    }
  };

  const handleUninstall = async (version: string) => {
    setBusyVersion(version);
    try {
      await api.uninstallVersion(tool, version);
      onNotify(`Removed ${overview.metadata.name} ${version}`, "success");
      await onChanged();
    } catch (err) {
      onNotify(`Uninstall failed: ${String(err)}`, "error");
    } finally {
      setBusyVersion(null);
    }
  };

  const handleSetGlobal = async (version: string) => {
    setBusyVersion(version);
    try {
      await api.setGlobalVersion(tool, version);
      onNotify(`Global ${overview.metadata.name} set to ${version}`, "success");
      await onChanged();
    } catch (err) {
      onNotify(`Switch failed: ${String(err)}`, "error");
    } finally {
      setBusyVersion(null);
    }
  };

  const handlePgAction = async (
    version: string,
    action: "init" | "start" | "stop" | "port" | "logs"
  ) => {
    setBusyVersion(version);
    try {
      if (action === "init") {
        await api.postgresInit(version);
        onNotify(`Initialized PostgreSQL ${version} data cluster`, "success");
      } else if (action === "start") {
        const st = await api.postgresStart(version);
        onNotify(`PostgreSQL ${st.version} running on port ${st.port}`, "success");
      } else if (action === "stop") {
        await api.postgresStop(version);
        onNotify(`Stopped PostgreSQL ${version}`, "success");
      } else if (action === "port") {
        const rawPort = Number(portDrafts[version] ?? pgByVersion.get(version)?.port ?? 5432);
        if (!Number.isInteger(rawPort) || rawPort < 1024 || rawPort > 65535) {
          onNotify("Port must be between 1024 and 65535", "error");
          return;
        }
        await api.postgresSetPort(version, rawPort);
        onNotify(`Configured PostgreSQL ${version} port -> ${rawPort}`, "success");
      } else if (action === "logs") {
        const content = await api.postgresLogs(version, 150);
        setLogsModal({
          version,
          content: content || "(No log output yet)",
        });
        return;
      }
      await onChanged();
    } catch (err) {
      onNotify(`PostgreSQL action failed: ${String(err)}`, "error");
    } finally {
      setBusyVersion(null);
    }
  };

  const toolProgress = activeProgress?.tool === tool ? activeProgress : null;

  return (
    <>
      <div className="page-header">
        <div>
          <div className="page-title-row">
            <span
              className="tool-dot"
              style={{ background: accent, width: 12, height: 12 }}
            />
            <h1 className="page-title">{overview.metadata.name}</h1>
            {overview.active_version && (
              <span className="pill pill-active">
                <Check size={11} />
                {overview.global_default
                  ? `Selected ${overview.active_version}`
                  : `Active (${overview.active_source ?? "System"}) · ${overview.active_version}`}
              </span>
            )}
          </div>
          <p className="page-subtitle">{overview.metadata.description}</p>
          <div className="meta-chips">
            {overview.metadata.binaries.map((b) => (
              <span key={b} className="pill">
                {b}
              </span>
            ))}
          </div>
        </div>
        <button
          className="btn"
          onClick={() => loadRemote(true)}
          disabled={loadingRemote}
        >
          <RefreshCw size={14} className={loadingRemote ? "spin" : ""} />
          Refresh Catalog
        </button>
      </div>

      {toolProgress && toolProgress.stage !== "done" && (
        <div className="progress-banner">
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              fontSize: 13,
            }}
          >
            <span style={{ fontWeight: 550 }}>
              {toolProgress.stage === "extracting"
                ? `Extracting ${overview.metadata.name} ${toolProgress.version}...`
                : `Downloading ${overview.metadata.name} ${toolProgress.version}...`}
            </span>
            <span className="mono" style={{ fontSize: 12, color: "var(--text-secondary)" }}>
              {toolProgress.percent !== null
                ? `${toolProgress.percent.toFixed(1)}% · ${formatBytes(toolProgress.downloaded)}`
                : toolProgress.downloaded > 0
                  ? formatBytes(toolProgress.downloaded)
                  : "Working..."}
            </span>
          </div>
          <div className="progress-track">
            <div
              className="progress-fill"
              style={{
                width:
                  toolProgress.stage === "extracting"
                    ? "100%"
                    : `${Math.min(100, toolProgress.percent ?? 15)}%`,
              }}
            />
          </div>
        </div>
      )}

      <div className="tab-bar">
        <button
          className={`tab-btn ${activeTab === "versions" ? "active" : ""}`}
          onClick={() => setActiveTab("versions")}
        >
          <Layers size={14} />
          Versions & Releases
          <span className="pill" style={{ padding: "1px 6px" }}>
            {overview.installed.length}
          </span>
        </button>
        <button
          className={`tab-btn ${activeTab === "tips" ? "active" : ""}`}
          onClick={() => setActiveTab("tips")}
        >
          <Lightbulb size={14} color={activeTab === "tips" ? "#fbbf24" : undefined} />
          Tips & Tricks
          <span className="pill" style={{ padding: "1px 6px" }}>
            {overview.tips.length}
          </span>
        </button>
      </div>

      {activeTab === "tips" ? (
        <TipsSection
          toolName={overview.metadata.name}
          tips={overview.tips}
          onNotify={onNotify}
        />
      ) : (
        <>
          {/* Installed Versions */}
      <div className="card">
        <div className="section-header">
          <h2 className="section-title">
            Installed Versions ({overview.installed.length})
          </h2>
          <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
            Auto-detected files: {overview.metadata.version_files.join(", ")}
          </span>
        </div>

        {overview.installed.length === 0 ? (
          <div className="empty-state">
            No {overview.metadata.name} versions installed yet. Pick a version below to download.
          </div>
        ) : (
          <div className="version-list">
            {overview.installed.map((item) => {
              const pg = pgByVersion.get(item.version);
              const isBusy = busyVersion === item.version;

              return (
                <div
                  key={item.version}
                  className={`version-row ${item.is_active ? "version-row-active" : ""}`}
                  style={{ flexDirection: "column", alignItems: "stretch" }}
                >
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 12,
                    }}
                  >
                    <div className="version-row-main">
                      <span className="version-number">{item.version}</span>
                      {item.is_global_default ? (
                        <span className="pill pill-active">
                          <Check size={11} />
                          Selected (Global)
                        </span>
                      ) : item.is_active ? (
                        <span className="pill pill-active">
                          <Check size={11} />
                          Active Now ({SOURCE_LABEL[item.source]})
                        </span>
                      ) : null}
                      <span className={sourcePillClass(item.source)}>
                        {item.formula
                          ? `${SOURCE_LABEL[item.source]} · ${item.formula}`
                          : SOURCE_LABEL[item.source]}
                      </span>
                      {item.size_bytes > 0 && (
                        <span className="pill">{formatBytes(item.size_bytes)}</span>
                      )}
                      <span
                        className="mono"
                        style={{
                          fontSize: 11.5,
                          color: "var(--text-muted)",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                        }}
                      >
                        {item.path}
                      </span>
                    </div>

                    <div className="version-actions">
                      {!item.is_global_default && (
                        <button
                          className="btn btn-primary btn-sm"
                          disabled={isBusy}
                          onClick={() => handleSetGlobal(item.version)}
                        >
                          Set Global
                        </button>
                      )}
                      {item.source === "managed" ? (
                        <button
                          className="btn btn-danger btn-sm"
                          disabled={isBusy}
                          onClick={() => handleUninstall(item.version)}
                          title="Uninstall version"
                        >
                          <Trash2 size={13} />
                          Uninstall
                        </button>
                      ) : (
                        <span
                          className="pill"
                          title={`Detected from ${SOURCE_LABEL[item.source]}. Manage removal via ${SOURCE_LABEL[item.source]}.`}
                        >
                          External
                        </span>
                      )}
                    </div>
                  </div>

                  {pg && (
                    <div className="pg-panel">
                      <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                        <span className={`pill ${pg.running ? "pill-active" : ""}`}>
                          {pg.running ? `Running (PID ${pg.pid ?? "?"})` : pg.initialized ? "Stopped" : "Not Initialized"}
                        </span>

                        <div style={{ display: "flex", alignItems: "center", gap: 5 }}>
                          <span style={{ fontSize: 12, color: "var(--text-muted)" }}>Port</span>
                          <input
                            className="input mono"
                            style={{ width: 76, padding: "3px 7px", fontSize: 12 }}
                            value={portDrafts[item.version] ?? String(pg.port)}
                            onChange={(e) =>
                              setPortDrafts((prev) => ({
                                ...prev,
                                [item.version]: e.target.value,
                              }))
                            }
                            disabled={pg.running}
                          />
                          {!pg.running &&
                            portDrafts[item.version] !== undefined &&
                            Number(portDrafts[item.version]) !== pg.port && (
                              <button
                                className="btn btn-sm"
                                disabled={isBusy}
                                onClick={() => handlePgAction(item.version, "port")}
                              >
                                Save
                              </button>
                            )}
                        </div>

                        <button
                          className="btn btn-sm"
                          onClick={() => {
                            void navigator.clipboard.writeText(pg.connection_url);
                            onNotify(`Copied ${pg.connection_url}`, "success");
                          }}
                          title="Copy PostgreSQL connection URL"
                        >
                          <Copy size={12} />
                          <span className="mono" style={{ fontSize: 11.5 }}>
                            {pg.connection_url}
                          </span>
                        </button>
                      </div>

                      <div className="version-actions">
                        {!pg.initialized ? (
                          <button
                            className="btn btn-sm"
                            disabled={isBusy}
                            onClick={() => handlePgAction(item.version, "init")}
                          >
                            Init Cluster
                          </button>
                        ) : null}

                        {pg.running ? (
                          <button
                            className="btn btn-danger btn-sm"
                            disabled={isBusy}
                            onClick={() => handlePgAction(item.version, "stop")}
                          >
                            <Square size={12} />
                            Stop
                          </button>
                        ) : (
                          <button
                            className="btn btn-success btn-sm"
                            disabled={isBusy}
                            onClick={() => handlePgAction(item.version, "start")}
                          >
                            <Play size={12} />
                            Start
                          </button>
                        )}

                        <button
                          className="btn btn-sm"
                          disabled={isBusy}
                          onClick={() => handlePgAction(item.version, "logs")}
                        >
                          <FileText size={12} />
                          Logs
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Remote Catalog */}
      <div className="card">
        <div className="section-header" style={{ flexWrap: "wrap" }}>
          <h2 className="section-title">
            Available Releases ({filteredRemote.length})
          </h2>
          <div className="search-bar">
            {tool === "node" && (
              <button
                className={`btn btn-sm ${ltsOnly ? "btn-primary" : ""}`}
                onClick={() => setLtsOnly((v) => !v)}
              >
                LTS Only
              </button>
            )}
            <div style={{ position: "relative" }}>
              <Search
                size={13}
                style={{
                  position: "absolute",
                  left: 10,
                  top: "50%",
                  transform: "translateY(-50%)",
                  color: "var(--text-muted)",
                }}
              />
              <input
                className="input"
                style={{ paddingLeft: 30, width: 210 }}
                placeholder="Filter version (e.g. 22, 8.4)..."
                value={search}
                onChange={(e) => setSearch(e.target.value)}
              />
            </div>
          </div>
        </div>

        {loadingRemote && remote.length === 0 ? (
          <div className="empty-state">
            <Loader2 size={18} className="spin" style={{ marginBottom: 6 }} />
            <div>Fetching upstream {overview.metadata.name} releases...</div>
          </div>
        ) : filteredRemote.length === 0 ? (
          <div className="empty-state">No matching versions found.</div>
        ) : (
          <div className="remote-scroll">
            {filteredRemote.map((item) => {
              const isInstalled = installedSet.has(item.version);
              const isBusy = busyVersion === item.version;
              return (
                <div key={item.version} className="remote-row">
                  <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                    <span className="mono" style={{ fontWeight: 600 }}>
                      {item.version}
                    </span>
                    {item.lts && <span className="pill pill-lts">LTS</span>}
                  </div>
                  <div className="mono" style={{ fontSize: 12, color: "var(--text-muted)" }}>
                    {item.released_at ?? "—"}
                  </div>
                  <div className="mono" style={{ fontSize: 12, color: "var(--text-muted)" }}>
                    {item.size_bytes ? formatBytes(item.size_bytes) : "—"}
                  </div>
                  <div style={{ display: "flex", justifyContent: "flex-end" }}>
                    {isInstalled ? (
                      <span className="pill pill-active">
                        <Check size={11} />
                        Installed
                      </span>
                    ) : (
                      <button
                        className="btn btn-primary btn-sm"
                        disabled={busyVersion !== null}
                        onClick={() => handleInstall(item.version)}
                      >
                        {isBusy ? (
                          <Loader2 size={12} className="spin" />
                        ) : (
                          <Download size={12} />
                        )}
                        {isBusy ? "Installing" : "Install"}
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
        </>
      )}

      {logsModal && (
        <div className="modal-backdrop" onClick={() => setLogsModal(null)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="section-header" style={{ marginBottom: 0 }}>
              <h3 className="section-title">
                PostgreSQL {logsModal.version} Logs
              </h3>
              <button className="btn btn-sm" onClick={() => setLogsModal(null)}>
                <X size={14} />
                Close
              </button>
            </div>
            <pre className="code-block modal-logs">{logsModal.content}</pre>
          </div>
        </div>
      )}
    </>
  );
}
