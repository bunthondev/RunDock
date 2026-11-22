import {
  Activity,
  FolderGit2,
  LayoutDashboard,
  Layers,
  Terminal,
} from "lucide-react";
import {
  PKG_MANAGER_TOOLS,
  RUNTIME_TOOLS,
  SERVICE_TOOLS,
  TOOL_ACCENT,
  type DoctorReport,
  type NavRoute,
  type ToolId,
  type ToolOverview,
} from "../types";

interface SidebarProps {
  route: NavRoute;
  onSelect: (route: NavRoute) => void;
  overviews: ToolOverview[];
  doctor: DoctorReport | null;
}

export function Sidebar({ route, onSelect, overviews, doctor }: SidebarProps) {
  const byTool = new Map(overviews.map((o) => [o.metadata.id, o]));

  const renderToolGroup = (label: string, tools: ToolId[]) => (
    <div className="nav-section">
      <div className="nav-section-label">{label}</div>
      {tools.map((toolId) => {
        const item = byTool.get(toolId);
        const isActive = route.kind === "tool" && route.tool === toolId;
        const runningPg = item?.postgres_services.filter((s) => s.running) ?? [];
        const runningLocal = item?.local_services.filter((s) => s.running) ?? [];
        const runningCount = runningPg.length + runningLocal.length;
        const isRunningService = runningCount > 0;
        const activeVer = item?.active_version ?? null;
        const badge = isRunningService
          ? runningCount === 1
            ? `● ${runningPg[0]?.version ?? runningLocal[0]?.version}`
            : `● ${runningCount} on`
          : activeVer ??
            (item?.installed.length ? `${item.installed.length} inst` : "—");

        return (
          <button
            key={toolId}
            className={`nav-item ${isActive ? "active" : ""}`}
            onClick={() => onSelect({ kind: "tool", tool: toolId })}
          >
            <span className="nav-item-left">
              <span
                className="tool-dot"
                style={{
                  background: isRunningService ? "#4ade80" : TOOL_ACCENT[toolId],
                  boxShadow: isRunningService ? "0 0 8px #4ade80" : undefined,
                }}
              />
              <span>{item?.metadata.name ?? toolId}</span>
            </span>
            <span
              className={`nav-badge ${
                isRunningService || activeVer ? "nav-badge-active" : ""
              }`}
            >
              {badge}
            </span>
          </button>
        );
      })}
    </div>
  );

  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark">
          <Layers size={16} />
        </div>
        <div>
          <div className="brand-title">ManageApps</div>
          <div className="brand-sub">{doctor?.platform ?? "Rust Engine"}</div>
        </div>
      </div>

      <div className="nav-section">
        <div className="nav-section-label">Workspace</div>
        <button
          className={`nav-item ${route.kind === "overview" ? "active" : ""}`}
          onClick={() => onSelect({ kind: "overview" })}
        >
          <span className="nav-item-left">
            <LayoutDashboard size={15} />
            <span>Overview</span>
          </span>
        </button>

        <button
          className={`nav-item ${route.kind === "projects" ? "active" : ""}`}
          onClick={() => onSelect({ kind: "projects" })}
        >
          <span className="nav-item-left">
            <FolderGit2 size={15} />
            <span>Projects</span>
          </span>
        </button>

        <button
          className={`nav-item ${route.kind === "ports" ? "active" : ""}`}
          onClick={() => onSelect({ kind: "ports" })}
        >
          <span className="nav-item-left">
            <Activity size={15} />
            <span>Ports & Processes</span>
          </span>
        </button>
      </div>

      {renderToolGroup("Runtimes", RUNTIME_TOOLS)}
      {renderToolGroup("Package Managers", PKG_MANAGER_TOOLS)}
      {renderToolGroup("Local Services", SERVICE_TOOLS)}

      <div className="sidebar-footer">
        <button
          className={`nav-item ${route.kind === "settings" ? "active" : ""}`}
          onClick={() => onSelect({ kind: "settings" })}
        >
          <span className="nav-item-left">
            <Terminal size={15} />
            <span>Shell & Setup</span>
          </span>
          {doctor && !doctor.shims_on_path && !doctor.shell_rc_configured && (
            <span className="pill pill-warn" style={{ padding: "1px 6px" }}>
              Setup
            </span>
          )}
        </button>
      </div>
    </aside>
  );
}
