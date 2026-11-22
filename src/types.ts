export type ToolId =
  | "node"
  | "python"
  | "php"
  | "go"
  | "bun"
  | "deno"
  | "java"
  | "pnpm"
  | "yarn"
  | "composer"
  | "uv"
  | "postgres"
  | "caddy"
  | "mailpit"
  | "nginx";

export const RUNTIME_TOOLS: ToolId[] = [
  "node",
  "python",
  "php",
  "go",
  "bun",
  "deno",
  "java",
];

export const PKG_MANAGER_TOOLS: ToolId[] = ["pnpm", "yarn", "composer", "uv"];

export const SERVICE_TOOLS: ToolId[] = [
  "postgres",
  "caddy",
  "mailpit",
  "nginx",
];

export const TOOL_ORDER: ToolId[] = [
  ...RUNTIME_TOOLS,
  ...PKG_MANAGER_TOOLS,
  ...SERVICE_TOOLS,
];

export const TOOL_ACCENT: Record<ToolId, string> = {
  node: "#34d399",
  python: "#38bdf8",
  php: "#a78bfa",
  go: "#22d3ee",
  bun: "#f472b6",
  deno: "#e2e8f0",
  java: "#fb923c",
  pnpm: "#f59e0b",
  yarn: "#60a5fa",
  composer: "#c084fc",
  uv: "#e879f9",
  postgres: "#60a5fa",
  caddy: "#2dd4bf",
  mailpit: "#fb7185",
  nginx: "#4ade80",
};

export interface ToolMetadata {
  id: ToolId;
  name: string;
  description: string;
  category: string;
  binaries: string[];
  version_files: string[];
  is_service: boolean;
  supports_remote_install: boolean;
}

export type InstallSource =
  | "managed"
  | "homebrew"
  | "nvm"
  | "proto"
  | "corepack"
  | "postgres_app"
  | "system";

export const SOURCE_LABEL: Record<InstallSource, string> = {
  managed: "ManageApps",
  homebrew: "Homebrew",
  nvm: "NVM",
  proto: "Proto",
  corepack: "Corepack",
  postgres_app: "Postgres.app",
  system: "System",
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
  data_source: string;
  log_file: string;
  connection_url: string;
}

export interface LocalServiceStatus {
  tool: ToolId;
  version: string;
  running: boolean;
  pid: number | null;
  port: number;
  secondary_port: number | null;
  url: string;
  secondary_url: string | null;
  data_dir: string;
  log_file: string;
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
  local_services: LocalServiceStatus[];
  tips: ToolTip[];
}

export interface UninstallPlan {
  tool: ToolId;
  version: string;
  source: InstallSource;
  action_description: string;
  warning: string | null;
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

export interface ListeningPort {
  port: number;
  pid: number;
  process: string;
  user: string;
  address: string;
  command: string;
  known_service: string | null;
}

export interface SetupSnapshot {
  schema_version: number;
  exported_at: string;
  defaults: Partial<Record<ToolId, string>>;
  projects: Array<{ name: string; path: string }>;
  keep_in_tray: boolean;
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
  | { kind: "ports" }
  | { kind: "settings" }
  | { kind: "tool"; tool: ToolId };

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
