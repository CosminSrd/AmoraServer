use crate::models::{ModrinthAddon, ServerEngine};
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

pub fn required_java_for_mc(mc_version: &str) -> u32 {
    let clean = mc_version.split('-').next().unwrap_or(mc_version);
    let parts: Vec<u32> = clean
        .split('.')
        .filter_map(|s| s.parse::<u32>().ok())
        .collect();
    match parts.as_slice() {
        [major, ..] if *major >= 26 => 25,
        [major, ..] if *major >= 21 => 21,
        [1, minor, patch] if *minor > 20 || (*minor == 20 && *patch >= 5) => 21,
        [1, minor] if *minor >= 21 => 21,
        [1, minor, ..] if *minor >= 17 => 17,
        [1, ..] => 8,
        _ => 21,
    }
}

pub async fn download_file(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha256: Option<&str>,
) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Error creando carpeta {:?}: {}", parent, e))?;
    }

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Error descargando {}: {}", url, e))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} al descargar {}", resp.status(), url));
    }

    let tmp = dest.with_extension("amora.part");
    let mut file = tokio::fs::File::create(&tmp)
        .await
        .map_err(|e| format!("No se pudo escribir {:?}: {}", tmp, e))?;

    let mut hasher = Sha256::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("Corte de red: {}", e))?;
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Error escribiendo archivo: {}", e))?;
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);

    if let Some(expected) = expected_sha256.filter(|s| !s.is_empty()) {
        let actual = format!("{:x}", hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(format!("SHA-256 inválido para {:?}", dest));
        }
    }

    tokio::fs::rename(&tmp, dest)
        .await
        .map_err(|e| format!("Error finalizando {:?}: {}", dest, e))
}

#[derive(Deserialize)]
struct PaperBuildsResp {
    builds: Vec<PaperBuild>,
}

#[derive(Deserialize)]
struct PaperBuild {
    build: u32,
    downloads: PaperDownloads,
}

#[derive(Deserialize)]
struct PaperDownloads {
    application: PaperAppFile,
}

#[derive(Deserialize)]
struct PaperAppFile {
    name: String,
    sha256: String,
}

#[derive(Deserialize)]
struct FabricLoaderItem {
    loader: FabricVer,
}

#[derive(Deserialize)]
struct FabricInstallerItem {
    version: String,
    stable: bool,
}

#[derive(Deserialize)]
struct FabricVer {
    version: String,
    stable: bool,
}

#[derive(Deserialize)]
struct MojangManifest {
    versions: Vec<MojangVerEntry>,
}

#[derive(Deserialize)]
struct MojangVerEntry {
    id: String,
    url: String,
}

#[derive(Deserialize)]
struct MojangVersionMeta {
    downloads: MojangServerDownloads,
}

#[derive(Deserialize)]
struct MojangServerDownloads {
    server: Option<MojangServerJar>,
}

#[derive(Deserialize)]
struct MojangServerJar {
    url: String,
}

pub enum ServerLaunchTarget {
    Jar(PathBuf),
    ArgsFile(PathBuf),
}

#[derive(Deserialize)]
struct NeoForgeVersionsResp {
    versions: Vec<String>,
}

#[derive(Deserialize)]
struct ForgePromotionsResp {
    promos: std::collections::HashMap<String, String>,
}

fn find_args_file(root: &Path) -> Option<PathBuf> {
    let target_name = if cfg!(target_os = "windows") {
        "win_args.txt"
    } else {
        "unix_args.txt"
    };
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().and_then(|s| s.to_str()) == Some(target_name) {
                return Some(p);
            }
        }
    }
    None
}

async fn run_installer_jar(java_bin: &str, server_dir: &Path, installer_jar: &Path) -> Result<(), String> {
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut std_cmd = std::process::Command::new(java_bin);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std_cmd.creation_flags(0x08000000);
    }
    let output = tokio::process::Command::from(std_cmd)
        .arg("-jar")
        .arg(installer_jar)
        .arg("--installServer")
        .current_dir(server_dir)
        .output()
        .await
        .map_err(|e| format!("Error ejecutando instalador: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "El instalador falló ({}): {}",
            output.status,
            stderr.lines().last().unwrap_or("revisa la consola")
        ));
    }
    Ok(())
}

/// Ensures `server.jar` or Forge/NeoForge `@args_file` exists inside `server_dir`.
pub async fn ensure_server_jar(
    client: &reqwest::Client,
    server_dir: &Path,
    engine: &ServerEngine,
    mc_version: &str,
    java_bin: &str,
) -> Result<ServerLaunchTarget, String> {
    let jar_path = server_dir.join("server.jar");
    if matches!(
        engine,
        ServerEngine::Paper | ServerEngine::Purpur | ServerEngine::Fabric | ServerEngine::Vanilla
    ) && jar_path.exists()
        && std::fs::metadata(&jar_path).is_ok_and(|m| m.len() > 100_000)
    {
        return Ok(ServerLaunchTarget::Jar(jar_path));
    }

    match engine {
        ServerEngine::Paper => {
            let url = format!(
                "https://api.papermc.io/v2/projects/paper/versions/{}/builds",
                mc_version
            );
            let resp: PaperBuildsResp = client
                .get(&url)
                .send()
                .await
                .map_err(|e| format!("Error consultando PaperMC: {}", e))?
                .json()
                .await
                .map_err(|_| format!("PaperMC no tiene compilación para Minecraft {}.", mc_version))?;
            let latest = resp
                .builds
                .last()
                .ok_or_else(|| format!("Sin builds de PaperMC para {}.", mc_version))?;
            let dl_url = format!(
                "https://api.papermc.io/v2/projects/paper/versions/{}/builds/{}/downloads/{}",
                mc_version, latest.build, latest.downloads.application.name
            );
            download_file(client, &dl_url, &jar_path, Some(&latest.downloads.application.sha256))
                .await?;
        }
        ServerEngine::Purpur => {
            let dl_url = format!(
                "https://api.purpurmc.org/v2/purpur/{}/latest/download",
                mc_version
            );
            download_file(client, &dl_url, &jar_path, None).await?;
        }
        ServerEngine::Fabric => {
            let loaders: Vec<FabricLoaderItem> = client
                .get(format!("https://meta.fabricmc.net/v2/versions/loader/{}", mc_version))
                .send()
                .await
                .map_err(|e| format!("Error consultando Fabric Meta: {}", e))?
                .json()
                .await
                .map_err(|_| format!("Fabric no soporta el servidor {}.", mc_version))?;
            let loader_ver = loaders
                .iter()
                .find(|l| l.loader.stable)
                .or_else(|| loaders.first())
                .map(|l| l.loader.version.clone())
                .ok_or_else(|| format!("Sin Fabric Loader para {}.", mc_version))?;

            let installers: Vec<FabricInstallerItem> = client
                .get("https://meta.fabricmc.net/v2/versions/installer")
                .send()
                .await
                .map_err(|e| format!("Error consultando Fabric Installer: {}", e))?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            let inst_ver = installers
                .iter()
                .find(|i| i.stable)
                .or_else(|| installers.first())
                .map(|i| i.version.clone())
                .unwrap_or_else(|| "1.0.1".to_string());

            let dl_url = format!(
                "https://meta.fabricmc.net/v2/versions/loader/{}/{}/{}/server/jar",
                mc_version, loader_ver, inst_ver
            );
            download_file(client, &dl_url, &jar_path, None).await?;
            return Ok(ServerLaunchTarget::Jar(jar_path));
        }
        ServerEngine::NeoForge => {
            let neo_libs = server_dir
                .join("libraries")
                .join("net")
                .join("neoforged")
                .join("neoforge");
            if let Some(existing_args) = find_args_file(&neo_libs) {
                return Ok(ServerLaunchTarget::ArgsFile(existing_args));
            }
            let resp: NeoForgeVersionsResp = client
                .get("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge")
                .send()
                .await
                .map_err(|e| format!("Error consultando NeoForge: {e}"))?
                .json()
                .await
                .map_err(|e| e.to_string())?;

            let parts: Vec<&str> = mc_version.split('.').collect();
            let prefix = if parts.len() >= 3 && parts[0] == "1" {
                format!("{}.{}.", parts[1], parts[2])
            } else if parts.len() == 2 && parts[0] == "1" {
                format!("{}.0.", parts[1])
            } else {
                format!("{mc_version}.")
            };

            let neo_ver = resp
                .versions
                .into_iter()
                .rev()
                .find(|v| v.starts_with(&prefix) && !v.contains("beta"))
                .ok_or_else(|| {
                    format!("No se encontró NeoForge estable para Minecraft {mc_version}.")
                })?;

            let installer_url = format!(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/{neo_ver}/neoforge-{neo_ver}-installer.jar"
            );
            let installer_path = server_dir.join(format!("neoforge-{neo_ver}-installer.jar"));
            download_file(client, &installer_url, &installer_path, None).await?;
            run_installer_jar(java_bin, server_dir, &installer_path).await?;
            let _ = std::fs::remove_file(&installer_path);

            let args_file = find_args_file(&neo_libs).ok_or_else(|| {
                "NeoForge se instaló pero no generó win_args.txt/unix_args.txt.".to_string()
            })?;
            return Ok(ServerLaunchTarget::ArgsFile(args_file));
        }
        ServerEngine::Forge => {
            let forge_libs = server_dir
                .join("libraries")
                .join("net")
                .join("minecraftforge")
                .join("forge");
            if let Some(existing_args) = find_args_file(&forge_libs) {
                return Ok(ServerLaunchTarget::ArgsFile(existing_args));
            }
            let promos: ForgePromotionsResp = client
                .get("https://files.minecraftforge.net/net/minecraftforge/promotions_slim.json")
                .send()
                .await
                .map_err(|e| format!("Error consultando Forge: {e}"))?
                .json()
                .await
                .map_err(|e| e.to_string())?;

            let forge_ver = promos
                .promos
                .get(&format!("{mc_version}-recommended"))
                .or_else(|| promos.promos.get(&format!("{mc_version}-latest")))
                .cloned()
                .ok_or_else(|| {
                    format!("Forge no tiene compilación disponible para Minecraft {mc_version}.")
                })?;

            let full_ver = format!("{mc_version}-{forge_ver}");
            let installer_url = format!(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/{full_ver}/forge-{full_ver}-installer.jar"
            );
            let installer_path = server_dir.join(format!("forge-{full_ver}-installer.jar"));
            download_file(client, &installer_url, &installer_path, None).await?;
            run_installer_jar(java_bin, server_dir, &installer_path).await?;
            let _ = std::fs::remove_file(&installer_path);

            if let Some(args_file) = find_args_file(&forge_libs) {
                return Ok(ServerLaunchTarget::ArgsFile(args_file));
            }
            let legacy_jar = server_dir.join(format!("forge-{full_ver}.jar"));
            if legacy_jar.exists() {
                return Ok(ServerLaunchTarget::Jar(legacy_jar));
            }
            return Err("Forge se instaló pero no se encontró el archivo de arranque.".into());
        }
        ServerEngine::Vanilla => {
            let manifest: MojangManifest = client
                .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
                .send()
                .await
                .map_err(|e| format!("Error consultando Mojang: {}", e))?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            let entry = manifest
                .versions
                .into_iter()
                .find(|v| v.id == mc_version)
                .ok_or_else(|| format!("Versión {} no encontrada en Mojang.", mc_version))?;
            let meta: MojangVersionMeta = client
                .get(&entry.url)
                .send()
                .await
                .map_err(|e| e.to_string())?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            let server_jar = meta
                .downloads
                .server
                .ok_or_else(|| format!("Mojang no ofrece server.jar oficial para {}.", mc_version))?;
            download_file(client, &server_jar.url, &jar_path, None).await?;
        }
    }

    Ok(ServerLaunchTarget::Jar(jar_path))
}

/// Finds a compatible system Java or auto-downloads a portable Eclipse Temurin JRE for the server.
pub async fn ensure_server_java(
    client: &reqwest::Client,
    data_dir: &Path,
    required_major: u32,
) -> Result<String, String> {
    let portable_root = data_dir.join("runtimes").join(format!("java-{}", required_major));
    if let Some(bin) = find_java_in_dir(&portable_root) {
        return Ok(bin.to_string_lossy().to_string());
    }

    // Probe PATH java first for exact major match
    let exe = if cfg!(target_os = "windows") { "java.exe" } else { "java" };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("-version");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if let Ok(out) = cmd.output() {
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        if text.contains(&format!("\"{}.", required_major))
            || (required_major == 8 && text.contains("\"1.8."))
        {
            return Ok(exe.to_string());
        }
    }

    // Download portable Eclipse Temurin JRE
    let os = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "mac",
        _ => "linux",
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "aarch64",
        _ => "x64",
    };
    let url = format!(
        "https://api.adoptium.net/v3/binary/latest/{}/ga/{}/{}/jre/hotspot/normal/eclipse",
        required_major, os, arch
    );
    let ext = if os == "windows" { "zip" } else { "tar.gz" };
    let archive_path = portable_root.join(format!("temurin.{}", ext));
    download_file(client, &url, &archive_path, None).await?;

    let root_clone = portable_root.clone();
    let arch_clone = archive_path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        if ext == "zip" {
            let f = File::open(&arch_clone).map_err(|e| e.to_string())?;
            let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
                let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                    continue;
                };
                let target = root_clone.join(rel);
                if entry.is_dir() {
                    let _ = std::fs::create_dir_all(&target);
                } else {
                    if let Some(p) = target.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    let mut out = File::create(&target).map_err(|e| e.to_string())?;
                    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                    let _ = out.flush();
                }
            }
        } else {
            let f = File::open(&arch_clone).map_err(|e| e.to_string())?;
            let mut tar = tar::Archive::new(GzDecoder::new(f));
            tar.unpack(&root_clone).map_err(|e| e.to_string())?;
        }
        let _ = std::fs::remove_file(&arch_clone);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;

    find_java_in_dir(&portable_root)
        .map(|p| p.to_string_lossy().to_string())
        .ok_or_else(|| "No se encontró el binario java tras descargar Temurin JRE.".to_string())
}

fn find_java_in_dir(root: &Path) -> Option<PathBuf> {
    let exe = if cfg!(target_os = "windows") { "java.exe" } else { "java" };
    if root.join("bin").join(exe).exists() {
        return Some(root.join("bin").join(exe));
    }
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let p = entry.path().join("bin").join(exe);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

#[derive(Deserialize)]
struct ModrinthSearchResp {
    hits: Vec<ModrinthHit>,
}

#[derive(Deserialize)]
struct ModrinthHit {
    project_id: String,
    slug: String,
    title: String,
    description: String,
    downloads: u64,
    icon_url: Option<String>,
    author: String,
}

#[derive(Deserialize)]
struct ModrinthVerResp {
    files: Vec<ModrinthFile>,
}

#[derive(Deserialize)]
struct ModrinthFile {
    url: String,
    filename: String,
    primary: bool,
}

pub async fn search_modrinth_addons(
    client: &reqwest::Client,
    query: &str,
    mc_version: &str,
    engine: &ServerEngine,
) -> Vec<ModrinthAddon> {
    let facets = format!(
        "[[\"project_type:{}\"],[\"versions:{}\"],[\"categories:{}\"]]",
        engine.modrinth_project_type(),
        mc_version,
        engine.modrinth_category()
    );

    if let Ok(resp) = client
        .get("https://api.modrinth.com/v2/search")
        .query(&[
            ("query", query.trim()),
            ("facets", facets.as_str()),
            ("index", "downloads"),
            ("limit", "16"),
        ])
        .send()
        .await
    {
        if let Ok(parsed) = resp.json::<ModrinthSearchResp>().await {
            return parsed
                .hits
                .into_iter()
                .map(|h| ModrinthAddon {
                    project_id: h.project_id,
                    slug: h.slug,
                    title: h.title,
                    description: h.description,
                    downloads: h.downloads,
                    icon_url: h.icon_url,
                    author: h.author,
                })
                .collect();
        }
    }

    Vec::new()
}

pub async fn install_modrinth_addon(
    client: &reqwest::Client,
    server_dir: &Path,
    mc_version: &str,
    engine: &ServerEngine,
    slug: &str,
) -> Result<String, String> {
    let Some(folder) = engine.addon_folder() else {
        return Err("Los servidores Vanilla no soportan plugins ni mods (usa Paper, Purpur o Fabric).".to_string());
    };
    let loaders = format!("[\"{}\"]", engine.modrinth_category());
    let versions = format!("[\"{}\"]", mc_version);

    let url = format!("https://api.modrinth.com/v2/project/{}/version", slug);
    let resp = client
        .get(&url)
        .query(&[("loaders", loaders.as_str()), ("game_versions", versions.as_str())])
        .send()
        .await
        .map_err(|e| format!("Error consultando Modrinth: {}", e))?;

    let list: Vec<ModrinthVerResp> = resp.json().await.map_err(|e| e.to_string())?;
    let best = list
        .into_iter()
        .next()
        .ok_or_else(|| format!("'{}' no tiene versión compatible para {} ({:?}).", slug, mc_version, engine))?;
    let file = best
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| best.files.first())
        .ok_or_else(|| "Sin archivos disponibles en Modrinth.".to_string())?;

    let dest = server_dir.join(folder).join(&file.filename);
    download_file(client, &file.url, &dest, None).await?;
    Ok(file.filename.clone())
}
