#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod config;
mod downloader;
mod queue;
mod storage;
mod ui;
use std::fs;
use std::sync::{Arc, Mutex};
use anyhow::{Context, Result};
use eframe::egui;
use tracing::info;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};
use crate::config::{to_extended_win_path, AppConfig};
use crate::queue::{spawn_queue_coordinator, UiCommand, WorkerEvent};
use crate::storage::HistoryStore;
use crate::ui::DownRvApp;
fn init_rotating_logger() -> Result<WorkerGuard> {
    let logs_dir = AppConfig::logs_dir();
    fs::create_dir_all(to_extended_win_path(&logs_dir))
        .with_context(|| format!("No se pudo crear carpeta de logs {:?}", logs_dir))?;
    let file_appender = tracing_appender::rolling::daily(&logs_dir, "downrv.log");
    let (non_blocking_writer, guard) = tracing_appender::non_blocking(file_appender);
    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("downrv=info,warn"));
    tracing_subscriber::registry()
        .with(env_filter)
        .with(
            fmt::layer()
                .with_writer(non_blocking_writer)
                .with_ansi(false)
                .with_target(true),
        )
        .init();
    Ok(guard)
}
fn main() -> Result<()> {
    let _log_guard = init_rotating_logger()?;
    info!("Iniciando downRv v{} en Windows x64", env!("CARGO_PKG_VERSION"));
    let initial_config = AppConfig::load_or_default();
    let history_store = HistoryStore::new(AppConfig::history_db_path())?;
    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .thread_name("downrv-tokio-worker")
        .build()
        .context("No se pudo inicializar el runtime asíncrono Tokio")?;
    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel::<UiCommand>();
    let (evt_tx, evt_rx) = tokio::sync::mpsc::unbounded_channel::<WorkerEvent>();
    let repaint_slot: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    spawn_queue_coordinator(
        tokio_rt.handle(),
        initial_config.clone(),
        history_store,
        cmd_rx,
        evt_tx,
        Arc::clone(&repaint_slot),
    );
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .context("No se pudo cargar el icono de la aplicación")?;
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("downRv - Gestor Seguro de Descargas Multimedia")
            .with_icon(Arc::new(icon))
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([860.0, 580.0]),
        ..Default::default()
    };
    eframe::run_native(
        "downRv",
        native_options,
        Box::new(move |cc| {
            Box::new(DownRvApp::new(
                cc,
                initial_config,
                cmd_tx,
                evt_rx,
                repaint_slot,
            ))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Error ejecutando ventana nativa eframe: {}", e))?;
    info!("Aplicación cerrada limpiamente.");
    Ok(())
}
