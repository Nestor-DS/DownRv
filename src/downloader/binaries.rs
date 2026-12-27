use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;
use anyhow::{anyhow, bail, Context, Result};
use regex::Regex;
use sha2::{Digest, Sha256};

fn sha256_line_re(target_filename: &str) -> Result<Regex> {
    let escaped = regex::escape(target_filename);
    let pattern = format!(r"(?m)^([a-fA-F0-9]{{64}})\s+\*?{}\s*$", escaped);
    Regex::new(&pattern).context("Error compilando regex de manifiesto SHA-256")
}
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::UnboundedSender;
use tracing::{info, warn};
const YTDLP_BIN_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const YTDLP_SUMS_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
const FFMPEG_ZIP_NAME: &str = "ffmpeg-master-latest-win64-gpl.zip";
const FFMPEG_ZIP_URL: &str =
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
const FFMPEG_SUMS_URL: &str =
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/checksums.sha256";
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[derive(Debug, Clone)]
pub struct BinaryInstallUpdate {
    pub fraction: f32,
    pub stage_label: String,
}
#[derive(Debug, Clone, Default)]
pub struct BinariesStatus {
    pub yt_dlp_ok: bool,
    pub yt_dlp_version: Option<String>,
    pub yt_dlp_path: PathBuf,
    pub ffmpeg_ok: bool,
    pub ffmpeg_version: Option<String>,
    pub ffmpeg_path: PathBuf,
}
impl BinariesStatus {
    pub fn all_ready(&self) -> bool {
        self.yt_dlp_ok && self.ffmpeg_ok
    }
}
pub fn hidden_tokio_command(program: &Path) -> tokio::process::Command {
    let mut std_cmd = std::process::Command::new(program);
    std_cmd
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std_cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut cmd = tokio::process::Command::from(std_cmd);
    cmd.kill_on_drop(true);
    cmd
}
pub async fn probe_binary_version(binary_path: &Path, version_flag: &str) -> Option<String> {
    if !binary_path.is_file() {
        return None;
    }
    let mut cmd = hidden_tokio_command(binary_path);
    cmd.arg(version_flag)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let output = match tokio::time::timeout(Duration::from_secs(10), cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => out,
        Ok(Ok(out)) => {
            warn!(
                "El binario {:?} devolvió código de salida no exitoso: {:?}",
                binary_path,
                out.status.code()
            );
            return None;
        }
        Ok(Err(err)) => {
            warn!("Error al ejecutar {:?}: {}", binary_path, err);
            return None;
        }
        Err(_) => {
            warn!("Timeout al consultar versión de {:?}", binary_path);
            return None;
        }
    };
    let stdout_text = String::from_utf8_lossy(&output.stdout);
    let first_line = stdout_text.lines().next().unwrap_or("").trim().to_string();
    if first_line.is_empty() {
        None
    } else {
        Some(first_line)
    }
}
pub async fn check_binaries(yt_dlp_path: &Path, ffmpeg_path: &Path) -> BinariesStatus {
    let (yt_ver, ff_ver) = tokio::join!(
        probe_binary_version(yt_dlp_path, "--version"),
        probe_binary_version(ffmpeg_path, "-version")
    );
    BinariesStatus {
        yt_dlp_ok: yt_ver.is_some(),
        yt_dlp_version: yt_ver,
        yt_dlp_path: yt_dlp_path.to_path_buf(),
        ffmpeg_ok: ff_ver.is_some(),
        ffmpeg_version: ff_ver,
        ffmpeg_path: ffmpeg_path.to_path_buf(),
    }
}
pub fn parse_sha256_from_manifest(manifest_text: &str, target_filename: &str) -> Result<String> {
    let re = sha256_line_re(target_filename)?;
    if let Some(caps) = re.captures(manifest_text) {
        if let Some(m) = caps.get(1) {
            return Ok(m.as_str().to_ascii_lowercase());
        }
    }
    bail!(
        "No se encontró un hash SHA-256 válido para '{}' en el manifiesto oficial",
        target_filename
    )
}
#[allow(clippy::too_many_arguments)]
async fn download_and_verify_sha256(
    client: &reqwest::Client,
    url: &str,
    dest_path: &Path,
    expected_sha256: &str,
    progress_tx: Option<&UnboundedSender<BinaryInstallUpdate>>,
    label: &str,
    seg_start: f32,
    seg_span: f32,
) -> Result<()> {
    let expected = expected_sha256.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("Hash SHA-256 esperado inválido: {}", expected_sha256);
    }
    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("No se pudo crear la carpeta {:?}", parent))?;
    }
    let tmp_path = dest_path.with_extension("download_tmp");
    let mut response = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("Error conectando con {}", url))?
        .error_for_status()
        .with_context(|| format!("Respuesta HTTP de error desde {}", url))?;
    let total_bytes = response.content_length();
    let mut downloaded: u64 = 0;
    let mut last_reported_bytes: u64 = 0;
    let mut hasher = Sha256::new();
    let mut file = tokio::fs::File::create(&tmp_path)
        .await
        .with_context(|| format!("No se pudo crear archivo temporal {:?}", tmp_path))?;
    while let Some(chunk) = response
        .chunk()
        .await
        .with_context(|| format!("Error leyendo stream de {}", label))?
    {
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .context("Error escribiendo bloque en disco")?;
        downloaded += chunk.len() as u64;
        let should_report = downloaded - last_reported_bytes >= 131_072
            || total_bytes.map(|t| downloaded >= t).unwrap_or(false);
        if should_report {
            last_reported_bytes = downloaded;
            if let Some(tx) = progress_tx {
                let (dl_ratio, stage_label) = match total_bytes {
                    Some(total) if total > 0 => {
                        let ratio = (downloaded as f32 / total as f32).clamp(0.0, 1.0);
                        (
                            ratio,
                            format!(
                                "Descargando {}... {:.0}% ({:.1} MB)",
                                label,
                                ratio * 100.0,
                                downloaded as f64 / 1_048_576.0
                            ),
                        )
                    }
                    _ => (
                        0.5,
                        format!(
                            "Descargando {}... ({:.1} MB)",
                            label,
                            downloaded as f64 / 1_048_576.0
                        ),
                    ),
                };
                let fraction = (seg_start + seg_span * (0.08 + 0.80 * dl_ratio)).clamp(0.0, 0.98);
                let _ = tx.send(BinaryInstallUpdate {
                    fraction,
                    stage_label,
                });
            }
        }
    }
    file.flush().await?;
    drop(file);
    if let Some(tx) = progress_tx {
        let _ = tx.send(BinaryInstallUpdate {
            fraction: (seg_start + seg_span * 0.92).clamp(0.0, 0.99),
            stage_label: format!("Verificando integridad de {} (SHA-256)...", label),
        });
    }
    let actual_sha256 = hex::encode(hasher.finalize());
    if actual_sha256 != expected {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        bail!(
            "La verificación de integridad (SHA-256) no coincidió para {}.",
            label
        );
    }
    info!("SHA-256 verificado para {}: {}", label, actual_sha256);
    if dest_path.exists() {
        let _ = tokio::fs::remove_file(dest_path).await;
    }
    tokio::fs::rename(&tmp_path, dest_path)
        .await
        .with_context(|| format!("No se pudo mover {:?} a {:?}", tmp_path, dest_path))?;
    Ok(())
}
fn extract_ffmpeg_binaries_sync(zip_path: &Path, target_dir: &Path) -> Result<()> {
    let file = File::open(zip_path)
        .with_context(|| format!("No se pudo abrir ZIP verificado {:?}", zip_path))?;
    let mut archive = zip::ZipArchive::new(file).context("Formato ZIP inválido para FFmpeg")?;
    fs::create_dir_all(target_dir)?;
    let mut found_ffmpeg = false;
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx)?;
        if entry.is_dir() {
            continue;
        }
        let Some(safe_rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let Some(file_name) = safe_rel_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if file_name.eq_ignore_ascii_case("ffmpeg.exe")
            || file_name.eq_ignore_ascii_case("ffprobe.exe")
        {
            let out_path = target_dir.join(file_name.to_ascii_lowercase());
            let mut out_file = File::create(&out_path)
                .with_context(|| format!("No se pudo crear {:?}", out_path))?;
            io::copy(&mut entry, &mut out_file)?;
            if file_name.eq_ignore_ascii_case("ffmpeg.exe") {
                found_ffmpeg = true;
            }
        }
    }
    if !found_ffmpeg {
        bail!("El paquete ZIP oficial de FFmpeg no contenía 'ffmpeg.exe'");
    }
    Ok(())
}
pub async fn install_missing_binaries(
    install_dir: &Path,
    install_ytdlp: bool,
    install_ffmpeg: bool,
    progress_tx: Option<UnboundedSender<BinaryInstallUpdate>>,
) -> Result<(PathBuf, PathBuf)> {
    tokio::fs::create_dir_all(install_dir)
        .await
        .with_context(|| format!("No se pudo crear directorio de binarios {:?}", install_dir))?;
    let client = reqwest::Client::builder()
        .user_agent(concat!("downRv/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .build()
        .context("No se pudo inicializar cliente HTTPS")?;
    let ytdlp_dest = install_dir.join("yt-dlp.exe");
    let ffmpeg_dest = install_dir.join("ffmpeg.exe");
    let total_steps = ((install_ytdlp as usize) + (install_ffmpeg as usize)).max(1) as f32;
    let mut current_step = 0.0_f32;
    if install_ytdlp {
        let seg_start = current_step / total_steps;
        let seg_span = 1.0 / total_steps;
        if let Some(tx) = &progress_tx {
            let _ = tx.send(BinaryInstallUpdate {
                fraction: seg_start + 0.03 * seg_span,
                stage_label: "Preparando descarga oficial de yt-dlp...".to_string(),
            });
        }
        let sums_text = client
            .get(YTDLP_SUMS_URL)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await
            .context("No se pudo obtener la suma de verificación oficial de yt-dlp")?;
        let expected_hash = parse_sha256_from_manifest(&sums_text, "yt-dlp.exe")?;
        download_and_verify_sha256(
            &client,
            YTDLP_BIN_URL,
            &ytdlp_dest,
            &expected_hash,
            progress_tx.as_ref(),
            "motor yt-dlp",
            seg_start,
            seg_span,
        )
        .await?;
        current_step += 1.0;
    }
    if install_ffmpeg {
        let seg_start = current_step / total_steps;
        let seg_span = 1.0 / total_steps;
        if let Some(tx) = &progress_tx {
            let _ = tx.send(BinaryInstallUpdate {
                fraction: seg_start + 0.03 * seg_span,
                stage_label: "Preparando descarga oficial de FFmpeg...".to_string(),
            });
        }
        let sums_text = client
            .get(FFMPEG_SUMS_URL)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await
            .context("No se pudo obtener la suma de verificación oficial de FFmpeg")?;
        let expected_hash = parse_sha256_from_manifest(&sums_text, FFMPEG_ZIP_NAME)?;
        let zip_dest = install_dir.join("ffmpeg_verified_bundle.zip");
        download_and_verify_sha256(
            &client,
            FFMPEG_ZIP_URL,
            &zip_dest,
            &expected_hash,
            progress_tx.as_ref(),
            "procesador FFmpeg",
            seg_start,
            seg_span,
        )
        .await?;
        if let Some(tx) = &progress_tx {
            let _ = tx.send(BinaryInstallUpdate {
                fraction: 0.97,
                stage_label: "Finalizando instalación de componentes...".to_string(),
            });
        }
        let zip_clone = zip_dest.clone();
        let dir_clone = install_dir.to_path_buf();
        tokio::task::spawn_blocking(move || extract_ffmpeg_binaries_sync(&zip_clone, &dir_clone))
            .await
            .map_err(|e| anyhow!("Fallo preparando archivos de FFmpeg: {}", e))??;
        let _ = tokio::fs::remove_file(&zip_dest).await;
    }
    if let Some(tx) = &progress_tx {
        let _ = tx.send(BinaryInstallUpdate {
            fraction: 1.0,
            stage_label: "Listo".to_string(),
        });
    }
    Ok((ytdlp_dest, ffmpeg_dest))
}
fn is_managed_binary_path(path: &Path) -> bool {
    let norm = crate::config::strip_extended_win_prefix(path)
        .to_string_lossy()
        .to_ascii_lowercase();
    let local_root = crate::config::strip_extended_win_prefix(
        &crate::config::AppConfig::local_data_root_dir(),
    )
    .to_string_lossy()
    .to_ascii_lowercase();
    if !local_root.is_empty() && norm.starts_with(&local_root) {
        return true;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let portable_res =
                crate::config::strip_extended_win_prefix(&exe_dir.join("resources"))
                    .to_string_lossy()
                    .to_ascii_lowercase();
            if !portable_res.is_empty() && norm.starts_with(&portable_res) {
                return true;
            }
        }
    }
    false
}
pub async fn remove_managed_binaries(
    config: &mut crate::config::AppConfig,
    remove_ytdlp: bool,
    remove_ffmpeg: bool,
) -> Result<usize> {
    let managed_bin = crate::config::AppConfig::managed_local_bin_dir();
    let mut removed_files = 0usize;
    if remove_ytdlp {
        let mut candidates = vec![managed_bin.join("yt-dlp.exe")];
        if is_managed_binary_path(&config.yt_dlp_path)
            && !candidates.contains(&config.yt_dlp_path)
        {
            candidates.push(config.yt_dlp_path.clone());
        }
        for file in candidates {
            if file.is_file() {
                tokio::fs::remove_file(&file)
                    .await
                    .with_context(|| format!("No se pudo eliminar {:?}", file))?;
                info!("Binario eliminado: {:?}", file);
                removed_files += 1;
            }
        }
        config.yt_dlp_path = managed_bin.join("yt-dlp.exe");
    }
    if remove_ffmpeg {
        let mut candidates = vec![
            managed_bin.join("ffmpeg.exe"),
            managed_bin.join("ffprobe.exe"),
        ];
        if is_managed_binary_path(&config.ffmpeg_path)
            && !candidates.contains(&config.ffmpeg_path)
        {
            candidates.push(config.ffmpeg_path.clone());
            if let Some(parent) = config.ffmpeg_path.parent() {
                candidates.push(parent.join("ffprobe.exe"));
            }
        }
        for file in candidates {
            if file.is_file() {
                tokio::fs::remove_file(&file)
                    .await
                    .with_context(|| format!("No se pudo eliminar {:?}", file))?;
                info!("Binario eliminado: {:?}", file);
                removed_files += 1;
            }
        }
        config.ffmpeg_path = managed_bin.join("ffmpeg.exe");
    }
    config.save()?;
    Ok(removed_files)
}
