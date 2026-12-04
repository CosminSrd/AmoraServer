use crate::downloads::{
    ensure_server_jar, ensure_server_java, required_java_for_mc, ServerLaunchTarget,
};
use crate::models::{
    BackupEntry, ConsoleLogEvent, ServerEngine, ServerProfile, ServerProperties,
    ServerRuntimeStatus, SystemHostInfo,
};
use crate::playit::PlayitManager;
use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, Pid, ProcessesToUpdate, RefreshKind, System};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command as AsyncCommand};
use tokio::sync::Mutex as AsyncMutex;
use tokio::time::Duration;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedServersState {
    pub active_server_id: String,
    pub servers: Vec<ServerProfile>,
}

impl Default for PersistedServersState {
    fn default() -> Self {
        Self {
            active_server_id: "survival-paper".to_string(),
            servers: vec![
                ServerProfile {
                    id: "survival-paper".to_string(),
                    name: "Survival Amigos · Paper".to_string(),
                    mc_version: "1.21.4".to_string(),
                    engine: ServerEngine::Paper,
                    ram_mb: 4096,
                    jvm_preset: "aikar_g1gc".to_string(),
                    port: 25565,
                    auto_start_playit: true,
                    auto_restart: true,
                    auto_backup_minutes: 0,
                    max_backups: 5,
                    installed_addons: vec![],
                    discord_webhook_url: None,
                    scheduled_restart_hours: 0,
                    scheduled_announce_text: None,
                    scheduled_announce_minutes: 0,
                },
                ServerProfile {
                    id: "fabric-opt".to_string(),
                    name: "Fabric Ligero · Lithium".to_string(),
                    mc_version: "1.21.4".to_string(),
                    engine: ServerEngine::Fabric,
                    ram_mb: 4096,
                    jvm_preset: "zgc".to_string(),
                    port: 25565,
                    auto_start_playit: false,
                    auto_restart: false,
                    auto_backup_minutes: 0,
                    max_backups: 5,
                    installed_addons: vec![],
                    discord_webhook_url: None,
                    scheduled_restart_hours: 0,
                    scheduled_announce_text: None,
                    scheduled_announce_minutes: 0,
                },
            ],
        }
    }
}

pub struct ServerAppState {
    pub inner: Mutex<PersistedServersState>,
    pub http: reqwest::Client,
    pub data_dir: PathBuf,
    pub runtime: Arc<Mutex<ServerRuntimeStatus>>,
    pub stdin_pipe: Arc<AsyncMutex<Option<ChildStdin>>>,
    pub stopping_intentionally: Arc<AtomicBool>,
    pub playit: PlayitManager,
}

impl ServerAppState {
    pub fn init() -> Self {
        crate::updater::cleanup_old_executable();

        let base_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("amora-server");
        let _ = std::fs::create_dir_all(base_dir.join("servers"));

        let state_file = base_dir.join("servers_state.json");
        let loaded = std::fs::read_to_string(&state_file)
            .ok()
            .and_then(|raw| serde_json::from_str::<PersistedServersState>(&raw).ok())
            .unwrap_or_default();

        let http = reqwest::Client::builder()
            .user_agent("CosminSrd/AmoraServer/0.3.0 (https://github.com/CosminSrd/AmoraServer)")
            .https_only(true)
            .tcp_nodelay(true)
            .pool_max_idle_per_host(8)
            .http2_adaptive_window(true)
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(90))
            .build()
            .unwrap_or_default();

        let playit = PlayitManager::new(&base_dir);

        Self {
            inner: Mutex::new(loaded),
            http,
            data_dir: base_dir,
            runtime: Arc::new(Mutex::new(ServerRuntimeStatus::default())),
            stdin_pipe: Arc::new(AsyncMutex::new(None)),
            stopping_intentionally: Arc::new(AtomicBool::new(false)),
            playit,
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "Error bloqueando estado".to_string())?;
        let json = serde_json::to_string_pretty(&*guard).map_err(|e| e.to_string())?;
        std::fs::write(self.data_dir.join("servers_state.json"), json).map_err(|e| e.to_string())
    }

    pub fn server_dir(&self, server_id: &str) -> Result<PathBuf, String> {
        validate_safe_id(server_id)?;
        Ok(self.data_dir.join("servers").join(server_id))
    }
}

pub fn validate_safe_id(id: &str) -> Result<(), String> {
    let t = id.trim();
    if t.is_empty() || t.len() > 64 || t.contains("..") || t.contains('/') || t.contains('\\') {
        return Err("ID de servidor inválido.".to_string());
    }
    Ok(())
}

pub fn collect_host_info() -> SystemHostInfo {
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_memory(MemoryRefreshKind::everything())
            .with_cpu(CpuRefreshKind::nothing()),
    );
    let pid = Pid::from_u32(std::process::id());
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);

    SystemHostInfo {
        total_ram_mb: (sys.total_memory() / (1024 * 1024)).max(2048),
        available_ram_mb: (sys.available_memory() / (1024 * 1024)).max(1024),
        cpu_cores: sys.cpus().len().max(1),
        app_ram_mb: sys
            .process(pid)
            .map(|p| p.memory() / (1024 * 1024))
            .unwrap_or(24)
            .max(12),
    }
}

/// Builds optimal server JVM flags (Aikar's Flags for G1GC, Generational ZGC for Java 21+, or Low-RAM).
pub fn build_server_jvm_args(ram_mb: u64, preset: &str, java_major: u32) -> Vec<String> {
    let ram = ram_mb.clamp(1024, 32768);
    let mut args = vec![
        format!("-Xms{}M", if preset == "low_ram" { (ram / 2).max(512) } else { ram }),
        format!("-Xmx{}M", ram),
        "-XX:+AlwaysPreTouch".to_string(),
        "-XX:+DisableExplicitGC".to_string(),
    ];

    if preset == "zgc" && java_major >= 21 {
        args.extend([
            "-XX:+UseZGC".to_string(),
            "-XX:+ZGenerational".to_string(),
        ]);
    } else if preset == "low_ram" {
        args.extend([
            "-XX:+UseG1GC".to_string(),
            "-XX:MaxGCPauseMillis=100".to_string(),
            "-XX:+UseStringDeduplication".to_string(),
        ]);
    } else {
        // Official Aikar's Flags for Minecraft servers
        args.extend([
            "-XX:+UseG1GC".to_string(),
            "-XX:+ParallelRefProcEnabled".to_string(),
            "-XX:MaxGCPauseMillis=200".to_string(),
            "-XX:+UnlockExperimentalVMOptions".to_string(),
            "-XX:+G1NewSizePercent=30".to_string(),
            "-XX:G1MaxNewSizePercent=40".to_string(),
            "-XX:G1HeapRegionSize=8M".to_string(),
            "-XX:G1ReservePercent=20".to_string(),
            "-XX:G1HeapWastePercent=5".to_string(),
            "-XX:G1MixedGCCountTarget=4".to_string(),
            "-XX:InitiatingHeapOccupancyPercent=15".to_string(),
            "-XX:G1MixedGCLiveThresholdPercent=90".to_string(),
            "-XX:SurvivorRatio=32".to_string(),
            "-Dusing.aikars.flags=https://mcflags.emc.gs".to_string(),
            "-Daikars.new.flags=true".to_string(),
        ]);
    }

    args
}

fn emit_log(app: &AppHandle, level: &str, source: &str, msg: impl Into<String>) {
    let _ = app.emit(
        "amora-server://log",
        ConsoleLogEvent {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: level.to_string(),
            source: source.to_string(),
            message: msg.into(),
        },
    );
}

fn emit_runtime(app: &AppHandle, rt: &Arc<Mutex<ServerRuntimeStatus>>) {
    if let Ok(guard) = rt.lock() {
        let _ = app.emit("amora-server://status", guard.clone());
    }
}

/// Parses server log lines for server readiness (`Done (...)!`) and player join/leave events.
pub fn parse_server_event_line(line: &str, rt: &Arc<Mutex<ServerRuntimeStatus>>, app: &AppHandle) {
    let mut changed = false;
    if let Ok(mut st) = rt.lock() {
        if line.contains("Done (") && line.contains("For help, type") {
            st.phase = "online".to_string();
            changed = true;
        } else if let Some(idx) = line.find(" joined the game") {
            let prefix = &line[..idx];
            if let Some(player) = prefix.split_whitespace().last() {
                let clean = player.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
                if !clean.is_empty() && !st.online_players.iter().any(|p| p == clean) {
                    st.online_players.push(clean.to_string());
                    changed = true;
                }
            }
        } else if let Some(idx) = line.find(" left the game") {
            let prefix = &line[..idx];
            if let Some(player) = prefix.split_whitespace().last() {
                let clean = player.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
                let before = st.online_players.len();
                st.online_players.retain(|p| p != clean);
                if st.online_players.len() != before {
                    changed = true;
                }
            }
        }
    }
    if changed {
        emit_runtime(app, rt);
    }
}

/// Starts the selected Minecraft server asynchronously with live stdout/stderr streaming,
/// interactive stdin console, real-time RAM/CPU/uptime monitoring, scheduled backups,
/// Spanish crash analysis, and optional auto-restart on unexpected crash.
pub async fn start_minecraft_server(
    app: AppHandle,
    http: reqwest::Client,
    data_dir: PathBuf,
    profile: ServerProfile,
    rt_arc: Arc<Mutex<ServerRuntimeStatus>>,
    stdin_arc: Arc<AsyncMutex<Option<ChildStdin>>>,
    stopping_flag: Arc<AtomicBool>,
) {
    stopping_flag.store(false, Ordering::SeqCst);
    let mut crash_restarts: u8 = 0;

    loop {
        {
            if let Ok(mut st) = rt_arc.lock() {
                if st.running && crash_restarts == 0 {
                    return;
                }
                *st = ServerRuntimeStatus {
                    running: true,
                    active_server_id: Some(profile.id.clone()),
                    phase: "downloading".to_string(),
                    ..ServerRuntimeStatus::default()
                };
            }
            emit_runtime(&app, &rt_arc);
        }

        let server_dir = data_dir.join("servers").join(&profile.id);
        if let Err(e) = tokio::fs::create_dir_all(&server_dir).await {
            emit_log(&app, "ERROR", "AmoraServer", format!("Error creando carpeta: {}", e));
            reset_stopped(&app, &rt_arc);
            return;
        }

        // 1. Accept EULA automatically & ensure server.properties exists
        let eula_path = server_dir.join("eula.txt");
        if !eula_path.exists() {
            let _ = tokio::fs::write(&eula_path, "eula=true\n").await;
        }
        let props_path = server_dir.join("server.properties");
        if !props_path.exists() {
            let mut defaults = ServerProperties::default();
            defaults.server_port = profile.port;
            let _ = write_server_properties(&server_dir, &defaults);
        }

        // 2. Ensure exact Java runtime
        let req_java = required_java_for_mc(&profile.mc_version);
        emit_log(
            &app,
            "INFO",
            "AmoraServer",
            format!(
                "Verificando Java {} para Minecraft {} ({:?})...",
                req_java, profile.mc_version, profile.engine
            ),
        );
        let java_bin = match ensure_server_java(&http, &data_dir, req_java).await {
            Ok(j) => j,
            Err(e) => {
                emit_log(&app, "ERROR", "Java", e);
                reset_stopped(&app, &rt_arc);
                return;
            }
        };

        // 3. Ensure server.jar or NeoForge/Forge @args_file
        emit_log(
            &app,
            "INFO",
            "Downloader",
            format!("Preparando {:?} {}...", profile.engine, profile.mc_version),
        );
        let launch_target =
            match ensure_server_jar(&http, &server_dir, &profile.engine, &profile.mc_version, &java_bin).await {
                Ok(t) => t,
                Err(e) => {
                    emit_log(&app, "ERROR", "Downloader", e);
                    reset_stopped(&app, &rt_arc);
                    return;
                }
            };

        // 4. Spawn Java server process
        if let Ok(mut st) = rt_arc.lock() {
            st.phase = "starting".to_string();
        }
        emit_runtime(&app, &rt_arc);

        let mut jvm_args = build_server_jvm_args(profile.ram_mb, &profile.jvm_preset, req_java);
        match launch_target {
            ServerLaunchTarget::Jar(jar_path) => {
                jvm_args.push("-jar".to_string());
                jvm_args.push(jar_path.to_string_lossy().to_string());
                jvm_args.push("nogui".to_string());
            }
            ServerLaunchTarget::ArgsFile(args_path) => {
                jvm_args.push(format!("@{}", args_path.to_string_lossy()));
                jvm_args.push("nogui".to_string());
            }
        }

        #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
        let mut std_cmd = std::process::Command::new(&java_bin);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            std_cmd.creation_flags(0x08000000);
        }

        let mut cmd = AsyncCommand::from(std_cmd);
        cmd.args(&jvm_args)
            .current_dir(&server_dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                emit_log(&app, "ERROR", "Java", format!("Error iniciando servidor: {}", e));
                reset_stopped(&app, &rt_arc);
                return;
            }
        };

        let pid_opt = child.id();
        let started_at = Utc::now().timestamp();
        if let Ok(mut st) = rt_arc.lock() {
            st.pid = pid_opt;
        }
        emit_runtime(&app, &rt_arc);
        emit_log(
            &app,
            "SUCCESS",
            "AmoraServer",
            format!("Servidor iniciado (PID {:?}) en puerto {}.", pid_opt, profile.port),
        );

        if let Some(stdin) = child.stdin.take() {
            let mut guard = stdin_arc.lock().await;
            *guard = Some(stdin);
        }

        let captured_logs = Arc::new(Mutex::new(Vec::<String>::with_capacity(200)));
        let webhook_url = profile
            .discord_webhook_url
            .clone()
            .filter(|u| !u.trim().is_empty());

        if let Some(stdout) = child.stdout.take() {
            let app_o = app.clone();
            let rt_o = Arc::clone(&rt_arc);
            let buf_o = Arc::clone(&captured_logs);
            let http_o = http.clone();
            let wh_o = webhook_url.clone();
            let srv_name_o = profile.name.clone();
            let srv_ver_o = profile.mc_version.clone();
            let srv_port_o = profile.port;
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                let mut online_notified = false;
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Ok(mut b) = buf_o.lock() {
                        if b.len() >= 250 {
                            b.remove(0);
                        }
                        b.push(line.clone());
                    }
                    parse_server_event_line(&line, &rt_o, &app_o);
                    if !online_notified && line.contains("Done (") && line.contains("For help, type") {
                        online_notified = true;
                        if let Some(ref url) = wh_o {
                            let u = url.clone();
                            let h = http_o.clone();
                            let desc = format!(
                                "**{}** (`Minecraft {}`) ya está encendido y listo en el puerto `{}`.",
                                srv_name_o, srv_ver_o, srv_port_o
                            );
                            tokio::spawn(async move {
                                let _ = crate::admin::send_discord_webhook(
                                    &h,
                                    &u,
                                    "🟢 Servidor Online",
                                    &desc,
                                    0x22c55e,
                                )
                                .await;
                            });
                        }
                    }
                    emit_log(&app_o, "INFO", "Server", line);
                }
            });
        }

        if let Some(stderr) = child.stderr.take() {
            let app_e = app.clone();
            let buf_e = Arc::clone(&captured_logs);
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Ok(mut b) = buf_e.lock() {
                        if b.len() >= 250 {
                            b.remove(0);
                        }
                        b.push(line.clone());
                    }
                    emit_log(&app_e, "WARN", "ServerErr", line);
                }
            });
        }

        // Background telemetry sampler (every 2s, refreshing ONLY the server PID!)
        let monitor_handle = pid_opt.map(|server_pid_u32| {
            let rt_m = Arc::clone(&rt_arc);
            let app_m = app.clone();
            tokio::spawn(async move {
                let mut sys = System::new_with_specifics(RefreshKind::nothing());
                let target_pid = Pid::from_u32(server_pid_u32);
                loop {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    let still_running = rt_m.lock().map(|s| s.running).unwrap_or(false);
                    if !still_running {
                        break;
                    }
                    sys.refresh_processes(ProcessesToUpdate::Some(&[target_pid]), true);
                    if let Some(proc_info) = sys.process(target_pid) {
                        if let Ok(mut st) = rt_m.lock() {
                            st.ram_used_mb = proc_info.memory() / (1024 * 1024);
                            st.cpu_percent = (proc_info.cpu_usage() * 10.0).round() / 10.0;
                            st.uptime_secs = (Utc::now().timestamp() - started_at).max(0) as u64;
                        }
                        emit_runtime(&app_m, &rt_m);
                    }
                }
            })
        });

        // Optional scheduled auto-backup task
        let backup_handle = if profile.auto_backup_minutes > 0 {
            let mins = profile.auto_backup_minutes.max(15) as u64;
            let max_keep = profile.max_backups.max(1);
            let dir_b = server_dir.clone();
            let stdin_b = Arc::clone(&stdin_arc);
            let app_b = app.clone();
            Some(tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(mins * 60)).await;
                    let _ = send_console_command(&stdin_b, "save-all").await;
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    let d = dir_b.clone();
                    match tokio::task::spawn_blocking(move || {
                        let res = create_server_backup(&d)?;
                        crate::admin::prune_old_backups(&d, max_keep);
                        Ok::<BackupEntry, String>(res)
                    })
                    .await
                    {
                        Ok(Ok(entry)) => emit_log(
                            &app_b,
                            "SUCCESS",
                            "AutoBackup",
                            format!(
                                "Backup automático creado: {} ({} MB)",
                                entry.file_name, entry.size_mb
                            ),
                        ),
                        Ok(Err(e)) => emit_log(&app_b, "WARN", "AutoBackup", e),
                        Err(_) => {}
                    }
                }
            }))
        } else {
            None
        };

        // Optional scheduled in-game announcement task
        let announce_handle = if profile.scheduled_announce_minutes > 0 {
            if let Some(text) = profile
                .scheduled_announce_text
                .clone()
                .filter(|t| !t.trim().is_empty())
            {
                let mins = profile.scheduled_announce_minutes.max(5) as u64;
                let stdin_a = Arc::clone(&stdin_arc);
                let app_a = app.clone();
                Some(tokio::spawn(async move {
                    loop {
                        tokio::time::sleep(Duration::from_secs(mins * 60)).await;
                        let cmd = format!("say {}", text.trim());
                        if send_console_command(&stdin_a, &cmd).await.is_ok() {
                            emit_log(&app_a, "INFO", "Programador", format!("Anuncio enviado: {}", text.trim()));
                        }
                    }
                }))
            } else {
                None
            }
        } else {
            None
        };

        // Optional scheduled restart task with 60s/10s countdown
        let scheduled_restart_flag = Arc::new(AtomicBool::new(false));
        let restart_handle = if profile.scheduled_restart_hours > 0 {
            let secs = (profile.scheduled_restart_hours as u64) * 3600;
            let wait_before_warn = secs.saturating_sub(60);
            let stdin_r = Arc::clone(&stdin_arc);
            let app_r = app.clone();
            let flag_r = Arc::clone(&scheduled_restart_flag);
            Some(tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(wait_before_warn)).await;
                let _ = send_console_command(&stdin_r, "say [AmoraServer] Reinicio programado en 60 segundos...").await;
                emit_log(&app_r, "WARN", "Programador", "Reinicio programado en 60 segundos...");
                tokio::time::sleep(Duration::from_secs(50)).await;
                let _ = send_console_command(&stdin_r, "say [AmoraServer] Reiniciando en 10 segundos...").await;
                tokio::time::sleep(Duration::from_secs(10)).await;
                flag_r.store(true, Ordering::SeqCst);
                let _ = send_console_command(&stdin_r, "stop").await;
            }))
        } else {
            None
        };

        let exit_res = child.wait().await;
        if let Some(h) = monitor_handle {
            h.abort();
        }
        if let Some(h) = backup_handle {
            h.abort();
        }
        if let Some(h) = announce_handle {
            h.abort();
        }
        if let Some(h) = restart_handle {
            h.abort();
        }

        {
            let mut guard = stdin_arc.lock().await;
            *guard = None;
        }

        let intentional = stopping_flag.load(Ordering::SeqCst);
        let planned_restart = scheduled_restart_flag.load(Ordering::SeqCst);
        let exit_code = exit_res
            .as_ref()
            .ok()
            .and_then(|s| s.code())
            .unwrap_or(-1);

        if planned_restart && !intentional {
            emit_log(&app, "INFO", "Programador", "Reiniciando servidor tras reinicio programado...");
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        }

        let crashed = !intentional && exit_code != 0;
        if crashed {
            let snapshot_logs = captured_logs.lock().map(|g| g.clone()).unwrap_or_default();
            let report = crate::admin::analyze_server_crash(&snapshot_logs, exit_code);
            let _ = app.emit("amora-server://crash", &report);
            emit_log(
                &app,
                "ERROR",
                "CrashAnalyzer",
                format!("{} — {}", report.title, report.suggestion),
            );

            if let Some(ref url) = webhook_url {
                let desc = format!(
                    "**{}** se detuvo con error (código `{}`).\n**Diagnóstico:** {}\n**Solución:** {}",
                    profile.name, exit_code, report.title, report.suggestion
                );
                let _ = crate::admin::send_discord_webhook(&http, url, "🔴 Crash detectado", &desc, 0xef4444).await;
            }

            if profile.auto_restart && crash_restarts < 3 {
                crash_restarts += 1;
                emit_log(
                    &app,
                    "WARN",
                    "AutoRestart",
                    format!(
                        "Auto-Restart ({}/3): reiniciando el servidor en 5 segundos...",
                        crash_restarts
                    ),
                );
                tokio::time::sleep(Duration::from_secs(5)).await;
                if !stopping_flag.load(Ordering::SeqCst) {
                    continue;
                }
            }
        } else {
            if let Some(ref url) = webhook_url {
                let desc = format!("**{}** se ha apagado correctamente.", profile.name);
                let _ = crate::admin::send_discord_webhook(&http, url, "⚪ Servidor Apagado", &desc, 0x64748b).await;
            }
            match exit_res {
                Ok(status) => emit_log(
                    &app,
                    "INFO",
                    "AmoraServer",
                    format!("Servidor detenido correctamente ({}).", status),
                ),
                Err(e) => emit_log(&app, "WARN", "AmoraServer", format!("Error al cerrar servidor: {}", e)),
            }
        }

        reset_stopped(&app, &rt_arc);
        break;
    }
}

fn reset_stopped(app: &AppHandle, rt: &Arc<Mutex<ServerRuntimeStatus>>) {
    if let Ok(mut st) = rt.lock() {
        *st = ServerRuntimeStatus::default();
    }
    emit_runtime(app, rt);
}

pub async fn send_console_command(
    stdin_arc: &Arc<AsyncMutex<Option<ChildStdin>>>,
    command: &str,
) -> Result<(), String> {
    let mut guard = stdin_arc.lock().await;
    let Some(ref mut stdin) = *guard else {
        return Err("El servidor no está en ejecución.".to_string());
    };
    stdin
        .write_all(format!("{}\n", command.trim()).as_bytes())
        .await
        .map_err(|e| format!("Error enviando comando: {}", e))?;
    stdin.flush().await.map_err(|e| e.to_string())
}

/// Reads `server.properties` into a structured `ServerProperties` object.
pub fn read_server_properties(server_dir: &Path) -> ServerProperties {
    let mut props = ServerProperties::default();
    let Ok(raw) = std::fs::read_to_string(server_dir.join("server.properties")) else {
        return props;
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        match k.trim() {
            "motd" => props.motd = v.to_string(),
            "max-players" => {
                if let Ok(n) = v.parse() {
                    props.max_players = n;
                }
            }
            "difficulty" => props.difficulty = v.to_string(),
            "gamemode" => props.gamemode = v.to_string(),
            "online-mode" => props.online_mode = v == "true",
            "pvp" => props.pvp = v == "true",
            "white-list" => props.white_list = v == "true",
            "view-distance" => {
                if let Ok(n) = v.parse() {
                    props.view_distance = n;
                }
            }
            "simulation-distance" => {
                if let Ok(n) = v.parse() {
                    props.simulation_distance = n;
                }
            }
            "level-seed" => props.level_seed = v.to_string(),
            "server-port" => {
                if let Ok(n) = v.parse() {
                    props.server_port = n;
                }
            }
            _ => {}
        }
    }
    props
}

/// Writes updated `ServerProperties` preserving any extra keys already present in `server.properties`.
pub fn write_server_properties(server_dir: &Path, props: &ServerProperties) -> Result<(), String> {
    std::fs::create_dir_all(server_dir).map_err(|e| e.to_string())?;
    let path = server_dir.join("server.properties");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();

    let mut updates: HashMap<&str, String> = HashMap::new();
    updates.insert("motd", props.motd.clone());
    updates.insert("max-players", props.max_players.to_string());
    updates.insert("difficulty", props.difficulty.clone());
    updates.insert("gamemode", props.gamemode.clone());
    updates.insert("online-mode", props.online_mode.to_string());
    updates.insert("pvp", props.pvp.to_string());
    updates.insert("white-list", props.white_list.to_string());
    updates.insert("view-distance", props.view_distance.to_string());
    updates.insert("simulation-distance", props.simulation_distance.to_string());
    updates.insert("level-seed", props.level_seed.clone());
    updates.insert("server-port", props.server_port.to_string());

    let mut out_lines: Vec<String> = Vec::new();
    let mut written_keys = std::collections::HashSet::new();

    for line in existing.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('#') {
            if let Some((k, _)) = trimmed.split_once('=') {
                let key = k.trim();
                if let Some(new_val) = updates.get(key) {
                    out_lines.push(format!("{}={}", key, new_val));
                    written_keys.insert(key.to_string());
                    continue;
                }
            }
        }
        out_lines.push(line.to_string());
    }

    if out_lines.is_empty() {
        out_lines.push("# Generated by AmoraServer".to_string());
    }
    let mut missing: Vec<(&&str, &String)> = updates
        .iter()
        .filter(|(k, _)| !written_keys.contains(**k))
        .collect();
    missing.sort_by_key(|(k, _)| **k);
    for (k, v) in missing {
        out_lines.push(format!("{}={}", k, v));
    }

    std::fs::write(&path, format!("{}\n", out_lines.join("\n"))).map_err(|e| e.to_string())
}

fn zip_folder(
    base_prefix: &str,
    dir: &Path,
    zip: &mut ZipWriter<File>,
    opts: SimpleFileOptions,
) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "session.lock" {
            continue;
        }
        let zip_name = format!("{}/{}", base_prefix, name);
        if path.is_dir() {
            zip.add_directory(format!("{}/", zip_name), opts)
                .map_err(|e| e.to_string())?;
            zip_folder(&zip_name, &path, zip, opts)?;
        } else {
            zip.start_file(zip_name, opts).map_err(|e| e.to_string())?;
            let mut f = File::open(&path).map_err(|e| e.to_string())?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = f.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                zip.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

pub fn create_server_backup(server_dir: &Path) -> Result<BackupEntry, String> {
    let backups_dir = server_dir.join("backups");
    std::fs::create_dir_all(&backups_dir).map_err(|e| e.to_string())?;

    let world_dirs = ["world", "world_nether", "world_the_end"];
    let present: Vec<&str> = world_dirs
        .into_iter()
        .filter(|w| server_dir.join(w).is_dir())
        .collect();
    if present.is_empty() {
        return Err("Todavía no existe la carpeta 'world'. Inicia el servidor al menos una vez.".to_string());
    }

    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let file_name = format!("world_backup_{}.zip", stamp);
    let zip_path = backups_dir.join(&file_name);

    let file = File::create(&zip_path).map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for w in present {
        zip_folder(w, &server_dir.join(w), &mut zip, opts)?;
    }
    zip.finish().map_err(|e| e.to_string())?;

    let bytes = std::fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(0);
    let size_mb = ((bytes as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0;
    Ok(BackupEntry {
        file_name,
        size_mb,
        created_at: Local::now().format("%d/%m/%Y %H:%M").to_string(),
    })
}

pub fn list_server_backups(server_dir: &Path) -> Vec<BackupEntry> {
    let Ok(entries) = std::fs::read_dir(server_dir.join("backups")) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("zip") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let size_mb = ((meta.len() as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        let created_at = meta
            .modified()
            .map(|st| {
                let dt: DateTime<Local> = st.into();
                dt.format("%d/%m/%Y %H:%M").to_string()
            })
            .unwrap_or_default();
        list.push(BackupEntry {
            file_name: entry.file_name().to_string_lossy().to_string(),
            size_mb,
            created_at,
        });
    }
    list.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    list
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_server_properties_preserving_custom_keys() {
        let tmp = std::env::temp_dir().join(format!("amora_srv_props_{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("server.properties"), "enable-rcon=true\nmotd=Old\n").unwrap();

        let mut props = read_server_properties(&tmp);
        props.motd = "Nuevo AmoraServer".to_string();
        props.max_players = 42;
        props.online_mode = false;
        write_server_properties(&tmp, &props).unwrap();

        let raw = std::fs::read_to_string(tmp.join("server.properties")).unwrap();
        assert!(raw.contains("enable-rcon=true"));
        let reloaded = read_server_properties(&tmp);
        assert_eq!(reloaded.motd, "Nuevo AmoraServer");
        assert_eq!(reloaded.max_players, 42);
        assert!(!reloaded.online_mode);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn builds_aikars_and_zgc_server_flags() {
        let aikar = build_server_jvm_args(4096, "aikar_g1gc", 21);
        assert!(aikar.iter().any(|f| f == "-XX:+UseG1GC"));
        let zgc = build_server_jvm_args(4096, "zgc", 21);
        assert!(zgc.iter().any(|f| f == "-XX:+UseZGC"));
    }
}
