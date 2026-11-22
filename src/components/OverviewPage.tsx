import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  Database,
  RefreshCw,
} from "lucide-react";
import {
  TOOL_ACCENT,
  formatBytes,
  type DoctorReport,
  type NavRoute,
  type ProjectSummary,
  type ToolOverview,
} from "../types";

interface OverviewPageProps {
  overviews: ToolOverview[];
  projects: ProjectSummary[];
  doctor: DoctorReport | null;
  loading: boolean;
  onRefresh: () => void;
  onNavigate: (route: NavRoute) => void;
}

export function OverviewPage({
  overviews,
  projects,
  doctor,
  loading,
  onRefresh,
  onNavigate,
}: OverviewPageProps) {
  const totalInstalled = overviews.reduce((sum, t) => sum + t.installed.length, 0);
  const totalBytes = overviews.reduce(
    (sum, t) => sum + t.installed.reduce((s, v) => s + v.size_bytes, 0),
    0
  );
  const activeToolsCount = overviews.filter((t) => t.active_version !== null).length;

  const runningPg = overviews
    .flatMap((t) => t.postgres_services)
    .filter((s) => s.running);
  const runningLocal = overviews
    .flatMap((t) => t.local_services)
    .filter((s) => s.running);
  const totalRunningServices = runningPg.length + runningLocal.length;

  const sections = [
    {
      title: "Runtimes",
      items: overviews.filter((t) => t.metadata.category === "runtime"),
    },
    {
      title: "Package Managers",
      items: overviews.filter((t) => t.metadata.category === "package-manager"),
    },
    {
      title: "Local Services",
      items: overviews.filter((t) => t.metadata.category === "service"),
    },
  ];

  return (
    <>
      <div className="page-header">
        <div>
          <h1 className="page-title">Overview</h1>
          <p className="page-subtitle">
            Unified runtimes, package managers, shims, and local services in{" "}
            <span className="mono">{doctor?.home_dir ?? "~/.manage-apps"}</span>
          </p>
        </div>
        <button className="btn" onClick={onRefresh} disabled={loading}>
          <RefreshCw size={14} className={loading ? "spin" : ""} />
          Refresh
        </button>
      </div>

      {doctor &&
        ((!doctor.shims_on_path && !doctor.shell_rc_configured) ||
          !doctor.cli_installed) && (
          <div className="banner-warn">
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <AlertTriangle size={18} color="#fbbf24" />
              <div>
                <div style={{ fontWeight: 600 }}>Finish shell integration</div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  {!doctor.shims_on_path && !doctor.shell_rc_configured
                    ? "Add ~/.manage-apps/shims to your PATH so terminal commands switch automatically."
                    : "Install the CLI binary into ~/.manage-apps/bin for instant per-project auto-switching."}
                </div>
              </div>
            </div>
            <button
              className="btn btn-primary btn-sm"
              onClick={() => onNavigate({ kind: "settings" })}
            >
              Open Shell Setup
              <ArrowRight size={13} />
            </button>
          </div>
        )}

      <div className="grid-stats">
        <div className="card">
          <div className="stat-label">Discovered & Managed Versions</div>
          <div className="stat-value">{totalInstalled}</div>
          <div className="stat-meta">
            {activeToolsCount} of {overviews.length} tools active
            {totalBytes > 0 ? ` · ${formatBytes(totalBytes)} managed` : ""}
          </div>
        </div>
        <div className="card">
          <div className="stat-label">Active Shims</div>
          <div className="stat-value">{doctor?.shim_count ?? 0}</div>
          <div className="stat-meta">
            {doctor?.shims_on_path
              ? "Active in PATH"
              : doctor?.shell_rc_configured
                ? `Configured (${doctor.configured_shell_files.join(", ")})`
                : "PATH setup pending"}
          </div>
        </div>
        <div
          className="card card-clickable"
          onClick={() => onNavigate({ kind: "projects" })}
        >
          <div className="stat-label">Pinned Projects</div>
          <div className="stat-value">{projects.length}</div>
          <div className="stat-meta">Auto-switched via .manage-apps.toml</div>
        </div>
        <div
          className="card card-clickable"
          onClick={() => onNavigate({ kind: "ports" })}
        >
          <div className="stat-label">Running Services</div>
          <div className="stat-value">{totalRunningServices} running</div>
          <div className="stat-meta">
            {totalRunningServices > 0
              ? [
                  ...runningPg.map((p) => `PG ${p.version} (:${p.port})`),
                  ...runningLocal.map((s) => `${s.tool} (:${s.port})`),
                ].join(", ")
              : "Click to inspect listening ports →"}
          </div>
        </div>
      </div>

      {sections.map((sec) => (
        <div key={sec.title}>
          <div className="section-header">
            <h2 className="section-title">{sec.title}</h2>
          </div>
          <div className="grid-tools">
            {sec.items.map((tool) => {
              const accent = TOOL_ACCENT[tool.metadata.id];
              const runningCount =
                tool.postgres_services.filter((s) => s.running).length +
                tool.local_services.filter((s) => s.running).length;
              return (
                <div
                  key={tool.metadata.id}
                  className="card card-clickable"
                  onClick={() =>
                    onNavigate({ kind: "tool", tool: tool.metadata.id })
                  }
                >
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 8,
                    }}
                  >
                    <div style={{ display: "flex", alignItems: "center", gap: 9 }}>
                      <span
                        className="tool-dot"
                        style={{ background: accent, width: 10, height: 10 }}
                      />
                      <span style={{ fontWeight: 620, fontSize: 15 }}>
                        {tool.metadata.name}
                      </span>
                    </div>
                    {tool.metadata.is_service && runningCount > 0 ? (
                      <span className="flag-started" style={{ padding: "2px 8px" }}>
                        <span className="live-dot" />
                        Started ({runningCount})
                      </span>
                    ) : tool.active_version ? (
                      <span
                        className="pill pill-active"
                        title={
                          tool.active_source
                            ? `Active via ${tool.active_source}`
                            : "Currently selected version"
                        }
                      >
                        <CheckCircle2 size={11} />
                        {tool.active_version}
                      </span>
                    ) : (
                      <span className="pill">Not active</span>
                    )}
                  </div>

                  <p
                    style={{
                      color: "var(--text-secondary)",
                      fontSize: 12.5,
                      marginTop: 8,
                      minHeight: 36,
                    }}
                  >
                    {tool.active_version && tool.active_source
                      ? `Selected: ${tool.active_version} (${tool.active_source}) · ${tool.metadata.description}`
                      : tool.metadata.description}
                  </p>

                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      marginTop: 12,
                      paddingTop: 10,
                      borderTop: "1px solid var(--border)",
                      fontSize: 12,
                      color: "var(--text-muted)",
                    }}
                  >
                    <span>
                      {tool.installed.length}{" "}
                      {tool.installed.length === 1 ? "version" : "versions"}
                    </span>
                    {tool.metadata.is_service && runningCount > 0 ? (
                      <span
                        style={{
                          color: "#4ade80",
                          display: "flex",
                          alignItems: "center",
                          gap: 5,
                        }}
                      >
                        <Database size={12} />
                        {runningCount} running
                      </span>
                    ) : (
                      <span style={{ color: "var(--text-secondary)" }}>
                        Manage →
                      </span>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      ))}
    </>
  );
}
