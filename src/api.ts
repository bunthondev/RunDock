import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  DEMO_DOCTOR,
  DEMO_OVERVIEWS,
  DEMO_PORTS,
  DEMO_PROJECTS,
  DEMO_REMOTE,
  isDemoMode,
} from "./demo";
import type {
  ActiveToolStatus,
  DoctorReport,
  InstallProgress,
  InstalledVersion,
  ListeningPort,
  LocalServiceStatus,
  PostgresServiceStatus,
  ProjectSummary,
  RemoteVersion,
  SetupSnapshot,
  ToolId,
  ToolOverview,
  UninstallPlan,
} from "./types";

export const api = {
  getOverview: () =>
    isDemoMode()
      ? Promise.resolve(DEMO_OVERVIEWS)
      : invoke<ToolOverview[]>("get_overview"),

  getRemoteVersions: (tool: ToolId, forceRefresh = false) =>
    isDemoMode()
      ? Promise.resolve(DEMO_REMOTE[tool] ?? [])
      : invoke<RemoteVersion[]>("get_remote_versions", {
          tool,
          forceRefresh,
        }),

  installVersion: (tool: ToolId, version: string) =>
    invoke<InstalledVersion>("install_version", { tool, version }),

  getUninstallPlan: (tool: ToolId, version: string) =>
    invoke<UninstallPlan>("get_uninstall_plan", { tool, version }),

  uninstallVersion: (tool: ToolId, version: string) =>
    invoke<string>("uninstall_version", { tool, version }),

  setGlobalVersion: (tool: ToolId, version: string) =>
    invoke<string>("set_global_version", { tool, version }),

  getCurrentStatus: (cwd?: string) =>
    invoke<ActiveToolStatus[]>("get_current_status", { cwd: cwd ?? null }),

  listProjects: () =>
    isDemoMode()
      ? Promise.resolve(DEMO_PROJECTS)
      : invoke<ProjectSummary[]>("list_projects"),

  addProject: (path: string) => invoke<ProjectSummary>("add_project", { path }),

  removeProject: (path: string) => invoke<void>("remove_project", { path }),

  saveProjectTools: (path: string, tools: Partial<Record<ToolId, string>>) =>
    invoke<ProjectSummary>("save_project_tools", { path, tools }),

  getDoctor: () =>
    isDemoMode()
      ? Promise.resolve(DEMO_DOCTOR)
      : invoke<DoctorReport>("get_doctor"),

  rebuildShims: () => invoke<string[]>("rebuild_shims"),

  configureShellZshrc: () => invoke<string>("configure_shell_zshrc"),

  installCliBinary: () => invoke<string>("install_cli_binary"),

  getKeepInTray: () => invoke<boolean>("get_keep_in_tray"),

  appVersion: () =>
    isDemoMode() ? Promise.resolve("0.1.2") : invoke<string>("app_version"),

  checkForUpdates: () =>
    isDemoMode() ? Promise.resolve() : invoke<void>("check_for_updates"),

  setKeepInTray: (enabled: boolean) =>
    invoke<boolean>("set_keep_in_tray", { enabled }),

  postgresInit: (version: string, port?: number) =>
    invoke<PostgresServiceStatus>("postgres_init", {
      version,
      port: port ?? null,
    }),

  postgresStart: (version: string) =>
    invoke<PostgresServiceStatus>("postgres_start", { version }),

  postgresStop: (version: string) =>
    invoke<PostgresServiceStatus>("postgres_stop", { version }),

  postgresSetPort: (version: string, port: number) =>
    invoke<PostgresServiceStatus>("postgres_set_port", { version, port }),

  postgresLogs: (version: string, lines = 120) =>
    invoke<string>("postgres_logs", { version, lines }),

  serviceStart: (tool: ToolId, version: string) =>
    invoke<LocalServiceStatus>("service_start", { tool, version }),

  serviceStop: (tool: ToolId, version: string) =>
    invoke<LocalServiceStatus>("service_stop", { tool, version }),

  serviceSetPorts: (
    tool: ToolId,
    version: string,
    port: number,
    secondaryPort?: number
  ) =>
    invoke<LocalServiceStatus>("service_set_ports", {
      tool,
      version,
      port,
      secondaryPort: secondaryPort ?? null,
    }),

  serviceLogs: (tool: ToolId, version: string, lines = 120) =>
    invoke<string>("service_logs", { tool, version, lines }),

  listListeningPorts: () =>
    isDemoMode()
      ? Promise.resolve(DEMO_PORTS)
      : invoke<ListeningPort[]>("list_listening_ports"),

  killPortProcess: (pid: number, force = false) =>
    invoke<void>("kill_port_process", { pid, force }),

  exportSetupJson: () => invoke<string>("export_setup_json"),

  importSetupJson: (json: string) =>
    invoke<SetupSnapshot>("import_setup_json", { json }),

  pickDirectory: async (): Promise<string | null> => {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Select Project Directory",
    });
    return typeof selected === "string" ? selected : null;
  },

  onInstallProgress: (cb: (progress: InstallProgress) => void): Promise<UnlistenFn> =>
    listen<InstallProgress>("install-progress", (event) => cb(event.payload)),

  onStateChanged: (
    cb: (payload: { message: string | null; level: string }) => void
  ): Promise<UnlistenFn> =>
    listen<{ message: string | null; level: string }>("state-changed", (event) =>
      cb(event.payload)
    ),

  onNavigateTool: (cb: (tool: ToolId) => void): Promise<UnlistenFn> =>
    listen<ToolId>("navigate-tool", (event) => cb(event.payload)),

  onNavigateRoute: (cb: (routeName: string) => void): Promise<UnlistenFn> =>
    listen<string>("navigate-route", (event) => cb(event.payload)),

  onUpdateProgress: (cb: (stage: string) => void): Promise<UnlistenFn> =>
    listen<{ stage: string }>("update-progress", (event) => cb(event.payload.stage)),
};
