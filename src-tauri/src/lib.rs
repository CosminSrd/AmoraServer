pub mod admin;
pub mod downloads;
pub mod models;
pub mod playit;
pub mod server;
pub mod updater;

use admin::{
    apply_tps_optimization_pack, get_server_icon, import_server_mrpack, list_config_files,
    modify_access_list, prune_old_backups, read_access_lists, read_config_file,
    restore_server_backup, save_config_file, save_server_icon, send_discord_webhook,
};
use downloads::{install_modrinth_addon, search_modrinth_addons};
use models::{
    BackupEntry, ConfigFileEntry, ModrinthAddon, OptimizeResult, PlayerAccessLists, PlayitStatus,
    ServerEngine, ServerProfile, ServerProperties, ServerRuntimeStatus, ServerUpdateInfo,
    SystemHostInfo,
};
use server::{
    collect_host_info, create_server_backup, list_server_backups, open_folder,
    read_server_properties, send_console_command, start_minecraft_server, validate_safe_id,
    write_server_properties, PersistedServersState, ServerAppState,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, State};
use updater::{apply_self_update, check_github_update};

#[tauri::command]
fn get_servers_state(state: State<'_, ServerAppState>) -> Result<PersistedServersState, String> {
    let guard = state.inner.lock().map_err(|_| "Error leyendo estado".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
fn get_host_info() -> SystemHostInfo {
    collect_host_info()
}

#[tauri::command]
fn get_runtime_status(state: State<'_, ServerAppState>) -> ServerRuntimeStatus {
    state.runtime.lock().map(|g| g.clone()).unwrap_or_default()
}

#[tauri::command]
fn get_playit_status(state: State<'_, ServerAppState>) -> PlayitStatus {
    state.playit.get_status(&state.data_dir)
}

#[tauri::command]
fn upsert_server_profile(
    profile: ServerProfile,
    set_active: bool,
    state: State<'_, ServerAppState>,
) -> Result<PersistedServersState, String> {
    validate_safe_id(&profile.id)?;
    let snapshot = {
        let mut guard = state.inner.lock().map_err(|_| "Error guardando servidor".to_string())?;
        if let Some(existing) = guard.servers.iter_mut().find(|s| s.id == profile.id) {
            *existing = profile.clone();
        } else {
            guard.servers.insert(0, profile.clone());
        }
        if set_active {
            guard.active_server_id = profile.id;
        }
        guard.clone()
    };
    state.save()?;
    Ok(snapshot)
}

#[tauri::command]
fn select_server_profile(
    server_id: String,
    state: State<'_, ServerAppState>,
) -> Result<PersistedServersState, String> {
    let snapshot = {
        let mut guard = state.inner.lock().map_err(|_| "Error cambiando servidor".to_string())?;
        if guard.servers.iter().any(|s| s.id == server_id) {
            guard.active_server_id = server_id;
        }
        guard.clone()
    };
    state.save()?;
    Ok(snapshot)
}

#[tauri::command]
async fn start_server(
    server_id: String,
    app: AppHandle,
    state: State<'_, ServerAppState>,
) -> Result<(), String> {
    let profile = {
        let guard = state.inner.lock().map_err(|_| "Error leyendo estado".to_string())?;
        guard
            .servers
            .iter()
            .find(|s| s.id == server_id)
            .cloned()
            .ok_or_else(|| "Servidor no encontrado.".to_string())?
    };

    let auto_playit = profile.auto_start_playit;
    let http = state.http.clone();
    let data_dir = state.data_dir.clone();
    let rt = Arc::clone(&state.runtime);
    let stdin = Arc::clone(&state.stdin_pipe);
    let stop_flag = Arc::clone(&state.stopping_intentionally);
    let app_srv = app.clone();

    tokio::spawn(async move {
        start_minecraft_server(app_srv, http, data_dir, profile, rt, stdin, stop_flag).await;
    });

    if auto_playit {
        let _ = state.playit.start(&state.http, &state.data_dir, app).await;
    }

    Ok(())
}

#[tauri::command]
async fn stop_server(state: State<'_, ServerAppState>) -> Result<(), String> {
    state.stopping_intentionally.store(true, Ordering::SeqCst);
    if let Ok(mut st) = state.runtime.lock() {
        if st.running {
            st.phase = "stopping".to_string();
        }
    }
    send_console_command(&state.stdin_pipe, "stop").await
}

#[tauri::command]
async fn send_server_command(
    command: String,
    state: State<'_, ServerAppState>,
) -> Result<(), String> {
    send_console_command(&state.stdin_pipe, &command).await
}

#[tauri::command]
async fn start_playit_tunnel(
    app: AppHandle,
    state: State<'_, ServerAppState>,
) -> Result<PlayitStatus, String> {
    state.playit.start(&state.http, &state.data_dir, app).await
}

#[tauri::command]
async fn stop_playit_tunnel(
    app: AppHandle,
    state: State<'_, ServerAppState>,
) -> Result<PlayitStatus, String> {
    Ok(state.playit.stop(&app).await)
}

#[tauri::command]
fn get_server_properties(
    server_id: String,
    state: State<'_, ServerAppState>,
) -> Result<ServerProperties, String> {
    let dir = state.server_dir(&server_id)?;
    Ok(read_server_properties(&dir))
}

#[tauri::command]
fn save_server_properties(
    server_id: String,
    properties: ServerProperties,
    state: State<'_, ServerAppState>,
) -> Result<(), String> {
    let dir = state.server_dir(&server_id)?;
    write_server_properties(&dir, &properties)
}

#[tauri::command]
async fn search_addons(
    query: String,
    mc_version: String,
    engine: ServerEngine,
    state: State<'_, ServerAppState>,
) -> Result<Vec<ModrinthAddon>, String> {
    Ok(search_modrinth_addons(&state.http, &query, &mc_version, &engine).await)
}

#[tauri::command]
async fn install_addon(
    server_id: String,
    slug: String,
    state: State<'_, ServerAppState>,
) -> Result<String, String> {
    let (mc_version, engine) = {
        let guard = state.inner.lock().map_err(|_| "Error leyendo estado".to_string())?;
        let srv = guard
            .servers
            .iter()
            .find(|s| s.id == server_id)
            .ok_or_else(|| "Servidor no encontrado.".to_string())?;
        (srv.mc_version.clone(), srv.engine.clone())
    };
    let dir = state.server_dir(&server_id)?;
    let filename = install_modrinth_addon(&state.http, &dir, &mc_version, &engine, &slug).await?;

    {
        let mut guard = state.inner.lock().map_err(|_| "Error guardando addon".to_string())?;
        if let Some(srv) = guard.servers.iter_mut().find(|s| s.id == server_id) {
            if !srv.installed_addons.contains(&slug) {
                srv.installed_addons.push(slug);
            }
        }
    }
    let _ = state.save();
    Ok(filename)
}

#[tauri::command]
async fn list_backups(
    server_id: String,
    state: State<'_, ServerAppState>,
) -> Result<Vec<BackupEntry>, String> {
    let dir = state.server_dir(&server_id)?;
    tokio::task::spawn_blocking(move || list_server_backups(&dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn backup_server_world(
    server_id: String,
    state: State<'_, ServerAppState>,
) -> Result<BackupEntry, String> {
    let max_keep = {
        let guard = state.inner.lock().map_err(|_| "Error leyendo estado".to_string())?;
        guard
            .servers
            .iter()
            .find(|s| s.id == server_id)
            .map(|s| s.max_backups)
            .unwrap_or(5)
    };
    let dir = state.server_dir(&server_id)?;
    tokio::task::spawn_blocking(move || {
        let entry = create_server_backup(&dir)?;
        prune_old_backups(&dir, max_keep);
        Ok(entry)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn restore_backup(
    server_id: String,
    file_name: String,
    state: State<'_, ServerAppState>,
) -> Result<(), String> {
    let running = state.runtime.lock().map(|r| r.running).unwrap_or(false);
    if running {
        return Err("Apaga el servidor antes de restaurar un backup.".into());
    }
    let dir = state.server_dir(&server_id)?;
    tokio::task::spawn_blocking(move || restore_server_backup(&dir, &file_name))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_access_lists(
    server_id: String,
    state: State<'_, ServerAppState>,
) -> Result<PlayerAccessLists, String> {
    let dir = state.server_dir(&server_id)?;
    Ok(read_access_lists(&dir))
}

#[tauri::command]
fn update_access_list(
    server_id: String,
    list_kind: String,
    action: String,
    username: String,
    reason: Option<String>,
    state: State<'_, ServerAppState>,
) -> Result<PlayerAccessLists, String> {
    let dir = state.server_dir(&server_id)?;
    modify_access_list(&dir, &list_kind, &action, &username, reason.as_deref())
}

#[tauri::command]
fn fetch_server_icon(
    server_id: String,
    state: State<'_, ServerAppState>,
) -> Result<Option<String>, String> {
    let dir = state.server_dir(&server_id)?;
    Ok(get_server_icon(&dir))
}

#[tauri::command]
fn upload_server_icon(
    server_id: String,
    png_base64: String,
    state: State<'_, ServerAppState>,
) -> Result<String, String> {
    let dir = state.server_dir(&server_id)?;
    save_server_icon(&dir, &png_base64)
}

#[tauri::command]
async fn optimize_server_tps(
    server_id: String,
    state: State<'_, ServerAppState>,
) -> Result<OptimizeResult, String> {
    let (mc_version, engine) = {
        let guard = state.inner.lock().map_err(|_| "Error leyendo estado".to_string())?;
        let srv = guard
            .servers
            .iter()
            .find(|s| s.id == server_id)
            .ok_or_else(|| "Servidor no encontrado.".to_string())?;
        (srv.mc_version.clone(), srv.engine.clone())
    };
    let dir = state.server_dir(&server_id)?;
    let res = apply_tps_optimization_pack(&state.http, &dir, &mc_version, &engine).await?;

    {
        let mut guard = state.inner.lock().map_err(|_| "Error guardando addons".to_string())?;
        if let Some(srv) = guard.servers.iter_mut().find(|s| s.id == server_id) {
            for slug in &res.installed {
                if !srv.installed_addons.contains(slug) {
                    srv.installed_addons.push(slug.clone());
                }
            }
        }
    }
    let _ = state.save();
    Ok(res)
}

#[tauri::command]
async fn check_server_updates(
    state: State<'_, ServerAppState>,
) -> Result<ServerUpdateInfo, String> {
    let client = state.http.clone();
    check_github_update(&client).await
}

#[tauri::command]
async fn install_server_update(
    update_info: ServerUpdateInfo,
    app: AppHandle,
    state: State<'_, ServerAppState>,
) -> Result<(), String> {
    let client = state.http.clone();
    apply_self_update(app, client, update_info).await
}

#[tauri::command]
fn open_server_folder(
    server_id: String,
    subfolder: Option<String>,
    state: State<'_, ServerAppState>,
) -> Result<(), String> {
    let mut dir = state.server_dir(&server_id)?;
    if let Some(sub) = subfolder.filter(|s| !s.trim().is_empty()) {
        validate_safe_id(&sub)?;
        dir = dir.join(sub);
    }
    open_folder(&dir)
}

#[tauri::command]
async fn test_discord_webhook(
    webhook_url: String,
    server_name: String,
    state: State<'_, ServerAppState>,
) -> Result<(), String> {
    let desc = format!("Webhook conectado correctamente al servidor **{}**.", server_name);
    send_discord_webhook(&state.http, &webhook_url, "✅ Prueba de AmoraServer", &desc, 0x22c55e).await
}

#[tauri::command]
fn list_server_configs(
    server_id: String,
    state: State<'_, ServerAppState>,
) -> Result<Vec<ConfigFileEntry>, String> {
    let dir = state.server_dir(&server_id)?;
    Ok(list_config_files(&dir))
}

#[tauri::command]
fn read_server_config(
    server_id: String,
    rel_path: String,
    state: State<'_, ServerAppState>,
) -> Result<String, String> {
    let dir = state.server_dir(&server_id)?;
    read_config_file(&dir, &rel_path)
}

#[tauri::command]
fn save_server_config(
    server_id: String,
    rel_path: String,
    content: String,
    state: State<'_, ServerAppState>,
) -> Result<(), String> {
    let dir = state.server_dir(&server_id)?;
    save_config_file(&dir, &rel_path, &content)
}

#[tauri::command]
async fn import_mrpack_server(
    server_id: String,
    mrpack_base64: String,
    state: State<'_, ServerAppState>,
) -> Result<(PersistedServersState, String), String> {
    let running = state.runtime.lock().map(|r| r.running).unwrap_or(false);
    if running {
        return Err("Apaga el servidor antes de importar un modpack .mrpack.".into());
    }
    let dir = state.server_dir(&server_id)?;
    let (mc_version, engine, summary) =
        import_server_mrpack(&state.http, &dir, &mrpack_base64).await?;

    let snapshot = {
        let mut guard = state.inner.lock().map_err(|_| "Error actualizando perfil".to_string())?;
        if let Some(srv) = guard.servers.iter_mut().find(|s| s.id == server_id) {
            srv.mc_version = mc_version;
            srv.engine = engine;
        }
        guard.clone()
    };
    let _ = state.save();
    Ok((snapshot, summary))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = ServerAppState::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            get_servers_state,
            get_host_info,
            get_runtime_status,
            get_playit_status,
            upsert_server_profile,
            select_server_profile,
            start_server,
            stop_server,
            send_server_command,
            start_playit_tunnel,
            stop_playit_tunnel,
            get_server_properties,
            save_server_properties,
            search_addons,
            install_addon,
            list_backups,
            backup_server_world,
            restore_backup,
            get_access_lists,
            update_access_list,
            fetch_server_icon,
            upload_server_icon,
            optimize_server_tps,
            check_server_updates,
            install_server_update,
            open_server_folder,
            test_discord_webhook,
            list_server_configs,
            read_server_config,
            save_server_config,
            import_mrpack_server
        ])
        .run(tauri::generate_context!())
        .expect("error while running AmoraServer");
}
