import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  BackupEntry,
  ConsoleLogEvent,
  ModrinthAddon,
  PersistedServersState,
  PlayitStatus,
  ServerEngine,
  ServerProfile,
  ServerProperties,
  ServerRuntimeStatus,
  SystemHostInfo,
} from "./types";

export const getServersState = () => invoke<PersistedServersState>("get_servers_state");
export const getHostInfo = () => invoke<SystemHostInfo>("get_host_info");
export const getRuntimeStatus = () => invoke<ServerRuntimeStatus>("get_runtime_status");
export const getPlayitStatus = () => invoke<PlayitStatus>("get_playit_status");

export const upsertServerProfile = (profile: ServerProfile, setActive: boolean) =>
  invoke<PersistedServersState>("upsert_server_profile", { profile, setActive });

export const selectServerProfile = (serverId: string) =>
  invoke<PersistedServersState>("select_server_profile", { serverId });

export const startServer = (serverId: string) => invoke<void>("start_server", { serverId });
export const stopServer = () => invoke<void>("stop_server");
export const sendServerCommand = (command: string) =>
  invoke<void>("send_server_command", { command });

export const startPlayitTunnel = () => invoke<PlayitStatus>("start_playit_tunnel");
export const stopPlayitTunnel = () => invoke<PlayitStatus>("stop_playit_tunnel");

export const getServerProperties = (serverId: string) =>
  invoke<ServerProperties>("get_server_properties", { serverId });

export const saveServerProperties = (serverId: string, properties: ServerProperties) =>
  invoke<void>("save_server_properties", { serverId, properties });

export const searchAddons = (query: string, mcVersion: string, engine: ServerEngine) =>
  invoke<ModrinthAddon[]>("search_addons", { query, mcVersion, engine });

export const installAddon = (serverId: string, slug: string) =>
  invoke<string>("install_addon", { serverId, slug });

export const listBackups = (serverId: string) => invoke<BackupEntry[]>("list_backups", { serverId });
export const backupServerWorld = (serverId: string) =>
  invoke<BackupEntry>("backup_server_world", { serverId });

export const openServerFolder = (serverId: string, subfolder?: string) =>
  invoke<void>("open_server_folder", { serverId, subfolder: subfolder ?? null });

export async function subscribeServerEvents(
  onLog: (ev: ConsoleLogEvent) => void,
  onStatus: (st: ServerRuntimeStatus) => void,
  onPlayit: (pl: PlayitStatus) => void,
): Promise<UnlistenFn> {
  const unLog = await listen<ConsoleLogEvent>("amora-server://log", (e) => onLog(e.payload));
  const unSt = await listen<ServerRuntimeStatus>("amora-server://status", (e) =>
    onStatus(e.payload),
  );
  const unPl = await listen<PlayitStatus>("amora-server://playit", (e) => onPlayit(e.payload));
  return () => {
    unLog();
    unSt();
    unPl();
  };
}
