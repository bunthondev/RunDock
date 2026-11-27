import { useCallback, useEffect, useState } from "react";
import { api } from "./api";
import { OverviewPage } from "./components/OverviewPage";
import { PortsPage } from "./components/PortsPage";
import { ProjectsPage } from "./components/ProjectsPage";
import { SettingsPage } from "./components/SettingsPage";
import { Sidebar } from "./components/Sidebar";
import { ToolPage } from "./components/ToolPage";
import type {
  DoctorReport,
  InstallProgress,
  NavRoute,
  ProjectSummary,
  ToolOverview,
} from "./types";

interface ToastState {
  message: string;
  type: "success" | "error";
}

function initialRouteFromUrl(): NavRoute {
  if (typeof window === "undefined") return { kind: "overview" };
  const params = new URLSearchParams(window.location.search);
  const view = params.get("view");
  if (view === "ports") return { kind: "ports" };
  if (view === "projects") return { kind: "projects" };
  if (view === "settings") return { kind: "settings" };
  if (view === "postgres") return { kind: "tool", tool: "postgres" };
  if (view === "tips" || view === "python") return { kind: "tool", tool: "python" };
  if (view === "php") return { kind: "tool", tool: "php" };
  return { kind: "overview" };
}

export default function App() {
  const [route, setRoute] = useState<NavRoute>(initialRouteFromUrl);
  const [overviews, setOverviews] = useState<ToolOverview[]>([]);
  const [projects, setProjects] = useState<ProjectSummary[]>([]);
  const [doctor, setDoctor] = useState<DoctorReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [activeProgress, setActiveProgress] = useState<InstallProgress | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);

  const notify = useCallback((message: string, type: "success" | "error" = "success") => {
    setToast({ message, type });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), 4200);
    return () => clearTimeout(timer);
  }, [toast]);

  const refreshAll = useCallback(async () => {
    setLoading(true);
    try {
      const [ov, proj, doc] = await Promise.all([
        api.getOverview(),
        api.listProjects(),
        api.getDoctor(),
      ]);
      setOverviews(ov);
      setProjects(proj);
      setDoctor(doc);
    } catch (err) {
      notify(`Failed to load RunDock state: ${String(err)}`, "error");
    } finally {
      setLoading(false);
    }
  }, [notify]);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  useEffect(() => {
    const cleanups: Array<() => void> = [];
    void Promise.all([
      api.onInstallProgress((progress) => {
        setActiveProgress(progress.stage === "done" ? null : progress);
      }),
      api.onStateChanged((payload) => {
        void refreshAll();
        if (payload?.message) {
          notify(
            payload.message,
            payload.level === "error" ? "error" : "success"
          );
        }
      }),
      api.onNavigateTool((tool) => {
        setRoute({ kind: "tool", tool });
      }),
      api.onUpdateProgress((stage) => {
        notify(stage, "success");
      }),
      api.onNavigateRoute((routeName) => {
        if (routeName === "ports") setRoute({ kind: "ports" });
        else if (routeName === "projects") setRoute({ kind: "projects" });
        else if (routeName === "settings") setRoute({ kind: "settings" });
        else setRoute({ kind: "overview" });
      }),
    ])
      .then((fns) => {
        cleanups.push(...fns);
      })
      .catch(() => {
        // Running outside Tauri shell (e.g. plain Vite preview)
      });
    return () => {
      for (const fn of cleanups) fn();
    };
  }, [notify, refreshAll]);

  const currentToolOverview =
    route.kind === "tool"
      ? overviews.find((o) => o.metadata.id === route.tool) ?? null
      : null;

  return (
    <div className="app-shell">
      <Sidebar
        route={route}
        onSelect={setRoute}
        overviews={overviews}
        doctor={doctor}
      />

      <main className="main-content">
        {route.kind === "overview" && (
          <OverviewPage
            overviews={overviews}
            projects={projects}
            doctor={doctor}
            loading={loading}
            onRefresh={() => void refreshAll()}
            onNavigate={setRoute}
          />
        )}

        {route.kind === "tool" && currentToolOverview && (
          <ToolPage
            overview={currentToolOverview}
            activeProgress={activeProgress}
            onChanged={refreshAll}
            onNotify={notify}
          />
        )}

        {route.kind === "projects" && (
          <ProjectsPage
            projects={projects}
            overviews={overviews}
            onChanged={refreshAll}
            onNotify={notify}
          />
        )}

        {route.kind === "ports" && <PortsPage onNotify={notify} />}

        {route.kind === "settings" && (
          <SettingsPage
            doctor={doctor}
            onChanged={refreshAll}
            onNotify={notify}
          />
        )}
      </main>

      {toast && (
        <div
          className={`toast ${
            toast.type === "error" ? "toast-error" : "toast-success"
          }`}
        >
          {toast.message}
        </div>
      )}
    </div>
  );
}
