export type ToolId = "node" | "pnpm" | "python" | "php" | "postgres";

export interface ToolMetadata {
  id: ToolId;
  name: string;
  description: string;
  category: string;
  binaries: string[];
  version_files: string[];
  is_service: boolean;
}

export type InstallSource =
  | "managed"
  | "homebrew"
  | "nvm"
  | "corepack"
  | "postgres_app";

export const SOURCE_LABEL: Record<InstallSource, string> = {
  managed: "ManageApps",
  homebrew: "Homebrew",
  nvm: "NVM",
  corepack: "Corepack",
  postgres_app: "Postgres.app",
};

export interface InstalledVersion {
  tool: ToolId;
  version: string;
  path: string;
  bin_dir: string;
  source: InstallSource;
  formula: string | null;
  is_global_default: boolean;
  is_active: boolean;
  size_bytes: number;
}

export interface RemoteVersion {
  version: string;
  download_url: string;
  filename: string;
  lts: string | null;
  released_at: string | null;
  size_bytes: number | null;
  prerelease: boolean;
}

export interface PostgresServiceStatus {
  version: string;
  initialized: boolean;
  running: boolean;
  pid: number | null;
  port: number;
  superuser: string;
  data_dir: string;
  log_file: string;
  connection_url: string;
}

export interface ToolTip {
  id: string;
  title: string;
  category: string;
  summary: string;
  command: string | null;
  note: string | null;
}

export interface ToolOverview {
  metadata: ToolMetadata;
  installed: InstalledVersion[];
  global_default: string | null;
  active_version: string | null;
  active_source: string | null;
  postgres_services: PostgresServiceStatus[];
  tips: ToolTip[];
}

export interface InstallProgress {
  tool: ToolId;
  version: string;
  stage: string;
  downloaded: number;
  total: number | null;
  percent: number | null;
}

export interface ResolvedSource {
  version: string;
  source: string;
  path: string | null;
}

export interface ActiveToolStatus {
  tool: ToolId;
  active_version: string | null;
  requested_version: string | null;
  source: string;
  source_path: string | null;
  is_installed: boolean;
  binary_path: string | null;
}

export interface ProjectSummary {
  name: string;
  path: string;
  exists: boolean;
  pins: Partial<Record<ToolId, ResolvedSource>>;
  resolved: Partial<Record<ToolId, ActiveToolStatus>>;
}

export interface ShellSnippet {
  shell: string;
  rc_file: string;
  snippet: string;
}

export interface DoctorReport {
  platform: string;
  home_dir: string;
  shims_dir: string;
  shims_on_path: boolean;
  shell_rc_configured: boolean;
  configured_shell_files: string[];
  cli_installed: boolean;
  cli_path: string;
  shim_count: number;
  shell_snippets: ShellSnippet[];
}

export type NavRoute =
  | { kind: "overview" }
  | { kind: "projects" }
  | { kind: "settings" }
  | { kind: "tool"; tool: ToolId };

export const TOOL_ORDER: ToolId[] = ["node", "pnpm", "python", "php", "postgres"];

export const TOOL_ACCENT: Record<ToolId, string> = {
  node: "#34d399",
  pnpm: "#f59e0b",
  python: "#38bdf8",
  php: "#a78bfa",
  postgres: "#60a5fa",
};

export function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return `${val.toFixed(idx === 0 ? 0 : 1)} ${units[idx]}`;
}
