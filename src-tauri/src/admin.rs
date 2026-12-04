use crate::downloads::install_modrinth_addon;
use crate::models::{
    AccessEntry, OptimizeResult, PlayerAccessLists, ServerCrashReport, ServerEngine,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use md5::{Digest as Md5Digest, Md5};
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::path::Path;

/// RFC 4122 v3 Offline UUID matching Minecraft servers.
pub fn offline_uuid(username: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{username}").as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

/// Analyzes server logs in Spanish when the Minecraft server exits unexpectedly.
pub fn analyze_server_crash(logs: &[String], exit_code: i32) -> ServerCrashReport {
    let joined = logs.join("\n");
    let lower = joined.to_lowercase();

    let find_line = |pat: &str| {
        logs.iter()
            .rev()
            .find(|l| l.to_lowercase().contains(pat))
            .cloned()
    };

    if lower.contains("failed to bind to port") || lower.contains("address already in use") {
        return ServerCrashReport {
            title: "Puerto del servidor ya ocupado".into(),
            summary: "Otro proceso ya está usando el mismo puerto (normalmente 25565).".into(),
            suggestion: "Cierra cualquier otro servidor abierto o cambia el puerto en la pestaña Ajustes (ej. 25566).".into(),
            exit_code,
            suspect_line: find_line("port"),
        };
    }

    if lower.contains("outofmemoryerror") {
        return ServerCrashReport {
            title: "El servidor se quedó sin RAM (OutOfMemoryError)".into(),
            summary: "Java superó el límite de memoria asignado (-Xmx).".into(),
            suggestion: "Asigna más RAM al servidor (4–6 GB para plugins/mods) o activa el Pack de Optimización 20 TPS.".into(),
            exit_code,
            suspect_line: find_line("outofmemoryerror"),
        };
    }

    if lower.contains("unsupportedclassversionerror") || lower.contains("class file version") {
        return ServerCrashReport {
            title: "Versión de Java incompatible".into(),
            summary: "El motor o un plugin/mod requiere una versión de Java más moderna.".into(),
            suggestion: "Reinicia el servidor para que AmoraServer descargue el Java Adoptium exacto para esta versión.".into(),
            exit_code,
            suspect_line: find_line("class file version"),
        };
    }

    if lower.contains("watching server") || lower.contains("a single server tick took") {
        return ServerCrashReport {
            title: "Servidor congelado por lag extremo (Watchdog)".into(),
            summary: "Un tick tardó más de 60 segundos y el Watchdog detuvo el proceso.".into(),
            suggestion: "Instala el Pack 20 TPS (incluye Spark) y reduce view-distance/simulation-distance.".into(),
            exit_code,
            suspect_line: find_line("tick"),
        };
    }

    if lower.contains("modresolutionexception")
        || lower.contains("missing or unsupported mandatory dependencies")
    {
        return ServerCrashReport {
            title: "Falta una dependencia de un mod".into(),
            summary: "Uno de los mods del servidor requiere una librería adicional (ej. Fabric API, Architectury).".into(),
            suggestion: "Revisa la línea de error en la Consola e instala la librería faltante desde Plugins/Mods.".into(),
            exit_code,
            suspect_line: find_line("requires"),
        };
    }

    if lower.contains("mixintransformererror") || lower.contains("mixinapplyerror") {
        return ServerCrashReport {
            title: "Conflicto de Mixin entre mods".into(),
            summary: "Un mod es incompatible con esta versión de Minecraft o con otro mod instalado.".into(),
            suggestion: "Comprueba en la Consola qué mod aparece junto a Mixin y retíralo o actualízalo.".into(),
            exit_code,
            suspect_line: find_line("mixin"),
        };
    }

    ServerCrashReport {
        title: format!("El servidor se detuvo inesperadamente (código {exit_code})"),
        summary: "No se detectó una firma de error estándar automática.".into(),
        suggestion: "Abre la pestaña Consola para inspeccionar las últimas líneas o pega el log en AmoraDoctor.".into(),
        exit_code,
        suspect_line: logs.last().cloned(),
    }
}

fn read_json_array(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<Value>>(&raw).ok())
        .unwrap_or_default()
}

pub fn read_access_lists(server_dir: &Path) -> PlayerAccessLists {
    let parse_entries = |file: &str, extra_key: Option<&str>| -> Vec<AccessEntry> {
        read_json_array(&server_dir.join(file))
            .into_iter()
            .filter_map(|v| {
                let name = v.get("name")?.as_str()?.to_string();
                let uuid = v
                    .get("uuid")
                    .and_then(|u| u.as_str())
                    .unwrap_or("")
                    .to_string();
                let extra = extra_key
                    .and_then(|k| v.get(k))
                    .map(|val| match val {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    });
                Some(AccessEntry { name, uuid, extra })
            })
            .collect()
    };

    PlayerAccessLists {
        whitelist: parse_entries("whitelist.json", None),
        ops: parse_entries("ops.json", Some("level")),
        banned: parse_entries("banned-players.json", Some("reason")),
    }
}

pub fn modify_access_list(
    server_dir: &Path,
    list_kind: &str,
    action: &str,
    username: &str,
    reason: Option<&str>,
) -> Result<PlayerAccessLists, String> {
    let clean_name = username.trim();
    if clean_name.len() < 3 || clean_name.len() > 16 {
        return Err("El nombre del jugador debe tener entre 3 y 16 caracteres.".into());
    }

    fs::create_dir_all(server_dir).map_err(|e| e.to_string())?;
    let file_name = match list_kind {
        "whitelist" => "whitelist.json",
        "ops" => "ops.json",
        "banned" => "banned-players.json",
        _ => return Err("Lista inválida.".into()),
    };
    let path = server_dir.join(file_name);
    let mut arr = read_json_array(&path);

    // Always deduplicate by username (case-insensitive)
    arr.retain(|v| {
        v.get("name")
            .and_then(|n| n.as_str())
            .map(|n| !n.eq_ignore_ascii_case(clean_name))
            .unwrap_or(true)
    });

    if action == "add" {
        let uuid = offline_uuid(clean_name);
        let item = match list_kind {
            "whitelist" => json!({ "uuid": uuid, "name": clean_name }),
            "ops" => json!({
                "uuid": uuid,
                "name": clean_name,
                "level": 4,
                "bypassesPlayerLimit": false
            }),
            "banned" => json!({
                "uuid": uuid,
                "name": clean_name,
                "created": chrono::Utc::now().to_rfc3339(),
                "source": "AmoraServer",
                "expires": "forever",
                "reason": reason.unwrap_or("Baneado por un administrador")
            }),
            _ => unreachable!(),
        };
        arr.push(item);
    }

    let serialized = serde_json::to_string_pretty(&arr).map_err(|e| e.to_string())?;
    fs::write(&path, serialized).map_err(|e| format!("Error guardando {file_name}: {e}"))?;

    Ok(read_access_lists(server_dir))
}

pub fn get_server_icon(server_dir: &Path) -> Option<String> {
    let bytes = fs::read(server_dir.join("server-icon.png")).ok()?;
    Some(format!("data:image/png;base64,{}", B64.encode(bytes)))
}

pub fn save_server_icon(server_dir: &Path, png_base64: &str) -> Result<String, String> {
    let cleaned = png_base64
        .trim()
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(png_base64.trim());
    let bytes = B64
        .decode(cleaned)
        .map_err(|_| "Imagen PNG inválida.".to_string())?;
    if bytes.len() < 24 || bytes.len() > 256 * 1024 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("El icono debe ser un PNG válido menor de 256 KB.".into());
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if w != 64 || h != 64 {
        return Err(format!("server-icon.png debe medir exactamente 64×64 (recibido {w}×{h})."));
    }

    fs::create_dir_all(server_dir).map_err(|e| e.to_string())?;
    fs::write(server_dir.join("server-icon.png"), &bytes).map_err(|e| e.to_string())?;
    Ok(format!("data:image/png;base64,{}", B64.encode(bytes)))
}

pub fn prune_old_backups(server_dir: &Path, max_keep: usize) {
    if max_keep == 0 {
        return;
    }
    let dir = server_dir.join("backups");
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<(String, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".zip") {
                Some((name, e.path()))
            } else {
                None
            }
        })
        .collect();

    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().skip(max_keep) {
        let _ = fs::remove_file(path);
    }
}

/// Restores a `.zip` world backup safely (zip-slip checked). Caller must ensure server is stopped.
pub fn restore_server_backup(server_dir: &Path, file_name: &str) -> Result<(), String> {
    if file_name.contains("..") || file_name.contains('/') || file_name.contains('\\') || !file_name.ends_with(".zip") {
        return Err("Nombre de backup inválido.".into());
    }
    let zip_path = server_dir.join("backups").join(file_name);
    if !zip_path.exists() {
        return Err("El archivo de backup no existe.".into());
    }

    let file = fs::File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("ZIP corrupto: {e}"))?;

    // Remove existing world folders before restoring
    for folder in ["world", "world_nether", "world_the_end"] {
        let p = server_dir.join(folder);
        if p.exists() {
            let _ = fs::remove_dir_all(&p);
        }
    }

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = server_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
            io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

/// Installs the 20 TPS optimization stack for the chosen engine and tunes safe server defaults.
pub async fn apply_tps_optimization_pack(
    http: &reqwest::Client,
    server_dir: &Path,
    mc_version: &str,
    engine: &ServerEngine,
) -> Result<OptimizeResult, String> {
    fs::create_dir_all(server_dir).map_err(|e| e.to_string())?;
    let mut installed = Vec::new();
    let mut notes = Vec::new();

    let slugs: Vec<&str> = match engine {
        ServerEngine::Paper | ServerEngine::Purpur => vec!["spark", "chunky"],
        ServerEngine::Fabric => vec!["lithium", "ferrite-core", "spark", "chunky"],
        ServerEngine::NeoForge | ServerEngine::Forge => vec!["ferrite-core", "spark"],
        ServerEngine::Vanilla => vec![],
    };

    for slug in slugs {
        match install_modrinth_addon(http, server_dir, mc_version, engine, slug).await {
            Ok(_) => installed.push(slug.to_string()),
            Err(e) => notes.push(format!("{slug} omitido: {e}")),
        }
    }

    // Tune server.properties view/simulation distance for stable 20 TPS
    let mut props = crate::server::read_server_properties(server_dir);
    if props.view_distance > 8 {
        props.view_distance = 8;
        notes.push("view-distance ajustado a 8 chunks para reducir carga de CPU.".into());
    }
    if props.simulation_distance > 6 {
        props.simulation_distance = 6;
        notes.push("simulation-distance ajustado a 6 chunks para mantener 20 TPS.".into());
    }
    crate::server::write_server_properties(server_dir, &props)?;

    // For Paper/Purpur, write safe bukkit.yml spawn-limits if not yet present
    if matches!(engine, ServerEngine::Paper | ServerEngine::Purpur) {
        let bukkit_yml = server_dir.join("bukkit.yml");
        if !bukkit_yml.exists() {
            let _ = fs::write(
                &bukkit_yml,
                "spawn-limits:\n  monsters: 50\n  animals: 8\n  water-animals: 3\n  ambient: 1\nticks-per:\n  monster-spawns: 4\n  autosave: 6000\n",
            );
            notes.push("bukkit.yml optimizado (spawn-limits y autosave).".into());
        }
    }

    Ok(OptimizeResult { installed, notes })
}

/// Validates and sends a rich Discord Webhook embed.
pub fn validate_discord_webhook(url: &str) -> Result<String, String> {
    let clean = url.trim();
    if !(clean.starts_with("https://discord.com/api/webhooks/")
        || clean.starts_with("https://discordapp.com/api/webhooks/")
        || clean.starts_with("https://ptb.discord.com/api/webhooks/")
        || clean.starts_with("https://canary.discord.com/api/webhooks/"))
    {
        return Err("La URL debe ser un Webhook oficial de Discord (https://discord.com/api/webhooks/...).".into());
    }
    Ok(clean.to_string())
}

pub async fn send_discord_webhook(
    http: &reqwest::Client,
    webhook_url: &str,
    title: &str,
    description: &str,
    color: u32,
) -> Result<(), String> {
    let url = validate_discord_webhook(webhook_url)?;
    let payload = json!({
        "username": "AmoraServer",
        "embeds": [{
            "title": title,
            "description": description,
            "color": color,
            "footer": { "text": "AmoraServer · CosminSrd" },
            "timestamp": chrono::Utc::now().to_rfc3339()
        }]
    });
    let resp = http
        .post(&url)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Error enviando Webhook a Discord: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Discord rechazó el Webhook (HTTP {}).", resp.status()));
    }
    Ok(())
}

pub const ALLOWED_CONFIG_FILES: &[&str] = &[
    "bukkit.yml",
    "spigot.yml",
    "purpur.yml",
    "eula.txt",
    "config/paper-world-defaults.yml",
    "config/paper-global.yml",
];

fn validate_config_rel_path(rel_path: &str) -> Result<&'static str, String> {
    ALLOWED_CONFIG_FILES
        .iter()
        .copied()
        .find(|allowed| *allowed == rel_path)
        .ok_or_else(|| "Archivo de configuración no permitido.".to_string())
}

pub fn list_config_files(server_dir: &Path) -> Vec<crate::models::ConfigFileEntry> {
    ALLOWED_CONFIG_FILES
        .iter()
        .map(|rel| crate::models::ConfigFileEntry {
            path: (*rel).to_string(),
            exists: server_dir.join(rel).exists(),
        })
        .collect()
}

pub fn read_config_file(server_dir: &Path, rel_path: &str) -> Result<String, String> {
    let safe = validate_config_rel_path(rel_path)?;
    let target = server_dir.join(safe);
    if !target.exists() {
        return Ok(String::new());
    }
    fs::read_to_string(&target).map_err(|e| format!("Error leyendo {safe}: {e}"))
}

pub fn save_config_file(server_dir: &Path, rel_path: &str, content: &str) -> Result<(), String> {
    let safe = validate_config_rel_path(rel_path)?;
    let target = server_dir.join(safe);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&target, content).map_err(|e| format!("Error guardando {safe}: {e}"))
}

/// Imports a Modrinth `.mrpack` modpack into a server directory:
/// downloads all server-compatible files (`env.server != "unsupported"`) and extracts
/// `overrides/` + `server-overrides/`. Returns `(mc_version, engine, summary)`.
pub async fn import_server_mrpack(
    http: &reqwest::Client,
    server_dir: &Path,
    mrpack_base64: &str,
) -> Result<(String, ServerEngine, String), String> {
    let cleaned = mrpack_base64
        .trim()
        .split_once(',')
        .map(|(_, b)| b)
        .unwrap_or(mrpack_base64.trim());
    let zip_bytes = B64
        .decode(cleaned)
        .map_err(|_| "Archivo .mrpack inválido (base64 corrupto).".to_string())?;
    if zip_bytes.len() > 150 * 1024 * 1024 {
        return Err("El archivo .mrpack supera el límite de 150 MB.".into());
    }

    let cursor = io::Cursor::new(zip_bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|e| format!("Archivo .mrpack corrupto: {e}"))?;

    let index_json: Value = {
        let mut idx = archive
            .by_name("modrinth.index.json")
            .map_err(|_| "El archivo no contiene modrinth.index.json.".to_string())?;
        let mut raw = String::new();
        io::Read::read_to_string(&mut idx, &mut raw).map_err(|e| e.to_string())?;
        serde_json::from_str(&raw).map_err(|e| format!("modrinth.index.json inválido: {e}"))?
    };

    let pack_name = index_json
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Modpack")
        .to_string();
    let deps = index_json.get("dependencies");
    let mc_version = deps
        .and_then(|d| d.get("minecraft"))
        .and_then(|v| v.as_str())
        .unwrap_or("1.21.4")
        .to_string();
    let engine = if deps.and_then(|d| d.get("fabric-loader")).is_some() {
        ServerEngine::Fabric
    } else if deps.and_then(|d| d.get("neoforge")).is_some() {
        ServerEngine::NeoForge
    } else if deps.and_then(|d| d.get("forge")).is_some() {
        ServerEngine::Forge
    } else {
        ServerEngine::Paper
    };

    fs::create_dir_all(server_dir).map_err(|e| e.to_string())?;

    // Extract overrides/ and server-overrides/
    let mut overrides_count = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let rel = if let Ok(r) = enclosed.strip_prefix("server-overrides") {
            r.to_path_buf()
        } else if let Ok(r) = enclosed.strip_prefix("overrides") {
            r.to_path_buf()
        } else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out_path = server_dir.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = fs::File::create(&out_path).map_err(|e| e.to_string())?;
            io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            overrides_count += 1;
        }
    }

    // Download server-compatible mod/plugin files
    let mut downloaded = 0usize;
    if let Some(files) = index_json.get("files").and_then(|v| v.as_array()) {
        for f in files {
            let server_env = f
                .get("env")
                .and_then(|e| e.get("server"))
                .and_then(|s| s.as_str())
                .unwrap_or("required");
            if server_env == "unsupported" {
                continue;
            }
            let Some(rel_str) = f.get("path").and_then(|p| p.as_str()) else {
                continue;
            };
            if rel_str.contains("..") || rel_str.starts_with('/') || rel_str.starts_with('\\') {
                continue;
            }
            let Some(url) = f
                .get("downloads")
                .and_then(|d| d.as_array())
                .and_then(|arr| arr.iter().filter_map(|u| u.as_str()).find(|u| u.starts_with("https://")))
            else {
                continue;
            };

            let target = server_dir.join(rel_str);
            if let Some(parent) = target.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(resp) = http.get(url).send().await {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        if fs::write(&target, &bytes).is_ok() {
                            downloaded += 1;
                        }
                    }
                }
            }
        }
    }

    let summary = format!(
        "Modpack '{pack_name}' importado ({mc_version} · {engine:?}): {downloaded} archivos de servidor descargados y {overrides_count} overrides copiados."
    );
    Ok((mc_version, engine, summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnoses_port_bind_and_watchdog_crashes() {
        let rep = analyze_server_crash(
            &["[12:00:00 WARN]: **** FAILED TO BIND TO PORT!".into()],
            1,
        );
        assert!(rep.title.contains("Puerto"));

        let rep2 = analyze_server_crash(
            &["[12:00:00 ERROR]: A single server tick took 60.02 seconds".into()],
            1,
        );
        assert!(rep2.title.contains("Watchdog"));
    }

    #[test]
    fn manages_offline_whitelist_and_ops_json() {
        let tmp = std::env::temp_dir().join("amora-server-admin-test");
        let _ = fs::remove_dir_all(&tmp);
        let lists = modify_access_list(&tmp, "whitelist", "add", "SteveAdmin", None).unwrap();
        assert_eq!(lists.whitelist.len(), 1);
        assert_eq!(lists.whitelist[0].name, "SteveAdmin");

        let lists2 = modify_access_list(&tmp, "ops", "add", "SteveAdmin", None).unwrap();
        assert_eq!(lists2.ops.len(), 1);

        let lists3 = modify_access_list(&tmp, "whitelist", "remove", "SteveAdmin", None).unwrap();
        assert!(lists3.whitelist.is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn validates_discord_webhook_and_config_allowlist() {
        assert!(validate_discord_webhook("https://discord.com/api/webhooks/123/abc").is_ok());
        assert!(validate_discord_webhook("http://evil.com/hook").is_err());

        let tmp = std::env::temp_dir().join("amora-server-cfg-test");
        let _ = fs::remove_dir_all(&tmp);
        save_config_file(&tmp, "bukkit.yml", "settings:\n  allow-end: true\n").unwrap();
        assert!(read_config_file(&tmp, "bukkit.yml").unwrap().contains("allow-end: true"));
        assert!(read_config_file(&tmp, "../secret.txt").is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
