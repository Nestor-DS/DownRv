use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use anyhow::{anyhow, bail, Context, Result};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, BufReader};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use crate::config::AppConfig;
use crate::downloader::binaries::hidden_tokio_command;
use crate::downloader::cleanup::cleanup_task_artifacts;
use crate::downloader::formats::{parse_ytdlp_json, FormatSelection, MediaMetadata};
use crate::downloader::progress::{parse_ytdlp_line, DownloadProgress, ParsedYtDlpLine};
use crate::downloader::validation::{build_download_args, build_probe_args};
#[derive(Debug, Clone)]
pub enum RunnerUpdate {
    Progress(DownloadProgress),
    Merging,
    DestinationDetected(PathBuf),
}
#[derive(Debug, Clone)]
pub enum RunOutcome {
    Completed { final_path: Option<PathBuf> },
    Paused { tracked_paths: Vec<PathBuf> },
    Cancelled,
}
pub(crate) async fn read_lossy_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<Option<String>> {
    buf.clear();
    let bytes_read = reader.read_until(b'\n', buf).await?;
    if bytes_read == 0 {
        return Ok(None);
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    let decoded = match std::str::from_utf8(buf) {
        Ok(valid) => valid.to_string(),
        Err(_) => {
            buf.iter().map(|&b| char::from(b)).collect()
        }
    };
    Ok(Some(decoded))
}
pub async fn probe_metadata(
    yt_dlp_path: &Path,
    raw_url: &str,
    timeout_secs: u64,
) -> Result<MediaMetadata> {
    if !yt_dlp_path.is_file() {
        bail!(
            "No se encontró yt-dlp.exe en {:?}. Configura o instala los motores primero.",
            yt_dlp_path
        );
    }
    let args = build_probe_args(raw_url)?;
    let mut cmd = hidden_tokio_command(yt_dlp_path);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let effective_timeout = Duration::from_secs(timeout_secs.clamp(15, 120));
    info!("Analizando metadatos de URL: {}", raw_url);
    let output = tokio::time::timeout(effective_timeout, cmd.output())
        .await
        .map_err(|_| anyhow!("Tiempo de espera agotado al analizar la URL"))?
        .context("Fallo al lanzar el proceso yt-dlp para análisis")?;
    if !output.status.success() {
        let stderr_msg = String::from_utf8_lossy(&output.stderr);
        let concise_err = stderr_msg
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("Error desconocido de yt-dlp");
        bail!("yt-dlp no pudo analizar el recurso: {}", concise_err.trim());
    }
    let json_text = String::from_utf8_lossy(&output.stdout);
    parse_ytdlp_json(&json_text)
}

pub async fn probe_playlist(
    yt_dlp_path: &Path,
    raw_url: &str,
    timeout_secs: u64,
) -> Result<crate::downloader::formats::PlaylistMetadata> {
    if !yt_dlp_path.is_file() {
        bail!(
            "No se encontró yt-dlp.exe en {:?}. Configura o instala los motores primero.",
            yt_dlp_path
        );
    }
    let args = crate::downloader::validation::build_playlist_probe_args(raw_url)?;
    let mut cmd = hidden_tokio_command(yt_dlp_path);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let effective_timeout = Duration::from_secs(timeout_secs.clamp(15, 180));
    info!("Analizando playlist: {}", raw_url);
    let output = tokio::time::timeout(effective_timeout, cmd.output())
        .await
        .map_err(|_| anyhow!("Tiempo de espera agotado al analizar la playlist"))?
        .context("Fallo al lanzar el proceso yt-dlp para análisis de playlist")?;
    if !output.status.success() {
        let stderr_msg = String::from_utf8_lossy(&output.stderr);
        let concise_err = stderr_msg
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("Error desconocido de yt-dlp");
        bail!("yt-dlp no pudo analizar la playlist: {}", concise_err.trim());
    }
    let json_text = String::from_utf8_lossy(&output.stdout);
    crate::downloader::formats::parse_ytdlp_playlist_json(&json_text)
}
const MAX_403_ATTEMPTS: usize = 3;

pub async fn execute_download<F>(
    raw_url: &str,
    selection: &FormatSelection,
    config: &AppConfig,
    cancel_token: CancellationToken,
    pause_requested: Arc<AtomicBool>,
    mut on_update: F,
) -> Result<RunOutcome>
where
    F: FnMut(RunnerUpdate) + Send,
{
    if !config.yt_dlp_path.is_file() {
        bail!("No se encontró yt-dlp.exe en {:?}", config.yt_dlp_path);
    }
    if !config.ffmpeg_path.is_file() {
        bail!("No se encontró ffmpeg.exe en {:?}", config.ffmpeg_path);
    }
    let mut all_tracked_paths: Vec<PathBuf> = Vec::new();
    for attempt in 1..=MAX_403_ATTEMPTS {
        let args = build_download_args(raw_url, selection, config)?;
        let mut cmd = hidden_tokio_command(&config.yt_dlp_path);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .with_context(|| format!("No se pudo iniciar yt-dlp en {:?}", config.yt_dlp_path))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("No se pudo capturar stdout de yt-dlp"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow!("No se pudo capturar stderr de yt-dlp"))?;
        let stderr_collector = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            let mut raw_buf = Vec::with_capacity(512);
            let mut tail: Vec<String> = Vec::new();
            while let Ok(Some(line)) = read_lossy_line(&mut reader, &mut raw_buf).await {
                let trimmed = line.trim().to_string();
                if !trimmed.is_empty() {
                    if tail.len() >= 12 {
                        tail.remove(0);
                    }
                    tail.push(trimmed);
                }
            }
            tail
        });
        let mut stdout_reader = BufReader::new(stdout);
        let mut stdout_buf = Vec::with_capacity(512);
        let mut tracked_paths: Vec<PathBuf> = Vec::new();
        let mut final_path: Option<PathBuf> = None;
        let timeout_sleep = tokio::time::sleep(Duration::from_secs(config.download_timeout_secs));
        tokio::pin!(timeout_sleep);
        loop {
            tokio::select! {
                biased;
                _ = cancel_token.cancelled() => {
                    let is_pause = pause_requested.load(Ordering::SeqCst);
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    all_tracked_paths.extend(tracked_paths.iter().cloned());
                    if is_pause {
                        info!("Tarea pausada para {}. Se conservan archivos .part para reanudar.", raw_url);
                        return Ok(RunOutcome::Paused { tracked_paths: all_tracked_paths });
                    }
                    warn!("Cancelación solicitada para {}. Terminando proceso hijo yt-dlp...", raw_url);
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    let cleaned = cleanup_task_artifacts(&config.output_dir, &all_tracked_paths);
                    info!("Tarea cancelada. Artefactos parciales limpiados: {}", cleaned);
                    return Ok(RunOutcome::Cancelled);
                }
                _ = &mut timeout_sleep => {
                    warn!("Timeout excedido ({} s) descargando {}", config.download_timeout_secs, raw_url);
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    all_tracked_paths.extend(tracked_paths.iter().cloned());
                    let _ = cleanup_task_artifacts(&config.output_dir, &all_tracked_paths);
                    bail!(
                        "Se superó el tiempo máximo permitido de descarga ({} segundos)",
                        config.download_timeout_secs
                    );
                }
                line_res = read_lossy_line(&mut stdout_reader, &mut stdout_buf) => {
                    match line_res {
                        Ok(Some(line)) => {
                            match parse_ytdlp_line(&line) {
                                ParsedYtDlpLine::Progress(prog) => {
                                    on_update(RunnerUpdate::Progress(prog));
                                }
                                ParsedYtDlpLine::Destination(dest_str) => {
                                    let p = PathBuf::from(&dest_str);
                                    tracked_paths.push(p.clone());
                                    final_path = Some(p.clone());
                                    on_update(RunnerUpdate::DestinationDetected(p));
                                }
                                ParsedYtDlpLine::AlreadyDownloaded(existing_str) => {
                                    let p = PathBuf::from(&existing_str);
                                    final_path = Some(p.clone());
                                    on_update(RunnerUpdate::DestinationDetected(p));
                                }
                                ParsedYtDlpLine::Merging(info_str) => {
                                    if !info_str.starts_with('[') {
                                        let p = PathBuf::from(&info_str);
                                        tracked_paths.push(p.clone());
                                        final_path = Some(p.clone());
                                        on_update(RunnerUpdate::DestinationDetected(p));
                                    }
                                    on_update(RunnerUpdate::Merging);
                                }
                                ParsedYtDlpLine::Other(other) => {
                                    debug!("yt-dlp: {}", other);
                                }
                            }
                        }
                        Ok(None) => {
                            break;
                        }
                        Err(err) => {
                            let _ = child.kill().await;
                            bail!("Error leyendo flujo de progreso de yt-dlp: {}", err);
                        }
                    }
                }
            }
        }
        let status = child
            .wait()
            .await
            .context("Error esperando finalización del proceso yt-dlp")?;
        let stderr_tail = stderr_collector.await.unwrap_or_default();
        all_tracked_paths.extend(tracked_paths.iter().cloned());
        if !status.success() {
            let detail = stderr_tail
                .last()
                .cloned()
                .unwrap_or_else(|| format!("Código de salida {:?}", status.code()));
            if attempt < MAX_403_ATTEMPTS && is_retryable_403(&stderr_tail) {
                warn!(
                    "403 transitorio en {} (intento {}/{}); reextrayendo con proceso nuevo",
                    raw_url, attempt, MAX_403_ATTEMPTS
                );
                tokio::select! {
                    _ = cancel_token.cancelled() => {
                        if pause_requested.load(Ordering::SeqCst) {
                            return Ok(RunOutcome::Paused { tracked_paths: all_tracked_paths });
                        }
                        let _ = cleanup_task_artifacts(&config.output_dir, &all_tracked_paths);
                        return Ok(RunOutcome::Cancelled);
                    }
                    _ = tokio::time::sleep(Duration::from_secs(attempt as u64)) => {}
                }
                continue;
            }
            if config.auto_cleanup_part_files {
                let _ = cleanup_task_artifacts(&config.output_dir, &all_tracked_paths);
            }
            bail!("La descarga falló: {}", detail);
        }
        return Ok(RunOutcome::Completed { final_path });
    }
    unreachable!()
}
pub(crate) fn is_retryable_403(stderr_tail: &[String]) -> bool {
    let combined = stderr_tail.join("\n").to_ascii_lowercase();
    combined.contains("http error 403") || combined.contains("403 forbidden")
}
