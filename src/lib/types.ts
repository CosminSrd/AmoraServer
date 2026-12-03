export type ServerEngine = "paper" | "purpur" | "fabric" | "vanilla";

export type NavTab = "dashboard" | "console" | "addons" | "properties" | "backups";

export interface ServerProfile {
  id: string;
  name: string;
  mcVersion: string;
  engine: ServerEngine;
  ramMb: number;
  jvmPreset: "aikar_g1gc" | "zgc" | "low_ram";
  port: number;
  autoStartPlayit: boolean;
  installedAddons: string[];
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
