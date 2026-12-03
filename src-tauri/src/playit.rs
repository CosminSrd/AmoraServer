use crate::downloads::download_file;
use crate::models::{ConsoleLogEvent, PlayitStatus};
use chrono::Local;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command as AsyncCommand};

const PLAYIT_RELEASES_API: &str =
    "https://api.github.com/repos/playit-cloud/playit-agent/releases/latest";

#[derive(Deserialize)]
struct GhRelease {
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub struct PlayitManager {
    pub status: Arc<Mutex<PlayitStatus>>,
    child: Arc<Mutex<Option<Child>>>,
}

impl PlayitManager {
    pub fn new(data_dir: &Path) -> Self {
        let installed = Self::binary_path(data_dir).exists();
        Self {
            status: Arc::new(Mutex::new(PlayitStatus {
                installed,
                ..PlayitStatus::default()
            })),
            child: Arc::new(Mutex::new(None)),
        }
    }

    pub fn binary_path(data_dir: &Path) -> PathBuf {
        let name = if cfg!(target_os = "windows") {
            "playit-agent.exe"
        } else {
            "playit-agent"
        };
        data_dir.join("tools").join(name)
    }

    pub fn get_status(&self, data_dir: &Path) -> PlayitStatus {
        let mut st = self.status.lock().map(|g| g.clone()).unwrap_or_default();
        st.installed = Self::binary_path(data_dir).exists();
        st
    }

    /// Downloads the official signed playit.gg binary for the current OS/architecture if missing.
    pub async fn ensure_installed(
        &self,
        client: &reqwest::Client,
        data_dir: &Path,
        app: &AppHandle,
    ) -> Result<PathBuf, String> {
        let bin = Self::binary_path(data_dir);
        if bin.exists() {
            return Ok(bin);
        }

        self.update_status(app, |s| {
            s.status_message = "Descargando agente oficial playit.gg...".to_string();
        });

        let release: GhRelease = client
            .get(PLAYIT_RELEASES_API)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| format!("Error consultando releases de playit.gg: {}", e))?
            .json()
            .await
            .map_err(|e| format!("JSON de playit.gg inválido: {}", e))?;

        let target_asset_name = if cfg!(target_os = "windows") {
            "playit-windows-x86_64-signed.exe"
        } else if cfg!(target_arch = "aarch64") {
            "playit-cli-linux-aarch64"
        } else {
            "playit-cli-linux-amd64"
        };

        let asset = release
            .assets
            .iter()
            .find(|a| a.name == target_asset_name)
            .or_else(|| {
                release.assets.iter().find(|a| {
                    if cfg!(target_os = "windows") {
                        a.name.contains("playit-windows-x86_64") && a.name.ends_with(".exe")
                    } else {
                        a.name.contains("playit-linux-amd64")
                    }
                })
            })
            .ok_or_else(|| "No se encontró binario compatible de playit.gg.".to_string())?;

        download_file(client, &asset.browser_download_url, &bin, None).await?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755));
        }

        self.update_status(app, |s| {
            s.installed = true;
            s.status_message = "Agente playit.gg instalado".to_string();
        });

        Ok(bin)
    }

    pub async fn start(
        &self,
        client: &reqwest::Client,
        data_dir: &Path,
        app: AppHandle,
    ) -> Result<PlayitStatus, String> {
        if self.status.lock().map(|s| s.running).unwrap_or(false) {
            return Ok(self.get_status(data_dir));
        }

        let bin = self.ensure_installed(client, data_dir, &app).await?;
        let secret_path = data_dir.join("tools").join("playit.toml");

        #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
        let mut std_cmd = std::process::Command::new(&bin);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            std_cmd.creation_flags(0x08000000);
        }

        let mut cmd = AsyncCommand::from(std_cmd);
        cmd.arg("--stdout")
            .arg("--secret_path")
            .arg(&secret_path)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let mut spawned = cmd
            .spawn()
            .map_err(|e| format!("Error iniciando playit.gg: {}", e))?;

        let stdout = spawned.stdout.take();
        let stderr = spawned.stderr.take();

        if let Ok(mut slot) = self.child.lock() {
            *slot = Some(spawned);
        }

        self.update_status(&app, |s| {
            s.installed = true;
            s.running = true;
            s.status_message = "Conectando túnel playit.gg...".to_string();
        });

        if let Some(out) = stdout {
            let st_arc = Arc::clone(&self.status);
            let app_out = app.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    parse_playit_line(&line, &st_arc, &app_out);
                }
            });
        }

        if let Some(err) = stderr {
            let st_arc = Arc::clone(&self.status);
            let app_err = app.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    parse_playit_line(&line, &st_arc, &app_err);
                }
            });
        }

        Ok(self.get_status(data_dir))
    }

    pub async fn stop(&self, app: &AppHandle) -> PlayitStatus {
        let maybe_child = self.child.lock().ok().and_then(|mut slot| slot.take());
        if let Some(mut c) = maybe_child {
            let _ = c.kill().await;
        }
        self.update_status(app, |s| {
            s.running = false;
            s.status_message = "Túnel playit.gg detenido".to_string();
        });
        self.status.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn update_status<F: FnOnce(&mut PlayitStatus)>(&self, app: &AppHandle, f: F) {
        if let Ok(mut guard) = self.status.lock() {
            f(&mut guard);
            let _ = app.emit("amora-server://playit", guard.clone());
        }
    }
}

/// Extracts `https://playit.gg/claim/...` URLs and public tunnel addresses (`*.gl.joinmc.link` / `*.playit.gg`)
/// from playit.gg's live stdout stream.
pub fn extract_playit_tokens(line: &str) -> (Option<String>, Option<String>) {
    let mut claim = None;
    let mut addr = None;

    for raw_word in line.split_whitespace() {
        let word = raw_word.trim_matches(|c: char| c == '"' || c == '\'' || c == ',' || c == ')' || c == '(');
        if word.starts_with("https://playit.gg/claim/") {
            claim = Some(word.to_string());
        } else if (word.contains(".gl.joinmc.link")
            || word.contains(".gl.at.ply.gg")
            || word.contains(".ply.gg:")
            || word.contains(".playit.gg:"))
            && !word.starts_with("http")
        {
            addr = Some(word.to_string());
        }
    }

    (claim, addr)
}

fn parse_playit_line(line: &str, status_arc: &Arc<Mutex<PlayitStatus>>, app: &AppHandle) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }

    let _ = app.emit(
        "amora-server://log",
        ConsoleLogEvent {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level: "PLAYIT".to_string(),
            source: "playit.gg".to_string(),
            message: trimmed.to_string(),
        },
    );

    let (claim, addr) = extract_playit_tokens(trimmed);
    let mut changed = false;
    if let Ok(mut st) = status_arc.lock() {
        if let Some(c) = claim {
            st.claim_url = Some(c);
            st.status_message = "Abre el enlace de vinculación para activar tu túnel gratis".to_string();
            changed = true;
        }
        if let Some(a) = addr {
            st.tunnel_address = Some(a);
            st.claim_url = None;
            st.status_message = "Túnel público activo y listo para amigos".to_string();
            changed = true;
        }
        if trimmed.to_lowercase().contains("tunnel running") && st.tunnel_address.is_none() {
            st.status_message = "Túnel conectado (revisa tu panel playit.gg si no creaste el túnel Minecraft)".to_string();
            changed = true;
        }
        if changed {
            let _ = app.emit("amora-server://playit", st.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_playit_claim_url_and_joinmc_address() {
        let (c, a) = extract_playit_tokens("Visit link to setup https://playit.gg/claim/abc123def");
        assert_eq!(c.as_deref(), Some("https://playit.gg/claim/abc123def"));
        assert!(a.is_none());

        let (c2, a2) = extract_playit_tokens("minecraft-java => cool-dragon.gl.joinmc.link -> 127.0.0.1:25565");
        assert!(c2.is_none());
        assert_eq!(a2.as_deref(), Some("cool-dragon.gl.joinmc.link"));
    }
}
