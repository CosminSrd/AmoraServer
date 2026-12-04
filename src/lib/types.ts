export type ServerEngine = "paper" | "purpur" | "fabric" | "neoforge" | "forge" | "vanilla";

export type NavTab = "dashboard" | "admin" | "console" | "addons" | "properties" | "backups";

export interface ServerProfile {
  id: string;
  name: string;
  mcVersion: string;
  engine: ServerEngine;
  ramMb: number;
  jvmPreset: "aikar_g1gc" | "zgc" | "low_ram";
  port: number;
  autoStartPlayit: boolean;
  autoRestart: boolean;
  autoBackupMinutes: number;
  maxBackups: number;
  installedAddons: string[];
  discordWebhookUrl?: string | null;
  scheduledRestartHours?: number;
  scheduledAnnounceText?: string | null;
  scheduledAnnounceMinutes?: number;
}

export interface ConfigFileEntry {
  path: string;
  exists: boolean;
}

export interface PersistedServersState {
  activeServerId: string;
  servers: ServerProfile[];
}

export interface ServerProperties {
  motd: string;
  maxPlayers: number;
  difficulty: string;
  gamemode: string;
  onlineMode: boolean;
  pvp: boolean;
  whiteList: boolean;
  viewDistance: number;
  simulationDistance: number;
  levelSeed: string;
  serverPort: number;
}

export interface ServerRuntimeStatus {
  running: boolean;
  activeServerId: string | null;
  phase: "stopped" | "downloading" | "starting" | "online" | "stopping" | string;
  pid: number | null;
  ramUsedMb: number;
  cpuPercent: number;
  uptimeSecs: number;
  onlinePlayers: string[];
}

export interface PlayitStatus {
  installed: boolean;
  running: boolean;
  claimUrl: string | null;
  tunnelAddress: string | null;
  statusMessage: string;
}

export interface ConsoleLogEvent {
  timestamp: string;
  level: string;
  source: string;
  message: string;
}

export interface ModrinthAddon {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  downloads: number;
  iconUrl: string | null;
  author: string;
}

export interface BackupEntry {
  fileName: string;
  sizeMb: number;
  createdAt: string;
}

export interface SystemHostInfo {
  totalRamMb: number;
  availableRamMb: number;
  cpuCores: number;
  appRamMb: number;
}

export interface ServerCrashReport {
  title: string;
  summary: string;
  suggestion: string;
  exitCode: number;
  suspectLine: string | null;
}

export interface AccessEntry {
  name: string;
  uuid: string;
  extra: string | null;
}

export interface PlayerAccessLists {
  whitelist: AccessEntry[];
  ops: AccessEntry[];
  banned: AccessEntry[];
}

export interface ServerUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseNotes: string;
  releaseUrl: string;
  portableUrl: string | null;
  portableSha256: string | null;
  setupUrl: string | null;
  setupSha256: string | null;
}

export interface UpdateProgressEvent {
  stage: string;
  percent: number;
  active: boolean;
}

export interface OptimizeResult {
  installed: string[];
  notes: string[];
}
