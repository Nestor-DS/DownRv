pub mod theme;
pub mod i18n;

use std::sync::{Arc, Mutex};
use eframe::egui::{self, Margin, RichText};
use tokio::sync::mpsc::{Receiver, UnboundedSender};
use crate::config::AppConfig;
use crate::downloader::binaries::BinariesStatus;
use crate::downloader::formats::MediaMetadata;
use crate::downloader::validation::validate_single_url;
use crate::queue::{QueueTask, TaskStatus, UiCommand, WorkerEvent};
use crate::storage::HistoryRecord;
use crate::ui::theme::{aplicar_tema, set_theme_mode, bg_window, hairline_color, fila_izquierda_derecha, text_secondary, color_err, color_ok, color_warn};
mod helpers;
mod render;
use self::helpers::{ActiveTab, InputMode, PresetChoice, UpdateStatus, open_release_page};
pub(super) struct DownRvApp {
    pub(super) config: AppConfig,
    pub(super) draft_config: AppConfig,
    pub(super) cmd_tx: UnboundedSender<UiCommand>,
    pub(super) evt_rx: Receiver<WorkerEvent>,
    pub(super) repaint_slot: Arc<Mutex<Option<egui::Context>>>,
    pub(super) active_tab: ActiveTab,
    pub(super) input_mode: InputMode,
    pub(super) single_url_input: String,
    pub(super) batch_urls_input: String,
    pub(super) preset_choice: PresetChoice,
    pub(super) binaries_status: Option<BinariesStatus>,
    pub(super) installing_binaries: bool,
    pub(super) install_progress_fraction: f32,
    pub(super) install_progress_stage: String,
    pub(super) onboarding_error: Option<String>,
    pub(super) onboarding_completed_ack: bool,
    pub(super) onboarding_dismissed: bool,
    pub(super) analyzing_url: bool,
    pub(super) analyzed_modal: Option<(String, MediaMetadata)>,
    pub(super) show_legal_modal: bool,
    pub(super) show_remove_engines_modal: bool,
    pub(super) remove_also_ffmpeg: bool,
    pub(super) show_uninstall_modal: bool,
    pub(super) uninstall_remove_binaries: bool,
    pub(super) uninstall_remove_appdata: bool,
    pub(super) tasks: Vec<QueueTask>,
    pub(super) task_index: std::collections::HashMap<uuid::Uuid, usize>,
    pub(super) history: Vec<HistoryRecord>,
    pub(super) status_banner: Option<(bool, String)>,
    pub(super) update_status: UpdateStatus,
    pub(super) update_notice_dismissed: bool,
}
impl DownRvApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_config: AppConfig,
        cmd_tx: UnboundedSender<UiCommand>,
        evt_rx: Receiver<WorkerEvent>,
        repaint_slot: Arc<Mutex<Option<egui::Context>>>,
    ) -> Self {
        set_theme_mode(initial_config.theme_mode);
        aplicar_tema(&cc.egui_ctx);
        if let Ok(mut guard) = repaint_slot.lock() {
            *guard = Some(cc.egui_ctx.clone());
        }
        Self {
            draft_config: initial_config.clone(),
            config: initial_config.clone(),
            cmd_tx,
            evt_rx,
            repaint_slot,
            active_tab: ActiveTab::Queue,
            input_mode: InputMode::SingleUrl,
            single_url_input: String::new(),
            batch_urls_input: String::new(),
            preset_choice: PresetChoice::BestMp4,
            binaries_status: None,
            installing_binaries: false,
            install_progress_fraction: 0.0,
            install_progress_stage: String::new(),
            onboarding_error: None,
            onboarding_completed_ack: false,
            onboarding_dismissed: false,
            analyzing_url: false,
            analyzed_modal: None,
            show_legal_modal: false,
            show_remove_engines_modal: false,
            remove_also_ffmpeg: false,
            show_uninstall_modal: false,
            uninstall_remove_binaries: true,
            uninstall_remove_appdata: true,
            tasks: Vec::new(),
            task_index: std::collections::HashMap::new(),
            history: Vec::new(),
            status_banner: None,
            update_status: if initial_config.check_updates_on_start {
                UpdateStatus::Checking
            } else {
                UpdateStatus::Idle
            },
            update_notice_dismissed: false,
        }
    }
    fn rebuild_task_index(&mut self) {
        self.task_index.clear();
        for (i, t) in self.tasks.iter().enumerate() { self.task_index.insert(t.id, i); }
    }
    fn task_mut(&mut self, task_id: uuid::Uuid) -> Option<&mut QueueTask> {
        let idx = *self.task_index.get(&task_id)?; self.tasks.get_mut(idx)
    }
    fn insert_task(&mut self, task: QueueTask) {
        let pos = if let Some(g) = &task.group {
            if let Some(p) = self.tasks.iter().rposition(|t| t.group.as_ref() == Some(g)) { p + 1 } else { 0 }
        } else { 0 };
        self.tasks.insert(pos, task);
        self.rebuild_task_index();
    }
    fn drain_worker_events(&mut self) {
        let mut processed = 0usize;
        let mut last_progress: std::collections::HashMap<uuid::Uuid, crate::downloader::progress::DownloadProgress> = std::collections::HashMap::new();
        while processed < 400 {
            let Ok(evt) = self.evt_rx.try_recv() else { break; };
            processed += 1;
            match evt {
                WorkerEvent::TaskProgressUpdated { task_id, progress } => { last_progress.insert(task_id, progress); }
                WorkerEvent::BinariesChecked(status) => {
                    if status.all_ready() {
                        self.onboarding_error = None;
                        self.onboarding_dismissed = false;
                    }
                    self.binaries_status = Some(status);
                }
                WorkerEvent::BinaryInstallProgress(upd) => {
                    self.installing_binaries = true;
                    self.onboarding_error = None;
                    self.install_progress_fraction = upd.fraction.clamp(0.0, 1.0);
                    self.install_progress_stage = upd.stage_label;
                }
                WorkerEvent::BinaryInstallFinished(res) => {
                    self.installing_binaries = false;
                    match res {
                        Ok((status, updated_cfg)) => {
                            self.install_progress_fraction = 1.0;
                            self.install_progress_stage = "Listo".to_string();
                            self.onboarding_error = None;
                            self.onboarding_completed_ack = true;
                            self.binaries_status = Some(status);
                            self.config = updated_cfg.clone();
                            self.draft_config = updated_cfg;
                            self.status_banner = Some((
                                false,
                                "Componentes verificados con SHA-256.".to_string(),
                            ));
                        }
                        Err(err) => {
                            self.install_progress_stage.clear();
                            self.onboarding_error = Some(err);
                            self.status_banner = Some((
                                true,
                                "No se pudo completar la instalación automática.".to_string(),
                            ));
                        }
                    }
                }
                WorkerEvent::BinariesRemoved(res) => match res {
                    Ok((status, updated_cfg, removed_count)) => {
                        self.binaries_status = Some(status);
                        self.config = updated_cfg.clone();
                        self.draft_config = updated_cfg;
                        self.onboarding_completed_ack = false;
                        self.onboarding_dismissed = false;
                        self.status_banner = Some((
                            false,
                            format!(
                                "Se eliminaron {} archivo(s) de componentes.",
                                removed_count
                            ),
                        ));
                    }
                    Err(err) => {
                        self.status_banner = Some((
                            true,
                            format!("No se pudieron eliminar los componentes: {}", err),
                        ));
                    }
                },
                WorkerEvent::AnalysisFinished { url, result } => {
                    self.analyzing_url = false;
                    match result {
                        Ok(meta) => {
                            self.analyzed_modal = Some((url, meta));
                        }
                        Err(err) => {
                            self.status_banner = Some((
                                true,
                                format!("No se pudieron obtener las calidades: {}", err),
                            ));
                        }
                    }
                }
                WorkerEvent::TaskAdded(task) => { self.insert_task(task); }
                WorkerEvent::TaskStatusChanged {
                    task_id,
                    status,
                    title,
                    output_path,
                } => {
                    if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
                        t.status = status;
                        if let Some(new_title) = title {
                            t.title = new_title;
                        }
                        if output_path.is_some() {
                            t.output_path = output_path;
                        }
                    }
                }
                WorkerEvent::HistoryUpdated(records) => {
                    self.history = records;
                }
                WorkerEvent::CleanupReport { removed_count } => {
                    let msg = if removed_count == 0 {
                        "No hay archivos temporales pendientes.".to_string()
                    } else {
                        format!("Se limpiaron {} archivo(s) temporal(es).", removed_count)
                    };
                    self.status_banner = Some((false, msg));
                }
                WorkerEvent::Notification { is_error, message } => {
                    self.status_banner = Some((is_error, message));
                }
                WorkerEvent::UpdateChecked { result } => match result {
                    Ok(Some(info)) => { self.update_notice_dismissed = false; self.update_status = UpdateStatus::Available(info); }
                    Ok(None) => { self.update_status = UpdateStatus::UpToDate; }
                    Err(_) => { self.update_status = UpdateStatus::Idle; }
                },
            }
        }
        for (task_id, progress) in last_progress {
            if let Some(t) = self.task_mut(task_id) { t.progress = progress; }
        }
    }
    fn draft_has_changes(&self) -> bool {
        self.draft_config.output_dir != self.config.output_dir
            || self.draft_config.filename_template != self.config.filename_template
            || self.draft_config.max_concurrent_downloads != self.config.max_concurrent_downloads
            || self.draft_config.max_filesize_mb != self.config.max_filesize_mb
            || self.draft_config.download_timeout_secs != self.config.download_timeout_secs
            || self.draft_config.auto_cleanup_part_files != self.config.auto_cleanup_part_files
            || self.draft_config.yt_dlp_path != self.config.yt_dlp_path
            || self.draft_config.ffmpeg_path != self.config.ffmpeg_path
            || self.draft_config.theme_mode != self.config.theme_mode
            || self.draft_config.check_updates_on_start != self.config.check_updates_on_start
    }
    fn commit_draft_config(&mut self) {
        self.draft_config = self.draft_config.sanitized();
        self.config = self.draft_config.clone();
        let _ = self.cmd_tx.send(UiCommand::UpdateConfig(self.config.clone()));
    }
    fn enqueue_single_url(&mut self) {
        match validate_single_url(&self.single_url_input) {
            Ok(clean_url) => {
                if crate::downloader::validation::is_playlist_url(&clean_url) {
                    let _ = self.cmd_tx.send(UiCommand::EnqueuePlaylist {
                        url: clean_url.to_string(),
                        format: self.preset_choice.to_format_selection(),
                    });
                } else {
                    let _ = self.cmd_tx.send(UiCommand::EnqueueDownloads {
                        urls: vec![clean_url.to_string()],
                        format: self.preset_choice.to_format_selection(),
                        known_title: None,
                        group: None,
                        output_dir: None,
                    });
                }
                self.single_url_input.clear();
                self.status_banner = None;
                self.active_tab = ActiveTab::Queue;
            }
            Err(err) => {
                let s = crate::ui::i18n::S::new(self.config.language);
                self.status_banner = Some((true, format!("{}: {}", s.invalid_link(), err)));
            }
        }
    }
}
impl eframe::App for DownRvApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_worker_events();
        let has_active = self.tasks.iter().any(|t| matches!(t.status, TaskStatus::Pending|TaskStatus::Analyzing|TaskStatus::Downloading|TaskStatus::Merging));
        if has_active { ctx.request_repaint_after(std::time::Duration::from_millis(120)); }
        egui::TopBottomPanel::top("header_bar")
            .frame(
                egui::Frame::none()
                    .fill(bg_window())
                    .stroke(egui::Stroke::new(0.75_f32, hairline_color()))
                    .inner_margin(Margin::symmetric(18.0, 8.0)),
            )
            .show(ctx, |ui| {
                self.render_header_bar(ui);
            });
        egui::TopBottomPanel::bottom("footer_bar")
            .frame(
                egui::Frame::none()
                    .fill(bg_window())
                    .stroke(egui::Stroke::new(0.75_f32, hairline_color()))
                    .inner_margin(Margin::symmetric(18.0, 6.0)),
            )
            .show(ctx, |ui| {
                fila_izquierda_derecha(
                    ui,
                    20.0,
                    |ui| {
                        let ready = self
                            .binaries_status
                            .as_ref()
                            .map(|b| b.all_ready())
                            .unwrap_or(false);
                        let active = self
                            .tasks
                            .iter()
                            .filter(|t| t.status.is_running_or_queued())
                            .count();
                        let state_txt = if !ready {
                            if self.installing_binaries {
                                "Instalando componentes…"
                            } else {
                                "Falta un componente"
                            }
                        } else if active > 0 {
                            "Descargando…"
                        } else {
                            "Listo"
                        };
                        ui.label(RichText::new(state_txt).small().color(text_secondary()));
                        if !ready
                            && !self.installing_binaries
                            && self.onboarding_dismissed
                            && ui.small_button("Instalar componente").clicked()
                        {
                            self.onboarding_dismissed = false;
                        }
                        if let Some((is_err, msg)) = &self.status_banner {
                            ui.label(RichText::new("•").small().color(text_secondary()));
                            let col = if *is_err { color_err() } else { color_ok() };
                            ui.label(RichText::new(msg).small().color(col));
                        }
                    },
                    |ui| {
                        let release_url = match &self.update_status {
                            UpdateStatus::Available(info) if !self.update_notice_dismissed => {
                                Some((info.version.clone(), info.html_url.clone()))
                            }
                            _ => None,
                        };
                        if let Some((version, url)) = release_url {
                            ui.label(
                                RichText::new(format!("Nueva versión disponible: v{}", version))
                                    .small()
                                    .color(color_warn()),
                            );
                            ui.label(RichText::new("•").small().color(text_secondary()));
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Ver release")
                                            .small()
                                            .color(color_warn()),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                open_release_page(&url);
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("×").small().color(text_secondary()),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                self.update_notice_dismissed = true;
                            }
                            ui.add_space(6.0);
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Aviso legal")
                                        .small()
                                        .color(text_secondary()),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            self.show_legal_modal = true;
                        }
                    },
                );
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(bg_window())
                    .inner_margin(Margin::symmetric(18.0, 12.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_source("main_workspace_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.active_tab {
                            ActiveTab::Queue => {
                                self.render_compact_input_card(ui);
                                ui.add_space(4.0);
                                self.render_queue_section(ui);
                            }
                            ActiveTab::History => {
                                self.render_history_section(ui);
                            }
                            ActiveTab::Settings => {
                                self.render_settings_section(ui);
                            }
                        }
                    });
            });
        self.render_qualities_modal(ctx);
        self.render_remove_engines_sheet(ctx);
        self.render_uninstall_sheet(ctx);
        self.render_engine_onboarding_sheet(ctx);
        self.render_legal_sheet(ctx);
    }
}
impl Drop for DownRvApp {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.repaint_slot.lock() {
            *guard = None;
        }
        let _ = self.cmd_tx.send(UiCommand::Shutdown);
    }
}
