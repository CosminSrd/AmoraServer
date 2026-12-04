import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  BackupEntry,
  ConsoleLogEvent,
  ModrinthAddon,
  OptimizeResult,
  PersistedServersState,
  PlayerAccessLists,
  PlayitStatus,
  ServerCrashReport,
  ServerEngine,
  ServerProfile,
  ServerProperties,
  ServerRuntimeStatus,
  ServerUpdateInfo,
  SystemHostInfo,
  UpdateProgressEvent,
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
export const restoreBackup = (serverId: string, fileName: string) =>
  invoke<void>("restore_backup", { serverId, fileName });

export const getAccessLists = (serverId: string) =>
  invoke<PlayerAccessLists>("get_access_lists", { serverId });

export const updateAccessList = (
  serverId: string,
  listKind: "whitelist" | "ops" | "banned",
  action: "add" | "remove",
  username: string,
  reason?: string,
) =>
  invoke<PlayerAccessLists>("update_access_list", {
    serverId,
    listKind,
    action,
    username,
    reason: reason ?? null,
  });

export const fetchServerIcon = (serverId: string) =>
  invoke<string | null>("fetch_server_icon", { serverId });

export const uploadServerIcon = (serverId: string, pngBase64: string) =>
  invoke<string>("upload_server_icon", { serverId, pngBase64 });

export const optimizeServerTps = (serverId: string) =>
  invoke<OptimizeResult>("optimize_server_tps", { serverId });

export const checkServerUpdates = () => invoke<ServerUpdateInfo>("check_server_updates");
export const installServerUpdate = (updateInfo: ServerUpdateInfo) =>
  invoke<void>("install_server_update", { updateInfo });

export const openServerFolder = (serverId: string, subfolder?: string) =>
  invoke<void>("open_server_folder", { serverId, subfolder: subfolder ?? null });

export const testDiscordWebhook = (webhookUrl: string, serverName: string) =>
  invoke<void>("test_discord_webhook", { webhookUrl, serverName });

export const listServerConfigs = (serverId: string) =>
  invoke<import("./types").ConfigFileEntry[]>("list_server_configs", { serverId });

export const readServerConfig = (serverId: string, relPath: string) =>
  invoke<string>("read_server_config", { serverId, relPath });

export const saveServerConfig = (serverId: string, relPath: string, content: string) =>
  invoke<void>("save_server_config", { serverId, relPath, content });

export const importMrpackServer = (serverId: string, mrpackBase64: string) =>
  invoke<[PersistedServersState, string]>("import_mrpack_server", { serverId, mrpackBase64 });

export async function subscribeServerEvents(
  onLog: (ev: ConsoleLogEvent) => void,
  onStatus: (st: ServerRuntimeStatus) => void,
  onPlayit: (pl: PlayitStatus) => void,
  onCrash: (cr: ServerCrashReport) => void,
  onUpdateProgress: (up: UpdateProgressEvent) => void,
): Promise<UnlistenFn> {
  const unLog = await listen<ConsoleLogEvent>("amora-server://log", (e) => onLog(e.payload));
  const unSt = await listen<ServerRuntimeStatus>("amora-server://status", (e) =>
    onStatus(e.payload),
  );
  const unPl = await listen<PlayitStatus>("amora-server://playit", (e) => onPlayit(e.payload));
  const unCr = await listen<ServerCrashReport>("amora-server://crash", (e) => onCrash(e.payload));
  const unUp = await listen<UpdateProgressEvent>("amora-server://update-progress", (e) =>
    onUpdateProgress(e.payload),
  );
  return () => {
    unLog();
    unSt();
    unPl();
    unCr();
    unUp();
  };
}
