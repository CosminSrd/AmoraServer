use crate::models::ServerUpdateInfo;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/CosminSrd/AmoraServer/releases/latest";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub stage: String,
    pub percent: u8,
    pub active: bool,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

fn parse_semver(tag: &str) -> (u32, u32, u32) {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|s| s.split('-').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

pub async fn check_github_update(client: &reqwest::Client) -> Result<ServerUpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let resp = client
        .get(GITHUB_LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("No se pudo consultar GitHub Releases: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API devolvió HTTP {}", resp.status()));
    }

    let rel: GhRelease = resp
        .json()
        .await
        .map_err(|e| format!("Respuesta de release inválida: {e}"))?;

    let latest = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
    let portable = rel
        .assets
        .iter()
        .find(|a| a.name.to_lowercase().contains("portable") && a.name.ends_with(".exe"));
    let setup = rel
        .assets
        .iter()
        .find(|a| a.name.to_lowercase().contains("setup") && a.name.ends_with(".exe"));

    let strip_sha = |d: &Option<String>| {
        d.as_ref()
            .map(|s| s.trim_start_matches("sha256:").to_string())
    };

    Ok(ServerUpdateInfo {
        update_available: is_newer_version(&current, &latest),
        current_version: current,
        latest_version: latest,
        release_notes: rel.body.unwrap_or_default(),
        release_url: rel.html_url,
        portable_url: portable.map(|a| a.browser_download_url.clone()),
        portable_sha256: portable.and_then(|a| strip_sha(&a.digest)),
        setup_url: setup.map(|a| a.browser_download_url.clone()),
        setup_sha256: setup.and_then(|a| strip_sha(&a.digest)),
    })
}

fn emit_progress(app: &AppHandle, stage: &str, percent: u8, active: bool) {
    let _ = app.emit(
        "amora-server://update-progress",
        UpdateProgressEvent {
            stage: stage.to_string(),
            percent,
            active,
        },
    );
}

pub async fn apply_self_update(
    app: AppHandle,
    client: reqwest::Client,
    info: ServerUpdateInfo,
) -> Result<(), String> {
    if !cfg!(target_os = "windows") {
        return Err("La actualización automática de .exe solo está disponible en Windows.".into());
    }

    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = current_exe.to_string_lossy().to_lowercase();
    let is_installed = exe_str.contains("program files") || exe_str.contains("appdata\\local\\programs");

    let (url, expected_sha, is_setup) = if is_installed {
        (
            info.setup_url
                .or(info.portable_url)
                .ok_or("No se encontró instalador en la release.")?,
            info.setup_sha256.or(info.portable_sha256),
            true,
        )
    } else {
        (
            info.portable_url
                .or(info.setup_url)
                .ok_or("No se encontró binario portable en la release.")?,
            info.portable_sha256.or(info.setup_sha256),
            false,
        )
    };

    emit_progress(&app, "Descargando actualización de AmoraServer...", 10, true);

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Error descargando actualización: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Error HTTP {} descargando actualización.", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let tmp_path = std::env::temp_dir().join(format!(
        "AmoraServer-update-{}.exe",
        info.latest_version.replace('.', "_")
    ));

    let mut file = tokio::fs::File::create(&tmp_path)
        .await
        .map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let data = chunk.map_err(|e| e.to_string())?;
        hasher.update(&data);
        file.write_all(&data).await.map_err(|e| e.to_string())?;
        downloaded += data.len() as u64;
        if total > 0 {
            let pct = 10 + ((downloaded as f64 / total as f64) * 80.0) as u8;
            emit_progress(&app, "Descargando actualización...", pct.min(90), true);
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);

    emit_progress(&app, "Verificando SHA-256...", 94, true);
    let actual_sha = format!("{:x}", hasher.finalize());
    if let Some(exp) = expected_sha {
        if !actual_sha.eq_ignore_ascii_case(&exp) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err("Error de integridad SHA-256 en el archivo descargado.".into());
        }
    }

    emit_progress(&app, "Aplicando actualización y reiniciando...", 98, true);

    if is_setup {
        let _ = std::process::Command::new(&tmp_path).spawn();
    } else {
        let old_path = PathBuf::from(format!("{}.old", current_exe.to_string_lossy()));
        let _ = std::fs::remove_file(&old_path);
        std::fs::rename(&current_exe, &old_path)
            .map_err(|e| format!("No se pudo reemplazar el ejecutable actual: {e}"))?;
        std::fs::copy(&tmp_path, &current_exe)
            .map_err(|e| format!("No se pudo copiar la nueva versión: {e}"))?;
        let _ = std::fs::remove_file(&tmp_path);
        let _ = std::process::Command::new(&current_exe).spawn();
    }

    app.exit(0);
    Ok(())
}

pub fn cleanup_old_executable() {
    if let Ok(exe) = std::env::current_exe() {
        let old = PathBuf::from(format!("{}.old", exe.to_string_lossy()));
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }
}
