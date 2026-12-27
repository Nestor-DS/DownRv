use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use chrono::Local;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use uuid::Uuid;
use crate::config::AppConfig;
use crate::downloader::binaries::{
    check_binaries, install_missing_binaries, remove_managed_binaries, BinaryInstallUpdate,
};
use crate::downloader::cleanup::{cleanup_orphan_partials, cleanup_task_artifacts};
use crate::downloader::formats::FormatSelection;
use crate::downloader::progress::DownloadProgress;
use crate::downloader::runner::{execute_download, probe_metadata, RunOutcome, RunnerUpdate};
use crate::downloader::updater::check_for_updates;
use crate::storage::{HistoryStore, NewHistoryRecord};
use super::model::*;
struct ActiveTaskHandle {
    token: CancellationToken,
    pause_flag: Arc<AtomicBool>,
}

#[derive(Clone)]
struct PausedTaskSnapshot {
    url: String,
    title: String,
    format: FormatSelection,
    tracked_paths: Vec<PathBuf>,
    group: Option<String>,
    output_dir: Option<PathBuf>,
}

fn emit_event(
    tx: &tokio::sync::mpsc::Sender<WorkerEvent>,
    repaint_ctx: &Arc<Mutex<Option<egui::Context>>>,
    event: WorkerEvent,
) {
    let important = !matches!(
        event,
        WorkerEvent::TaskProgressUpdated { .. } | WorkerEvent::BinaryInstallProgress(_)
    );
    match tx.try_send(event) {
        Ok(()) => {}
        Err(tokio::sync::mpsc::error::TrySendError::Full(ev)) => {
            if important {
                let tx = tx.clone();
                let repaint_ctx = Arc::clone(repaint_ctx);
                tokio::spawn(async move {
                    let _ = tx.send(ev).await;
                    if let Ok(guard) = repaint_ctx.lock() {
                        if let Some(ctx) = guard.as_ref() {
                            ctx.request_repaint();
                        }
                    }
                });
            }
            return;
        }
        Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => return,
    }
    if let Ok(guard) = repaint_ctx.lock() {
        if let Some(ctx) = guard.as_ref() {
            ctx.request_repaint();
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn spawn_download_worker(
    task_id: Uuid,
    url: String,
    initial_title: String,
    needs_title_probe: bool,
    task_fmt: FormatSelection,
    mut task_cfg: AppConfig,
    group: Option<String>,
    output_dir_override: Option<PathBuf>,
    sem: Arc<Semaphore>,
    active_map: Arc<Mutex<HashMap<Uuid, ActiveTaskHandle>>>,
    paused_map: Arc<Mutex<HashMap<Uuid, PausedTaskSnapshot>>>,
    store: HistoryStore,
    tx: tokio::sync::mpsc::Sender<WorkerEvent>,
    ctx_ref: Arc<Mutex<Option<egui::Context>>>,
) {
    if let Some(ref dir) = output_dir_override {
        task_cfg.output_dir = dir.clone();
    }
    let token = CancellationToken::new();
    let pause_flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = active_map.lock() {
        map.insert(
            task_id,
            ActiveTaskHandle {
                token: token.clone(),
                pause_flag: Arc::clone(&pause_flag),
            },
        );
    }
    tokio::spawn(async move {
        let permit = tokio::select! {
            _ = token.cancelled() => {
                if pause_flag.load(Ordering::SeqCst) {
                    if let Ok(mut map) = active_map.lock() {
                        map.remove(&task_id);
                    }
                    if let Ok(mut pmap) = paused_map.lock() {
                        pmap.insert(task_id, PausedTaskSnapshot {
                            url,
                            title: initial_title.clone(),
                            format: task_fmt,
                            tracked_paths: Vec::new(),
                            group: group.clone(),
                            output_dir: output_dir_override.clone(),
                        });
                    }
                    emit_event(&tx, &ctx_ref, WorkerEvent::TaskStatusChanged {
                        task_id,
                        status: TaskStatus::Paused,
                        title: Some(initial_title),
                        output_path: None,
                    });
                } else {
                    finish_task_and_persist(
                        task_id,
                        &url,
                        initial_title,
                        &task_fmt,
                        None,
                        TaskStatus::Cancelled,
                        &store,
                        &active_map,
                        &tx,
                        &ctx_ref,
                    ).await;
                }
                return;
            }
            acq = sem.acquire_owned() => match acq {
                Ok(p) => p,
                Err(_) => return,
            }
        };
        let mut resolved_title = initial_title;
        if needs_title_probe {
            emit_event(
                &tx,
                &ctx_ref,
                WorkerEvent::TaskStatusChanged {
                    task_id,
                    status: TaskStatus::Analyzing,
                    title: None,
                    output_path: None,
                },
            );
            if let Ok(meta) = probe_metadata(&task_cfg.yt_dlp_path, &url, 45).await {
                resolved_title = meta.title;
            }
        }
        if token.is_cancelled() {
            drop(permit);
            if pause_flag.load(Ordering::SeqCst) {
                if let Ok(mut map) = active_map.lock() {
                    map.remove(&task_id);
                }
                if let Ok(mut pmap) = paused_map.lock() {
                    pmap.insert(
                        task_id,
                        PausedTaskSnapshot {
                            url,
                            title: resolved_title.clone(),
                            format: task_fmt,
                            tracked_paths: Vec::new(),
                            group: group.clone(),
                            output_dir: output_dir_override.clone(),
                        },
                    );
                }
                emit_event(
                    &tx,
                    &ctx_ref,
                    WorkerEvent::TaskStatusChanged {
                        task_id,
                        status: TaskStatus::Paused,
                        title: Some(resolved_title),
                        output_path: None,
                    },
                );
            } else {
                finish_task_and_persist(
                    task_id,
                    &url,
                    resolved_title,
                    &task_fmt,
                    None,
                    TaskStatus::Cancelled,
                    &store,
                    &active_map,
                    &tx,
                    &ctx_ref,
                )
                .await;
            }
            return;
        }
        emit_event(
            &tx,
            &ctx_ref,
            WorkerEvent::TaskStatusChanged {
                task_id,
                status: TaskStatus::Downloading,
                title: Some(resolved_title.clone()),
                output_path: None,
            },
        );
        let tx_updates = tx.clone();
        let ctx_updates = Arc::clone(&ctx_ref);
        let title_for_updates = resolved_title.clone();
        let mut latest_detected_path: Option<PathBuf> = None;
        let run_res = execute_download(
            &url,
            &task_fmt,
            &task_cfg,
            token.clone(),
            Arc::clone(&pause_flag),
            |upd| match upd {
                RunnerUpdate::Progress(prog) => {
                    emit_event(
                        &tx_updates,
                        &ctx_updates,
                        WorkerEvent::TaskProgressUpdated {
                            task_id,
                            progress: prog,
                        },
                    );
                }
                RunnerUpdate::Merging => {
                    emit_event(
                        &tx_updates,
                        &ctx_updates,
                        WorkerEvent::TaskStatusChanged {
                            task_id,
                            status: TaskStatus::Merging,
                            title: Some(title_for_updates.clone()),
                            output_path: None,
                        },
                    );
                }
                RunnerUpdate::DestinationDetected(p) => {
                    latest_detected_path = Some(p);
                }
            },
        )
        .await;
        drop(permit);
        match run_res {
            Ok(RunOutcome::Completed { final_path }) => {
                let out = final_path.or(latest_detected_path);
                emit_event(
                    &tx,
                    &ctx_ref,
                    WorkerEvent::TaskProgressUpdated {
                        task_id,
                        progress: DownloadProgress {
                            percent: 100.0,
                            speed: "-".to_string(),
                            eta: "00:00".to_string(),
                            downloaded_bytes: None,
                            total_bytes: None,
                        },
                    },
                );
                finish_task_and_persist(
                    task_id,
                    &url,
                    resolved_title,
                    &task_fmt,
                    out,
                    TaskStatus::Completed,
                    &store,
                    &active_map,
                    &tx,
                    &ctx_ref,
                )
                .await;
            }
            Ok(RunOutcome::Paused { tracked_paths }) => {
                if let Ok(mut map) = active_map.lock() {
                    map.remove(&task_id);
                }
                if let Ok(mut pmap) = paused_map.lock() {
                    pmap.insert(
                        task_id,
                        PausedTaskSnapshot {
                            url,
                            title: resolved_title.clone(),
                            format: task_fmt,
                            tracked_paths,
                            group: group.clone(),
                            output_dir: output_dir_override.clone(),
                        },
                    );
                }
                emit_event(
                    &tx,
                    &ctx_ref,
                    WorkerEvent::TaskStatusChanged {
                        task_id,
                        status: TaskStatus::Paused,
                        title: Some(resolved_title),
                        output_path: None,
                    },
                );
            }
            Ok(RunOutcome::Cancelled) => {
                finish_task_and_persist(
                    task_id,
                    &url,
                    resolved_title,
                    &task_fmt,
                    None,
                    TaskStatus::Cancelled,
                    &store,
                    &active_map,
                    &tx,
                    &ctx_ref,
                )
                .await;
            }
            Err(err) => {
                let msg = format!("{:#}", err);
                error!("Fallo en tarea {}: {}", task_id, msg);
                finish_task_and_persist(
                    task_id,
                    &url,
                    resolved_title,
                    &task_fmt,
                    None,
                    TaskStatus::Failed(msg),
                    &store,
                    &active_map,
                    &tx,
                    &ctx_ref,
                )
                .await;
            }
        }
    });
}
fn spawn_update_check(
    evt_tx: &tokio::sync::mpsc::Sender<WorkerEvent>,
    repaint_ctx: &Arc<Mutex<Option<egui::Context>>>,
) {
    let tx = evt_tx.clone();
    let ctx_ref = Arc::clone(repaint_ctx);
    tokio::spawn(async move {
        match check_for_updates().await {
            Ok(info) => emit_event(&tx, &ctx_ref, WorkerEvent::UpdateChecked { result: Ok(info) }),
            Err(err) => {
                warn!("No se pudo comprobar si hay actualizaciones: {:#}", err);
                emit_event(
                    &tx,
                    &ctx_ref,
                    WorkerEvent::UpdateChecked {
                        result: Err(format!("{:#}", err)),
                    },
                );
            }
        }
    });
}
pub fn spawn_queue_coordinator(
    runtime: &tokio::runtime::Handle,
    initial_config: AppConfig,
    history_store: HistoryStore,
    mut cmd_rx: UnboundedReceiver<UiCommand>,
    evt_tx: tokio::sync::mpsc::Sender<WorkerEvent>,
    repaint_ctx: Arc<Mutex<Option<egui::Context>>>,
) {
    runtime.spawn(async move {
        let mut config = initial_config.sanitized();
        let mut semaphore = Arc::new(Semaphore::new(config.max_concurrent_downloads));
        let active_map: Arc<Mutex<HashMap<Uuid, ActiveTaskHandle>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let         paused_map: Arc<Mutex<HashMap<Uuid, PausedTaskSnapshot>>> =
            Arc::new(Mutex::new(HashMap::new()));
        if config.check_updates_on_start {
            spawn_update_check(&evt_tx, &repaint_ctx);
        }
        {
            let store = history_store.clone();
            let records = tokio::task::spawn_blocking(move || store.list_recent(200))
                .await
                .ok()
                .and_then(|r| r.ok());
            if let Some(records) = records {
                emit_event(&evt_tx, &repaint_ctx, WorkerEvent::HistoryUpdated(records));
            }
        }
        if config.auto_cleanup_part_files {
            if let Ok(removed) = cleanup_orphan_partials(&config.output_dir, Duration::ZERO) {
                if removed > 0 {
                    emit_event(
                        &evt_tx,
                        &repaint_ctx,
                        WorkerEvent::CleanupReport {
                            removed_count: removed,
                        },
                    );
                }
            }
        }
        let initial_bins = check_binaries(&config.yt_dlp_path, &config.ffmpeg_path).await;
        emit_event(
            &evt_tx,
            &repaint_ctx,
            WorkerEvent::BinariesChecked(initial_bins),
        );
        while let Some(cmd) = cmd_rx.recv().await {
            match cmd {
                UiCommand::VerifyBinaries => {
                    let yt = config.yt_dlp_path.clone();
                    let ff = config.ffmpeg_path.clone();
                    let tx = evt_tx.clone();
                    let ctx_ref = Arc::clone(&repaint_ctx);
                    tokio::spawn(async move {
                        let status = check_binaries(&yt, &ff).await;
                        emit_event(&tx, &ctx_ref, WorkerEvent::BinariesChecked(status));
                    });
                }
                UiCommand::InstallMissingBinaries {
                    install_ytdlp,
                    install_ffmpeg,
                } => {
                    let install_dir = AppConfig::preferred_bin_dir();
                    let mut updated_cfg = config.clone();
                    let tx = evt_tx.clone();
                    let ctx_ref = Arc::clone(&repaint_ctx);
                    tokio::spawn(async move {
                        let (prog_tx, mut prog_rx) =
                            tokio::sync::mpsc::unbounded_channel::<BinaryInstallUpdate>();
                        let tx_prog = tx.clone();
                        let ctx_prog = Arc::clone(&ctx_ref);
                        tokio::spawn(async move {
                            while let Some(msg) = prog_rx.recv().await {
                                emit_event(
                                    &tx_prog,
                                    &ctx_prog,
                                    WorkerEvent::BinaryInstallProgress(msg),
                                );
                            }
                        });
                        match install_missing_binaries(
                            &install_dir,
                            install_ytdlp,
                            install_ffmpeg,
                            Some(prog_tx),
                        )
                        .await
                        {
                            Ok((yt_dest, ff_dest)) => {
                                if install_ytdlp {
                                    updated_cfg.yt_dlp_path = yt_dest;
                                }
                                if install_ffmpeg {
                                    updated_cfg.ffmpeg_path = ff_dest;
                                }
                                let save_res = tokio::task::spawn_blocking({
                                    let cfg = updated_cfg.clone();
                                    move || cfg.save()
                                })
                                .await
                                .unwrap_or_else(|e| Err(anyhow::anyhow!(e.to_string())));
                                if let Err(err) = save_res {
                                    emit_event(
                                        &tx,
                                        &ctx_ref,
                                        WorkerEvent::BinaryInstallFinished(Err(format!("{:#}", err))),
                                    );
                                    return;
                                }
                                let status = check_binaries(
                                    &updated_cfg.yt_dlp_path,
                                    &updated_cfg.ffmpeg_path,
                                )
                                .await;
                                emit_event(
                                    &tx,
                                    &ctx_ref,
                                    WorkerEvent::BinaryInstallFinished(Ok((status, updated_cfg))),
                                );
                            }
                            Err(err) => {
                                error!("Error instalando motores oficiales: {:#}", err);
                                emit_event(
                                    &tx,
                                    &ctx_ref,
                                    WorkerEvent::BinaryInstallFinished(Err(format!("{:#}", err))),
                                );
                            }
                        }
                    });
                }
                UiCommand::AnalyzeUrl { url } => {
                    let yt_path = config.yt_dlp_path.clone();
                    let timeout_s = config.download_timeout_secs;
                    let tx = evt_tx.clone();
                    let ctx_ref = Arc::clone(&repaint_ctx);
                    tokio::spawn(async move {
                        let res = probe_metadata(&yt_path, &url, timeout_s)
                            .await
                            .map_err(|e| format!("{:#}", e));
                        emit_event(
                            &tx,
                            &ctx_ref,
                            WorkerEvent::AnalysisFinished { url, result: res },
                        );
                    });
                }
                UiCommand::EnqueueDownloads {
                    urls,
                    format,
                    known_title,
                    group,
                    output_dir,
                } => {
                    let single_known = if urls.len() == 1 { known_title } else { None };
                    for url in urls {
                        let task_id = Uuid::new_v4();
                        let initial_title = single_known.clone().unwrap_or_else(|| url.clone());
                        let task = QueueTask {
                            id: task_id,
                            url: url.clone(),
                            title: initial_title.clone(),
                            format_selection: format.clone(),
                            status: TaskStatus::Pending,
                            progress: DownloadProgress::default(),
                            output_path: None,
                            created_at: Local::now().format("%H:%M:%S").to_string(),
                            group: group.clone(),
                        };
                        emit_event(&evt_tx, &repaint_ctx, WorkerEvent::TaskAdded(task));
                        spawn_download_worker(
                            task_id,
                            url,
                            initial_title,
                            single_known.is_none(),
                            format.clone(),
                            config.clone(),
                            group.clone(),
                            output_dir.clone(),
                            Arc::clone(&semaphore),
                            Arc::clone(&active_map),
                            Arc::clone(&paused_map),
                            history_store.clone(),
                            evt_tx.clone(),
                            Arc::clone(&repaint_ctx),
                        );
                    }
                }
                UiCommand::EnqueuePlaylist { url, format } => {
                    let yt_path = config.yt_dlp_path.clone();
                    let cfg = config.clone();
                    let tx = evt_tx.clone();
                    let ctx_ref = Arc::clone(&repaint_ctx);
                    let sem = Arc::clone(&semaphore);
                    let active = Arc::clone(&active_map);
                    let paused = Arc::clone(&paused_map);
                    let store = history_store.clone();
                    tokio::spawn(async move {
                        emit_event(&tx, &ctx_ref, WorkerEvent::Notification { is_error: false, message: "Analizando playlist...".to_string() });
                        match crate::downloader::runner::probe_playlist(&yt_path, &url, 120).await {
                            Ok(pl) => {
                                let folder_name = crate::downloader::formats::sanitize_folder_name(&pl.title);
                                let out_dir = cfg.output_dir.join(&folder_name);
                                if let Err(e) = std::fs::create_dir_all(&out_dir) {
                                    emit_event(&tx, &ctx_ref, WorkerEvent::Notification { is_error: true, message: format!("No se pudo crear la carpeta de playlist: {}", e) });
                                    return;
                                }
                                if pl.entries.is_empty() {
                                    emit_event(&tx, &ctx_ref, WorkerEvent::Notification { is_error: true, message: "La playlist no contiene videos.".to_string() });
                                    return;
                                }
                                let group_name = pl.title.clone();
                                let total = pl.entries.len();
                                for entry in pl.entries {
                                    let task_id = Uuid::new_v4();
                                    let task = QueueTask {
                                        id: task_id,
                                        url: entry.url.clone(),
                                        title: entry.title.clone(),
                                        format_selection: format.clone(),
                                        status: TaskStatus::Pending,
                                        progress: DownloadProgress::default(),
                                        output_path: None,
                                        created_at: Local::now().format("%H:%M:%S").to_string(),
                                        group: Some(group_name.clone()),
                                    };
                                    emit_event(&tx, &ctx_ref, WorkerEvent::TaskAdded(task));
                                    spawn_download_worker(
                                        task_id,
                                        entry.url,
                                        entry.title,
                                        false,
                                        format.clone(),
                                        cfg.clone(),
                                        Some(group_name.clone()),
                                        Some(out_dir.clone()),
                                        Arc::clone(&sem),
                                        Arc::clone(&active),
                                        Arc::clone(&paused),
                                        store.clone(),
                                        tx.clone(),
                                        Arc::clone(&ctx_ref),
                                    );
                                }
                                emit_event(&tx, &ctx_ref, WorkerEvent::Notification { is_error: false, message: format!("Playlist \"{}\": {} elementos en cola.", group_name, total) });
                            }
                            Err(e) => {
                                emit_event(&tx, &ctx_ref, WorkerEvent::Notification { is_error: true, message: format!("No se pudo leer la playlist: {:#}", e) });
                            }
                        }
                    });
                }
                UiCommand::PauseTask { task_id } => {
                    if let Ok(map) = active_map.lock() {
                        if let Some(handle) = map.get(&task_id) {
                            handle.pause_flag.store(true, Ordering::SeqCst);
                            handle.token.cancel();
                        }
                    }
                }
                UiCommand::ResumeTask { task_id } => {
                    let snap_opt = paused_map.lock().ok().and_then(|mut m| m.remove(&task_id));
                    if let Some(snap) = snap_opt {
                        emit_event(
                            &evt_tx,
                            &repaint_ctx,
                            WorkerEvent::TaskStatusChanged {
                                task_id,
                                status: TaskStatus::Pending,
                                title: Some(snap.title.clone()),
                                output_path: None,
                            },
                        );
                        let needs_probe = snap.title == snap.url;
                        spawn_download_worker(
                            task_id,
                            snap.url,
                            snap.title,
                            needs_probe,
                            snap.format,
                            config.clone(),
                            snap.group.clone(),
                            snap.output_dir.clone(),
                            Arc::clone(&semaphore),
                            Arc::clone(&active_map),
                            Arc::clone(&paused_map),
                            history_store.clone(),
                            evt_tx.clone(),
                            Arc::clone(&repaint_ctx),
                        );
                    }
                }
                UiCommand::CancelTask { task_id } => {
                    let cancelled_active = if let Ok(map) = active_map.lock() {
                        if let Some(handle) = map.get(&task_id) {
                            handle.pause_flag.store(false, Ordering::SeqCst);
                            handle.token.cancel();
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if !cancelled_active {
                        let snap_opt = paused_map.lock().ok().and_then(|mut m| m.remove(&task_id));
                        if let Some(snap) = snap_opt {
                            let _ = cleanup_task_artifacts(&config.output_dir, &snap.tracked_paths);
                            finish_task_and_persist(
                                task_id,
                                &snap.url,
                                snap.title,
                                &snap.format,
                                None,
                                TaskStatus::Cancelled,
                                &history_store,
                                &active_map,
                                &evt_tx,
                                &repaint_ctx,
                            )
                            .await;
                        }
                    }
                }
                UiCommand::PauseAll => {
                    if let Ok(map) = active_map.lock() {
                        for handle in map.values() {
                            handle.pause_flag.store(true, Ordering::SeqCst);
                            handle.token.cancel();
                        }
                    }
                }
                UiCommand::CancelAll => {
                    if let Ok(map) = active_map.lock() {
                        for handle in map.values() {
                            handle.pause_flag.store(false, Ordering::SeqCst);
                            handle.token.cancel();
                        }
                    }
                    let snaps: Vec<(Uuid, PausedTaskSnapshot)> = if let Ok(mut pmap) = paused_map.lock() {
                        pmap.drain().collect()
                    } else {
                        Vec::new()
                    };
                    for (task_id, snap) in snaps {
                        let _ = cleanup_task_artifacts(&config.output_dir, &snap.tracked_paths);
                        finish_task_and_persist(
                            task_id,
                            &snap.url,
                            snap.title,
                            &snap.format,
                            None,
                            TaskStatus::Cancelled,
                            &history_store,
                            &active_map,
                            &evt_tx,
                            &repaint_ctx,
                        )
                        .await;
                    }
                }
                UiCommand::CheckForUpdates => {
                    spawn_update_check(&evt_tx, &repaint_ctx);
                }
                UiCommand::UpdateConfig(new_cfg) => {
                    let clean = new_cfg.sanitized();
                    if clean.max_concurrent_downloads != config.max_concurrent_downloads {
                        semaphore = Arc::new(Semaphore::new(clean.max_concurrent_downloads));
                    }
                    config = clean.clone();
                    let save_res = tokio::task::spawn_blocking({
                        let cfg = config.clone();
                        move || cfg.save()
                    })
                    .await
                    .unwrap_or_else(|e| Err(anyhow::anyhow!(e.to_string())));
                    match save_res {
                        Ok(()) => {
                            let bins =
                                check_binaries(&config.yt_dlp_path, &config.ffmpeg_path).await;
                            emit_event(&evt_tx, &repaint_ctx, WorkerEvent::BinariesChecked(bins));
                            emit_event(
                                &evt_tx,
                                &repaint_ctx,
                                WorkerEvent::Notification {
                                    is_error: false,
                                    message: "Ajustes actualizados.".to_string(),
                                },
                            );
                        }
                        Err(err) => {
                            emit_event(
                                &evt_tx,
                                &repaint_ctx,
                                WorkerEvent::Notification {
                                    is_error: true,
                                    message: format!("Error guardando configuración: {:#}", err),
                                },
                            );
                        }
                    }
                }
                UiCommand::CleanupOrphansNow => {
                    let has_unfinished = active_map.lock().map(|m| !m.is_empty()).unwrap_or(false)
                        || paused_map.lock().map(|m| !m.is_empty()).unwrap_or(false);
                    let min_age = if has_unfinished {
                        Duration::from_secs(7200)
                    } else {
                        Duration::ZERO
                    };
                    match cleanup_orphan_partials(&config.output_dir, min_age) {
                        Ok(count) => {
                            emit_event(
                                &evt_tx,
                                &repaint_ctx,
                                WorkerEvent::CleanupReport {
                                    removed_count: count,
                                },
                            );
                        }
                        Err(err) => {
                            emit_event(
                                &evt_tx,
                                &repaint_ctx,
                                WorkerEvent::Notification {
                                    is_error: true,
                                    message: format!("Error limpiando temporales: {:#}", err),
                                },
                            );
                        }
                    }
                }
                UiCommand::ClearHistory => {
                    let store = history_store.clone();
                    let res = tokio::task::spawn_blocking(move || store.clear_history())
                        .await
                        .unwrap_or_else(|e| Err(anyhow::anyhow!(e.to_string())));
                    if let Err(err) = res {
                        emit_event(
                            &evt_tx,
                            &repaint_ctx,
                            WorkerEvent::Notification {
                                is_error: true,
                                message: format!("No se pudo vaciar el historial: {:#}", err),
                            },
                        );
                    } else {
                        emit_event(
                            &evt_tx,
                            &repaint_ctx,
                            WorkerEvent::HistoryUpdated(Vec::new()),
                        );
                    }
                }
                UiCommand::RemoveManagedBinaries {
                    remove_ytdlp,
                    remove_ffmpeg,
                } => {
                    let had_active = if let Ok(map) = active_map.lock() {
                        let active = !map.is_empty();
                        for handle in map.values() {
                            handle.pause_flag.store(false, Ordering::SeqCst);
                            handle.token.cancel();
                        }
                        active
                    } else {
                        false
                    };
                    if let Ok(mut pmap) = paused_map.lock() {
                        for (_, snap) in pmap.drain() {
                            let _ = cleanup_task_artifacts(&config.output_dir, &snap.tracked_paths);
                        }
                    }
                    if had_active {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                    }
                    let mut updated_cfg = config.clone();
                    match remove_managed_binaries(&mut updated_cfg, remove_ytdlp, remove_ffmpeg)
                        .await
                    {
                        Ok(removed_count) => {
                            config = updated_cfg.clone();
                            let status =
                                check_binaries(&config.yt_dlp_path, &config.ffmpeg_path).await;
                            emit_event(
                                &evt_tx,
                                &repaint_ctx,
                                WorkerEvent::BinariesRemoved(Ok((
                                    status,
                                    updated_cfg,
                                    removed_count,
                                ))),
                            );
                        }
                        Err(err) => {
                            emit_event(
                                &evt_tx,
                                &repaint_ctx,
                                WorkerEvent::BinariesRemoved(Err(format!("{:#}", err))),
                            );
                        }
                    }
                }
                UiCommand::Shutdown => {
                    info!("Cerrando coordinador de cola y cancelando subprocesos activos...");
                    if let Ok(map) = active_map.lock() {
                        for handle in map.values() {
                            handle.pause_flag.store(false, Ordering::SeqCst);
                            handle.token.cancel();
                        }
                    }
                    break;
                }
            }
        }
    });
}
#[allow(clippy::too_many_arguments)]
async fn finish_task_and_persist(
    task_id: Uuid,
    url: &str,
    title: String,
    format: &FormatSelection,
    output_path: Option<PathBuf>,
    final_status: TaskStatus,
    store: &HistoryStore,
    active_registry: &Arc<Mutex<HashMap<Uuid, ActiveTaskHandle>>>,
    tx: &tokio::sync::mpsc::Sender<WorkerEvent>,
    repaint_ctx: &Arc<Mutex<Option<egui::Context>>>,
) {
    if let Ok(mut map) = active_registry.lock() {
        map.remove(&task_id);
    }
    let err_msg = match &final_status {
        TaskStatus::Failed(m) => Some(m.clone()),
        _ => None,
    };
    let rec = NewHistoryRecord {
        task_uuid: task_id.to_string(),
        url: url.to_string(),
        title: title.clone(),
        format_label: format.human_label(),
        output_path: output_path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string()),
        status: final_status.label().to_string(),
        error_message: err_msg,
    };
    let store_clone = store.clone();
    let history_list = tokio::task::spawn_blocking(move || {
        let _ = store_clone.insert_record(&rec);
        store_clone.list_recent(200)
    })
    .await
    .ok()
    .and_then(|r| r.ok());
    emit_event(
        tx,
        repaint_ctx,
        WorkerEvent::TaskStatusChanged {
            task_id,
            status: final_status,
            title: Some(title),
            output_path,
        },
    );
    if let Some(records) = history_list {
        emit_event(tx, repaint_ctx, WorkerEvent::HistoryUpdated(records));
    }
}
