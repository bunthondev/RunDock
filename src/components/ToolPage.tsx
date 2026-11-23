import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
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
  type LocalServiceStatus,
  type PostgresServiceStatus,
  type RemoteVersion,
  type ToolOverview,
  type UninstallPlan,
} from "../types";

function sourcePillClass(source: InstallSource): string {
  switch (source) {
    case "homebrew":
      return "pill pill-brew";
    case "nvm":
      return "pill pill-nvm";
    case "proto":
      return "pill pill-proto";
    case "corepack":
      return "pill pill-corepack";
    case "postgres_app":
      return "pill pill-pgapp";
    case "system":
      return "pill pill-system";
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
  const [activeTab, setActiveTab] = useState<"versions" | "tips">(() => {
    if (
      typeof window !== "undefined" &&
      new URLSearchParams(window.location.search).get("view") === "tips"
    ) {
      return "tips";
    }
    return "versions";
  });
  const [search, setSearch] = useState("");
  const [ltsOnly, setLtsOnly] = useState(false);
  const [portDrafts, setPortDrafts] = useState<Record<string, string>>({});
  const [uiPortDrafts, setUiPortDrafts] = useState<Record<string, string>>({});
  const [logsModal, setLogsModal] = useState<{
    title: string;
    content: string;
  } | null>(null);
  const [uninstallConfirm, setUninstallConfirm] =
    useState<UninstallPlan | null>(null);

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

  const localSvcByVersion = useMemo(() => {
    const m = new Map<string, LocalServiceStatus>();
    for (const s of overview.local_services) {
      m.set(s.version, s);
    }
    return m;
  }, [overview.local_services]);

  const loadRemote = async (forceRefresh = false) => {
    if (!overview.metadata.supports_remote_install) {
      setRemote([]);
      return;
    }
    setLoadingRemote(true);
    try {
      const list = await api.getRemoteVersions(tool, forceRefresh);
      setRemote(list);
    } catch (err) {
      onNotify(
        `Failed to load ${overview.metadata.name} versions: ${String(err)}`,
        "error"
      );
    } finally {
      setLoadingRemote(false);
    }
  };

  useEffect(() => {
    const forceTips =
      typeof window !== "undefined" &&
      new URLSearchParams(window.location.search).get("view") === "tips";
    setActiveTab(forceTips ? "tips" : "versions");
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

  const handleRequestUninstall = async (version: string) => {
    try {
      const plan = await api.getUninstallPlan(tool, version);
      setUninstallConfirm(plan);
    } catch (err) {
      onNotify(`Could not prepare uninstall: ${String(err)}`, "error");
    }
  };

  const handleConfirmUninstall = async () => {
    if (!uninstallConfirm) return;
    const targetVer = uninstallConfirm.version;
    setBusyVersion(targetVer);
    try {
      await api.uninstallVersion(tool, targetVer);
      setUninstallConfirm(null);
      onNotify(`Uninstalled ${overview.metadata.name} ${targetVer}`, "success");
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
        const rawPort = Number(
          portDrafts[version] ?? pgByVersion.get(version)?.port ?? 5432
        );
        if (!Number.isInteger(rawPort) || rawPort < 1024 || rawPort > 65535) {
          onNotify("Port must be between 1024 and 65535", "error");
          return;
        }
        await api.postgresSetPort(version, rawPort);
        onNotify(`Configured PostgreSQL ${version} port -> ${rawPort}`, "success");
      } else if (action === "logs") {
        const content = await api.postgresLogs(version, 150);
        setLogsModal({
          title: `PostgreSQL ${version} Logs`,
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

  const handleLocalSvcAction = async (
    version: string,
    action: "start" | "stop" | "port" | "logs"
  ) => {
    setBusyVersion(version);
    try {
      const svc = localSvcByVersion.get(version);
      if (action === "start") {
        const st = await api.serviceStart(tool, version);
        onNotify(
          `${overview.metadata.name} ${st.version} running at ${st.url}`,
          "success"
        );
      } else if (action === "stop") {
        await api.serviceStop(tool, version);
        onNotify(`Stopped ${overview.metadata.name} ${version}`, "success");
      } else if (action === "port") {
        const rawPort = Number(portDrafts[version] ?? svc?.port ?? 8080);
        if (!Number.isInteger(rawPort) || rawPort < 1024 || rawPort > 65535) {
          onNotify("Port must be between 1024 and 65535", "error");
          return;
        }
        let uiPort: number | undefined;
        if (tool === "mailpit") {
          const rawUi = Number(
            uiPortDrafts[version] ?? svc?.secondary_port ?? 8025
          );
          if (!Number.isInteger(rawUi) || rawUi < 1024 || rawUi > 65535) {
            onNotify("UI Port must be between 1024 and 65535", "error");
            return;
          }
          uiPort = rawUi;
        }
        await api.serviceSetPorts(tool, version, rawPort, uiPort);
        onNotify(
          `Updated ${overview.metadata.name} ${version} port -> ${rawPort}`,
          "success"
        );
      } else if (action === "logs") {
        const content = await api.serviceLogs(tool, version, 150);
        setLogsModal({
          title: `${overview.metadata.name} ${version} Logs`,
          content: content || "(No log output yet)",
        });
        return;
      }
      await onChanged();
    } catch (err) {
      onNotify(`${overview.metadata.name} action failed: ${String(err)}`, "error");
    } finally {
      setBusyVersion(null);
    }
  };

  const toolProgress = activeProgress?.tool === tool ? activeProgress : null;

  const isVersionRunning = (ver: string): boolean => {
    const pg = pgByVersion.get(ver);
    if (pg) return pg.running;
    const svc = localSvcByVersion.get(ver);
    if (svc) return svc.running;
    return false;
  };

  const startedVersions = overview.metadata.is_service
    ? overview.installed.filter((v) => isVersionRunning(v.version))
    : [];
  const stoppedVersions = overview.metadata.is_service
    ? overview.installed.filter((v) => !isVersionRunning(v.version))
    : [];

  const activeRuntimeVersions = !overview.metadata.is_service
    ? overview.installed.filter((v) => v.is_active)
    : [];
  const otherRuntimeVersions = !overview.metadata.is_service
    ? overview.installed.filter((v) => !v.is_active)
    : [];

  const renderInstalledRow = (item: (typeof overview.installed)[number]) => {
    const pg = pgByVersion.get(item.version);
    const svc = localSvcByVersion.get(item.version);
    const isBusy = busyVersion === item.version;
    const running = (pg?.running ?? false) || (svc?.running ?? false);

    return (
      <div
        key={item.version}
        className={`version-row ${
          running
            ? "version-row-running"
            : item.is_active
              ? "version-row-active"
              : ""
        }`}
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

            {overview.metadata.is_service && (
              running ? (
                <span className="flag-started">
                  <span className="live-dot" />
                  Started
                </span>
              ) : pg && !pg.initialized ? (
                <span className="flag-uninit">Not Initialized</span>
              ) : (
                <span className="flag-stopped">
                  <span className="stopped-dot" />
                  Stopped
                </span>
              )
            )}

            {item.is_global_default ? (
              <span className="pill pill-active">
                <Check size={11} />
                CLI Default
              </span>
            ) : item.is_active ? (
              <span className="pill pill-active">
                <Check size={11} />
                Active ({SOURCE_LABEL[item.source]})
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
              {pg ? pg.data_dir : item.path}
            </span>
          </div>

          <div className="version-actions">
            {!item.is_global_default && (
              <button
                className="btn btn-primary btn-sm"
                disabled={isBusy}
                onClick={() => handleSetGlobal(item.version)}
              >
                Set Default
              </button>
            )}
            <button
              className="btn btn-danger btn-sm"
              disabled={isBusy}
              onClick={() => void handleRequestUninstall(item.version)}
              title={`Uninstall ${overview.metadata.name} ${item.version} (${SOURCE_LABEL[item.source]})`}
            >
              {isBusy ? (
                <Loader2 size={13} className="spin" />
              ) : (
                <Trash2 size={13} />
              )}
              Uninstall
            </button>
          </div>
        </div>

        {pg && (
          <div className="pg-panel">
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 10,
                flexWrap: "wrap",
              }}
            >
              {pg.running && pg.pid && (
                <span className="pill">PID {pg.pid}</span>
              )}

              <span className="pill">Data: {pg.data_source}</span>

              <div style={{ display: "flex", alignItems: "center", gap: 5 }}>
                <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  Port
                </span>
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

        {svc && (
          <div className="pg-panel">
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 10,
                flexWrap: "wrap",
              }}
            >
              {svc.running && svc.pid && (
                <span className="pill">PID {svc.pid}</span>
              )}

              <div style={{ display: "flex", alignItems: "center", gap: 5 }}>
                <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  {tool === "mailpit" ? "SMTP" : "Port"}
                </span>
                <input
                  className="input mono"
                  style={{ width: 72, padding: "3px 7px", fontSize: 12 }}
                  value={portDrafts[item.version] ?? String(svc.port)}
                  onChange={(e) =>
                    setPortDrafts((prev) => ({
                      ...prev,
                      [item.version]: e.target.value,
                    }))
                  }
                  disabled={svc.running}
                />
                {tool === "mailpit" && (
                  <>
                    <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                      Web UI
                    </span>
                    <input
                      className="input mono"
                      style={{ width: 72, padding: "3px 7px", fontSize: 12 }}
                      value={
                        uiPortDrafts[item.version] ??
                        String(svc.secondary_port ?? 8025)
                      }
                      onChange={(e) =>
                        setUiPortDrafts((prev) => ({
                          ...prev,
                          [item.version]: e.target.value,
                        }))
                      }
                      disabled={svc.running}
                    />
                  </>
                )}
                {!svc.running &&
                  ((portDrafts[item.version] !== undefined &&
                    Number(portDrafts[item.version]) !== svc.port) ||
                    (uiPortDrafts[item.version] !== undefined &&
                      Number(uiPortDrafts[item.version]) !==
                        (svc.secondary_port ?? 8025))) && (
                    <button
                      className="btn btn-sm"
                      disabled={isBusy}
                      onClick={() => handleLocalSvcAction(item.version, "port")}
                    >
                      Save
                    </button>
                  )}
              </div>

              <button
                className="btn btn-sm"
                onClick={() => {
                  void navigator.clipboard.writeText(svc.url);
                  onNotify(`Copied ${svc.url}`, "success");
                }}
                title="Copy service URL"
              >
                <Copy size={12} />
                <span className="mono" style={{ fontSize: 11.5 }}>
                  {svc.url}
                </span>
              </button>

              {svc.secondary_url && (
                <span className="pill" title="SMTP endpoint">
                  {svc.secondary_url}
                </span>
              )}
            </div>

            <div className="version-actions">
              {svc.running ? (
                <button
                  className="btn btn-danger btn-sm"
                  disabled={isBusy}
                  onClick={() => handleLocalSvcAction(item.version, "stop")}
                >
                  <Square size={12} />
                  Stop
                </button>
              ) : (
                <button
                  className="btn btn-success btn-sm"
                  disabled={isBusy}
                  onClick={() => handleLocalSvcAction(item.version, "start")}
                >
                  <Play size={12} />
                  Start
                </button>
              )}

              <button
                className="btn btn-sm"
                disabled={isBusy}
                onClick={() => handleLocalSvcAction(item.version, "logs")}
              >
                <FileText size={12} />
                Logs
              </button>
            </div>
          </div>
        )}
      </div>
    );
  };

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
        {overview.metadata.supports_remote_install && (
          <button
            className="btn"
            onClick={() => loadRemote(true)}
            disabled={loadingRemote}
          >
            <RefreshCw size={14} className={loadingRemote ? "spin" : ""} />
            Refresh Catalog
          </button>
        )}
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
            <span
              className="mono"
              style={{ fontSize: 12, color: "var(--text-secondary)" }}
            >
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
          <Lightbulb
            size={14}
            color={activeTab === "tips" ? "#fbbf24" : undefined}
          />
          Tips & Tricks
          <span className="pill" style={{ padding: "1px 6px" }}>
            {overview.tips.length}
          </span>
        </button>
      </div>

      {activeTab === "tips" ? (
        <TipsSection
          key={tool}
          toolName={overview.metadata.name}
          tips={overview.tips}
          onNotify={onNotify}
        />
      ) : (
        <>
          {overview.metadata.is_service ? (
            <>
              {/* Section 1: Started / Running Services */}
              <div
                className={`card ${startedVersions.length > 0 ? "card-running" : ""}`}
              >
                <div className="section-header">
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <h2 className="section-title">
                      Started ({startedVersions.length})
                    </h2>
                    {startedVersions.length > 0 && (
                      <span className="flag-started">
                        <span className="live-dot" />
                        Running
                      </span>
                    )}
                  </div>
                  <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                    Active local instances listening right now
                  </span>
                </div>

                {startedVersions.length === 0 ? (
                  <div className="empty-state" style={{ padding: "16px 14px" }}>
                    No {overview.metadata.name} instances started yet. Click{" "}
                    <strong>Start</strong> on an installed version below.
                  </div>
                ) : (
                  <div className="version-list">
                    {startedVersions.map(renderInstalledRow)}
                  </div>
                )}
              </div>

              {/* Section 2: Installed & Stopped Services */}
              <div className="card">
                <div className="section-header">
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <h2 className="section-title">
                      Installed — Stopped ({stoppedVersions.length})
                    </h2>
                    <span className="flag-stopped">
                      <span className="stopped-dot" />
                      Stopped
                    </span>
                  </div>
                  <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                    {overview.installed.length} total installed
                  </span>
                </div>

                {overview.installed.length === 0 ? (
                  <div className="empty-state">
                    No {overview.metadata.name} versions installed yet.{" "}
                    {overview.metadata.supports_remote_install
                      ? "Download one below."
                      : "Install via Homebrew (`brew install nginx`) and refresh."}
                  </div>
                ) : stoppedVersions.length === 0 ? (
                  <div className="empty-state" style={{ padding: "14px" }}>
                    All installed {overview.metadata.name} versions are currently started above.
                  </div>
                ) : (
                  <div className="version-list">
                    {stoppedVersions.map(renderInstalledRow)}
                  </div>
                )}
              </div>
            </>
          ) : (
            <>
              {/* Non-service Runtimes: Separate Selected vs Other Installed */}
              {activeRuntimeVersions.length > 0 && (
                <div className="card card-running">
                  <div className="section-header">
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <h2 className="section-title">Selected / Active Now</h2>
                      <span className="pill pill-active">
                        <Check size={11} />
                        Active
                      </span>
                    </div>
                    <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                      Auto-detected files: {overview.metadata.version_files.join(", ")}
                    </span>
                  </div>
                  <div className="version-list">
                    {activeRuntimeVersions.map(renderInstalledRow)}
                  </div>
                </div>
              )}

              <div className="card">
                <div className="section-header">
                  <h2 className="section-title">
                    {activeRuntimeVersions.length > 0
                      ? `Other Installed Versions (${otherRuntimeVersions.length})`
                      : `Installed Versions (${overview.installed.length})`}
                  </h2>
                  <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                    {overview.installed.length} total installed
                  </span>
                </div>

                {overview.installed.length === 0 ? (
                  <div className="empty-state">
                    No {overview.metadata.name} versions installed yet. Pick a version below to download.
                  </div>
                ) : otherRuntimeVersions.length === 0 ? (
                  <div className="empty-state" style={{ padding: "14px" }}>
                    Only the active version above is installed. Download additional versions below to switch between them.
                  </div>
                ) : (
                  <div className="version-list">
                    {otherRuntimeVersions.map(renderInstalledRow)}
                  </div>
                )}
              </div>
            </>
          )}

          {/* Remote Catalog */}
          {overview.metadata.supports_remote_install ? (
            <div className="card">
              <div className="section-header" style={{ flexWrap: "wrap" }}>
                <h2 className="section-title">
                  Download New Versions ({filteredRemote.length})
                </h2>
                <div className="search-bar">
                  {(tool === "node" || tool === "java" || tool === "composer") && (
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
                      placeholder="Filter version..."
                      value={search}
                      onChange={(e) => setSearch(e.target.value)}
                    />
                  </div>
                </div>
              </div>

              {loadingRemote && remote.length === 0 ? (
                <div className="empty-state">
                  <Loader2
                    size={18}
                    className="spin"
                    style={{ marginBottom: 6 }}
                  />
                  <div>
                    Fetching upstream {overview.metadata.name} releases...
                  </div>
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
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 7,
                          }}
                        >
                          <span className="mono" style={{ fontWeight: 600 }}>
                            {item.version}
                          </span>
                          {item.lts && (
                            <span className="pill pill-lts">{item.lts}</span>
                          )}
                        </div>
                        <div
                          className="mono"
                          style={{ fontSize: 12, color: "var(--text-muted)" }}
                        >
                          {item.released_at ?? "—"}
                        </div>
                        <div
                          className="mono"
                          style={{ fontSize: 12, color: "var(--text-muted)" }}
                        >
                          {item.size_bytes ? formatBytes(item.size_bytes) : "—"}
                        </div>
                        <div
                          style={{
                            display: "flex",
                            justifyContent: "flex-end",
                          }}
                        >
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
          ) : (
            <div className="card">
              <div className="section-header">
                <h2 className="section-title">Installation Source</h2>
              </div>
              <p style={{ color: "var(--text-secondary)", fontSize: 13 }}>
                {overview.metadata.name} does not publish official prebuilt macOS
                tarballs, so RunDock discovers your Homebrew{" "}
                <span className="mono">nginx</span> installation automatically
                and runs isolated per-version instances inside{" "}
                <span className="mono">~/.rundock/data/nginx/</span> without
                modifying system configs or requiring <span className="mono">sudo</span>.
              </p>
            </div>
          )}
        </>
      )}

      {logsModal && (
        <div className="modal-backdrop" onClick={() => setLogsModal(null)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="section-header" style={{ marginBottom: 0 }}>
              <h3 className="section-title">{logsModal.title}</h3>
              <button className="btn btn-sm" onClick={() => setLogsModal(null)}>
                <X size={14} />
                Close
              </button>
            </div>
            <pre className="code-block modal-logs">{logsModal.content}</pre>
          </div>
        </div>
      )}

      {uninstallConfirm && (
        <div
          className="modal-backdrop"
          onClick={() => {
            if (!busyVersion) setUninstallConfirm(null);
          }}
        >
          <div
            className="modal-card"
            style={{ width: "min(540px, 100%)" }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="section-header" style={{ marginBottom: 0 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <Trash2 size={16} color="#f87171" />
                <h3 className="section-title">
                  Uninstall {overview.metadata.name} {uninstallConfirm.version}?
                </h3>
                <span className={sourcePillClass(uninstallConfirm.source)}>
                  {SOURCE_LABEL[uninstallConfirm.source]}
                </span>
              </div>
              <button
                className="btn btn-sm"
                disabled={busyVersion !== null}
                onClick={() => setUninstallConfirm(null)}
              >
                <X size={14} />
              </button>
            </div>

            <div className="code-block" style={{ whiteSpace: "pre-wrap" }}>
              {uninstallConfirm.action_description}
            </div>

            {uninstallConfirm.warning && (
              <div
                className="banner-warn"
                style={{ padding: "10px 13px", alignItems: "flex-start" }}
              >
                <div style={{ display: "flex", gap: 9, alignItems: "flex-start" }}>
                  <AlertTriangle
                    size={16}
                    color="#fbbf24"
                    style={{ flexShrink: 0, marginTop: 2 }}
                  />
                  <span style={{ fontSize: 12.5, color: "var(--text-primary)" }}>
                    {uninstallConfirm.warning}
                  </span>
                </div>
              </div>
            )}

            <div
              style={{
                display: "flex",
                justifyContent: "flex-end",
                gap: 8,
                marginTop: 4,
              }}
            >
              <button
                className="btn"
                disabled={busyVersion !== null}
                onClick={() => setUninstallConfirm(null)}
              >
                Cancel
              </button>
              <button
                className="btn btn-danger"
                disabled={busyVersion !== null}
                onClick={() => void handleConfirmUninstall()}
              >
                {busyVersion === uninstallConfirm.version ? (
                  <Loader2 size={13} className="spin" />
                ) : (
                  <Trash2 size={13} />
                )}
                {busyVersion === uninstallConfirm.version
                  ? "Uninstalling..."
                  : "Confirm Uninstall"}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
