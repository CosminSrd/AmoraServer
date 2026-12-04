use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ServerEngine {
    Paper,
    Purpur,
    Fabric,
    NeoForge,
    Forge,
    Vanilla,
}

impl ServerEngine {
    pub fn addon_folder(&self) -> Option<&'static str> {
        match self {
            ServerEngine::Paper | ServerEngine::Purpur => Some("plugins"),
            ServerEngine::Fabric | ServerEngine::NeoForge | ServerEngine::Forge => Some("mods"),
            ServerEngine::Vanilla => None,
        }
    }

    pub fn modrinth_category(&self) -> &'static str {
        match self {
            ServerEngine::Paper => "paper",
            ServerEngine::Purpur => "purpur",
            ServerEngine::Fabric => "fabric",
            ServerEngine::NeoForge => "neoforge",
            ServerEngine::Forge => "forge",
            ServerEngine::Vanilla => "paper",
        }
    }

    pub fn modrinth_project_type(&self) -> &'static str {
        match self {
            ServerEngine::Paper | ServerEngine::Purpur => "plugin",
            ServerEngine::Fabric
            | ServerEngine::NeoForge
            | ServerEngine::Forge
            | ServerEngine::Vanilla => "mod",
        }
    }
}

fn default_max_backups() -> usize {
    5
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerProfile {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub engine: ServerEngine,
    pub ram_mb: u64,
    pub jvm_preset: String, // "aikar_g1gc" | "zgc" | "low_ram"
    pub port: u16,
    pub auto_start_playit: bool,
    #[serde(default)]
    pub auto_restart: bool,
    #[serde(default)]
    pub auto_backup_minutes: u32,
    #[serde(default = "default_max_backups")]
    pub max_backups: usize,
    #[serde(default)]
    pub installed_addons: Vec<String>,
    #[serde(default)]
    pub discord_webhook_url: Option<String>,
    #[serde(default)]
    pub scheduled_restart_hours: u32,
    #[serde(default)]
    pub scheduled_announce_text: Option<String>,
    #[serde(default)]
    pub scheduled_announce_minutes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFileEntry {
    pub path: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerProperties {
    pub motd: String,
    pub max_players: u32,
    pub difficulty: String,
    pub gamemode: String,
    pub online_mode: bool,
    pub pvp: bool,
    pub white_list: bool,
    pub view_distance: u32,
    pub simulation_distance: u32,
    pub level_seed: String,
    pub server_port: u16,
}

impl Default for ServerProperties {
    fn default() -> Self {
        Self {
            motd: "Un servidor de Minecraft creado con AmoraServer".to_string(),
            max_players: 20,
            difficulty: "normal".to_string(),
            gamemode: "survival".to_string(),
            online_mode: false,
            pvp: true,
            white_list: false,
            view_distance: 10,
            simulation_distance: 8,
            level_seed: String::new(),
            server_port: 25565,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerRuntimeStatus {
    pub running: bool,
    pub active_server_id: Option<String>,
    pub phase: String, // "stopped" | "downloading" | "starting" | "online" | "stopping"
    pub pid: Option<u32>,
    pub ram_used_mb: u64,
    pub cpu_percent: f32,
    pub uptime_secs: u64,
    pub online_players: Vec<String>,
}

impl Default for ServerRuntimeStatus {
    fn default() -> Self {
        Self {
            running: false,
            active_server_id: None,
            phase: "stopped".to_string(),
            pid: None,
            ram_used_mb: 0,
            cpu_percent: 0.0,
            uptime_secs: 0,
            online_players: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayitStatus {
    pub installed: bool,
    pub running: bool,
    pub claim_url: Option<String>,
    pub tunnel_address: Option<String>,
    pub status_message: String,
}

impl Default for PlayitStatus {
    fn default() -> Self {
        Self {
            installed: false,
            running: false,
            claim_url: None,
            tunnel_address: None,
            status_message: "Túnel playit.gg apagado".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleLogEvent {
    pub timestamp: String,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModrinthAddon {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub author: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub file_name: String,
    pub size_mb: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemHostInfo {
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub cpu_cores: usize,
    pub app_ram_mb: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCrashReport {
    pub title: String,
    pub summary: String,
    pub suggestion: String,
    pub exit_code: i32,
    pub suspect_line: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessEntry {
    pub name: String,
    pub uuid: String,
    pub extra: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerAccessLists {
    pub whitelist: Vec<AccessEntry>,
    pub ops: Vec<AccessEntry>,
    pub banned: Vec<AccessEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes: String,
    pub release_url: String,
    pub portable_url: Option<String>,
    pub portable_sha256: Option<String>,
    pub setup_url: Option<String>,
    pub setup_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizeResult {
    pub installed: Vec<String>,
    pub notes: Vec<String>,
}
