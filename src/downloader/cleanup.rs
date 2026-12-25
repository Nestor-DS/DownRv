use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use anyhow::Result;
use tracing::{debug, info, warn};
use crate::config::to_extended_win_path;
fn is_orphan_temp_filename(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    lower.ends_with(".part")
        || lower.ends_with(".ytdl")
        || lower.ends_with(".download_tmp")
        || lower.ends_with(".temp.mp4")
        || lower.ends_with(".temp.mkv")
        || lower.ends_with(".temp.webm")
        || lower.contains(".part-frag")
}
pub fn cleanup_orphan_partials(output_dir: &Path, min_age: Duration) -> Result<usize> {
    let ext_dir = to_extended_win_path(output_dir);
    if !ext_dir.is_dir() {
        return Ok(0);
    }
    let now = SystemTime::now();
    let mut removed = 0usize;
    for entry_res in fs::read_dir(&ext_dir)? {
        let Ok(entry) = entry_res else {
            continue;
        };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_orphan_temp_filename(name) {
            continue;
        }
        let is_old_enough = match entry.metadata().and_then(|m| m.modified()) {
            Ok(modified) => now.duration_since(modified).unwrap_or(Duration::ZERO) >= min_age,
            Err(_) => true,
        };
        if is_old_enough {
            match fs::remove_file(&path) {
                Ok(()) => {
                    removed += 1;
                    info!("Archivo parcial huérfano eliminado: {:?}", path);
                }
                Err(err) => {
                    warn!("No se pudo eliminar temporal {:?}: {}", path, err);
                }
            }
        }
    }
    Ok(removed)
}
pub fn cleanup_task_artifacts(output_dir: &Path, tracked_destinations: &[PathBuf]) -> usize {
    let mut removed = 0usize;
    for dest in tracked_destinations {
        let candidates = [
            dest.clone(),
            PathBuf::from(format!("{}.part", dest.to_string_lossy())),
            PathBuf::from(format!("{}.ytdl", dest.to_string_lossy())),
        ];
        for candidate in candidates {
            let ext_candidate = to_extended_win_path(&candidate);
            if ext_candidate.is_file() {
                let name = ext_candidate
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                let is_partial = is_orphan_temp_filename(name) || candidate != *dest;
                if (is_partial || name.contains(".f")) && fs::remove_file(&ext_candidate).is_ok() {
                    removed += 1;
                    debug!("Artefacto de tarea cancelada eliminado: {:?}", candidate);
                }
            }
        }
        if let Some(base_name) = dest.file_name().and_then(|n| n.to_str()) {
            let ext_dir = to_extended_win_path(output_dir);
            if let Ok(entries) = fs::read_dir(ext_dir) {
                for entry in entries.flatten() {
                    if let Some(fname) = entry.file_name().to_str() {
                        if fname.starts_with(base_name)
                            && is_orphan_temp_filename(fname)
                            && fs::remove_file(entry.path()).is_ok()
                        {
                            removed += 1;
                        }
                    }
                }
            }
        }
    }
    removed
}
