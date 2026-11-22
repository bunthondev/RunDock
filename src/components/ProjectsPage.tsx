import { useState } from "react";
import { FolderPlus, Save, Trash2 } from "lucide-react";
import { api } from "../api";
import {
  SOURCE_LABEL,
  TOOL_ACCENT,
  TOOL_ORDER,
  type InstalledVersion,
  type ProjectSummary,
  type ToolId,
  type ToolOverview,
} from "../types";

interface ProjectsPageProps {
  projects: ProjectSummary[];
  overviews: ToolOverview[];
  onChanged: () => Promise<void>;
  onNotify: (msg: string, type?: "success" | "error") => void;
}

export function ProjectsPage({
  projects,
  overviews,
  onChanged,
  onNotify,
}: ProjectsPageProps) {
  const [manualPath, setManualPath] = useState("");
  const [drafts, setDrafts] = useState<
    Record<string, Partial<Record<ToolId, string>>>
  >({});
  const [savingPath, setSavingPath] = useState<string | null>(null);

  const installedByTool = new Map<ToolId, InstalledVersion[]>(
    overviews.map((o) => [o.metadata.id, o.installed])
  );

  const handlePickFolder = async () => {
    try {
      const selected = await api.pickDirectory();
      if (!selected) return;
      await api.addProject(selected);
      onNotify(`Added project ${selected}`, "success");
      await onChanged();
    } catch (err) {
      onNotify(`Could not add folder: ${String(err)}`, "error");
    }
  };

  const handleAddManual = async () => {
    const trimmed = manualPath.trim();
    if (!trimmed) return;
    try {
      await api.addProject(trimmed);
      setManualPath("");
      onNotify(`Added project ${trimmed}`, "success");
      await onChanged();
    } catch (err) {
      onNotify(`Could not add project: ${String(err)}`, "error");
    }
  };

  const getToolValue = (project: ProjectSummary, tool: ToolId): string => {
    const draft = drafts[project.path];
    if (draft && tool in draft) {
      return draft[tool] ?? "";
    }
    return project.pins[tool]?.version ?? "";
  };

  const setToolValue = (project: ProjectSummary, tool: ToolId, value: string) => {
    setDrafts((prev) => {
      const existing = prev[project.path] ?? {
        node: project.pins.node?.version ?? "",
        pnpm: project.pins.pnpm?.version ?? "",
        python: project.pins.python?.version ?? "",
        php: project.pins.php?.version ?? "",
        postgres: project.pins.postgres?.version ?? "",
      };
      return {
        ...prev,
        [project.path]: {
          ...existing,
          [tool]: value,
        },
      };
    });
  };

  const handleSave = async (project: ProjectSummary) => {
    setSavingPath(project.path);
    try {
      const tools: Partial<Record<ToolId, string>> = {};
      for (const t of TOOL_ORDER) {
        const val = getToolValue(project, t).trim();
        if (val) {
          tools[t] = val;
        }
      }
      await api.saveProjectTools(project.path, tools);
      setDrafts((prev) => {
        const next = { ...prev };
        delete next[project.path];
        return next;
      });
      onNotify(`Saved ${project.name}/.manage-apps.toml`, "success");
      await onChanged();
    } catch (err) {
      onNotify(`Save failed: ${String(err)}`, "error");
    } finally {
      setSavingPath(null);
    }
  };

  const handleRemove = async (project: ProjectSummary) => {
    try {
      await api.removeProject(project.path);
      onNotify(`Removed ${project.name} from list`, "success");
      await onChanged();
    } catch (err) {
      onNotify(`Remove failed: ${String(err)}`, "error");
    }
  };

  return (
    <>
      <div className="page-header">
        <div>
          <h1 className="page-title">Projects</h1>
          <p className="page-subtitle">
            Pin runtime versions per project via <span className="mono">.manage-apps.toml</span>.
            Shims also auto-detect <span className="mono">.nvmrc</span>,{" "}
            <span className="mono">.tool-versions</span>,{" "}
            <span className="mono">.python-version</span>,{" "}
            <span className="mono">.php-version</span>, and{" "}
            <span className="mono">package.json</span>.
          </p>
        </div>
        <button className="btn btn-primary" onClick={handlePickFolder}>
          <FolderPlus size={14} />
          Add Project Folder
        </button>
      </div>

      <div className="card" style={{ display: "flex", gap: 8, alignItems: "center" }}>
        <input
          className="input mono"
          style={{ flex: 1 }}
          placeholder="/Users/you/projects/my-app (or click Add Project Folder)"
          value={manualPath}
          onChange={(e) => setManualPath(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void handleAddManual();
          }}
        />
        <button className="btn" onClick={handleAddManual} disabled={!manualPath.trim()}>
          Register Path
        </button>
      </div>

      {projects.length === 0 ? (
        <div className="card empty-state">
          No projects registered yet. Add a project folder above or run{" "}
          <span className="mono">manage-apps use node 22 --local</span> in any terminal directory.
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          {projects.map((project) => {
            const hasDraft = Boolean(drafts[project.path]);
            return (
              <div key={project.path} className="card">
                <div className="section-header">
                  <div>
                    <div style={{ fontWeight: 620, fontSize: 15 }}>{project.name}</div>
                    <div className="mono" style={{ fontSize: 12, color: "var(--text-muted)" }}>
                      {project.path}
                    </div>
                  </div>
                  <div className="version-actions">
                    <button
                      className={`btn btn-sm ${hasDraft ? "btn-primary" : ""}`}
                      disabled={savingPath === project.path}
                      onClick={() => handleSave(project)}
                    >
                      <Save size={13} />
                      Save .manage-apps.toml
                    </button>
                    <button
                      className="btn btn-danger btn-sm"
                      onClick={() => handleRemove(project)}
                      title="Remove from project list (keeps files on disk)"
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>

                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(auto-fill, minmax(195px, 1fr))",
                    gap: 10,
                  }}
                >
                  {TOOL_ORDER.map((toolId) => {
                    const installed = installedByTool.get(toolId) ?? [];
                    const currentVal = getToolValue(project, toolId);
                    const pinSource = project.pins[toolId]?.source;
                    const resolved = project.resolved[toolId];

                    return (
                      <div
                        key={toolId}
                        style={{
                          padding: "10px 12px",
                          borderRadius: 8,
                          border: "1px solid var(--border)",
                          background: "rgba(255,255,255,0.02)",
                          display: "flex",
                          flexDirection: "column",
                          gap: 6,
                        }}
                      >
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            justifyContent: "space-between",
                            gap: 6,
                          }}
                        >
                          <span style={{ display: "flex", alignItems: "center", gap: 6, fontWeight: 550 }}>
                            <span
                              className="tool-dot"
                              style={{ background: TOOL_ACCENT[toolId] }}
                            />
                            {toolId}
                          </span>
                          {pinSource && (
                            <span className="pill" style={{ fontSize: 10 }}>
                              {pinSource}
                            </span>
                          )}
                        </div>

                        <select
                          className="input mono"
                          style={{ padding: "5px 8px", fontSize: 12.5 }}
                          value={currentVal}
                          onChange={(e) => setToolValue(project, toolId, e.target.value)}
                        >
                          <option value="">(inherit global)</option>
                          {currentVal && !installed.some((v) => v.version === currentVal) && (
                            <option value={currentVal}>{currentVal} (not installed)</option>
                          )}
                          {installed.map((ver) => (
                            <option key={ver.version} value={ver.version}>
                              {ver.source === "managed"
                                ? ver.version
                                : `${ver.version} (${SOURCE_LABEL[ver.source]})`}
                            </option>
                          ))}
                        </select>

                        <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          Active:{" "}
                          <span className="mono" style={{ color: "var(--text-secondary)" }}>
                            {resolved?.active_version ?? "none"}
                          </span>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </>
  );
}
