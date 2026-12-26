pub mod theme;
pub mod i18n;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use eframe::egui::{self, Align, Color32, Layout, Margin, Pos2, Rect, RichText, Sense, Vec2};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use uuid::Uuid;
use crate::config::uninstall::{
    detect_registered_uninstaller, launch_windows_uninstall, UninstallOptions,
};
use crate::config::{sanitize_filename_template, AppConfig, DEFAULT_FILENAME_TEMPLATE};
use crate::downloader::binaries::BinariesStatus;
use crate::downloader::updater::UpdateInfo;
use crate::downloader::formats::{FormatSelection, MediaMetadata};
use crate::downloader::validation::{validate_single_url, validate_url_batch};
use crate::queue::{QueueTask, TaskStatus, UiCommand, WorkerEvent};
use crate::storage::HistoryRecord;
use crate::ui::theme::{
    aplicar_tema, barra_progreso, boton_destructivo, boton_primario,
    control_segmentado_inline, fila_acotada, fila_izquierda_derecha, grupo,
    hoja_modal, linea_divisoria, medir_control_segmentado,
    pintar_control_segmentado_en_rect, pintar_marca_downrv, render_custom_pill,
    render_status_pill_lang, set_theme_mode, titulo_seccion, truncate_text, bg_elevated,
    bg_window, accent, color_ok, hairline_color, color_warn, color_err,
    text_primary, text_secondary,
};
const LEGAL_NOTICE_FULL: &str = include_str!("../../assets/legal_notice.txt");
const TPL_TITLE_ONLY: &str = "%(title).120B.%(ext)s";
const TPL_TITLE_ID: &str = DEFAULT_FILENAME_TEMPLATE;
const TPL_AUTHOR_TITLE: &str = "%(uploader).40B - %(title).100B.%(ext)s";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Queue,
    History,
    Settings,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputMode {
    SingleUrl,
    BatchUrls,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PresetChoice {
    BestMp4,
    Res2160p,
    Res1080p,
    Res720p,
    Res480p,
    AudioMp3,
    AudioM4a,
}
impl PresetChoice {
    fn label(self) -> &'static str {
        match self {
            Self::BestMp4 => "Mejor MP4",
            Self::Res2160p => "4K (2160p)",
            Self::Res1080p => "1080p",
            Self::Res720p => "720p",
            Self::Res480p => "480p",
            Self::AudioMp3 => "Solo audio (MP3)",
            Self::AudioM4a => "Solo audio (M4A)",
        }
    }
    fn to_format_selection(self) -> FormatSelection {
        match self {
            Self::BestMp4 => FormatSelection::BestVideoAudio,
            Self::Res2160p => FormatSelection::MaxHeight(2160),
            Self::Res1080p => FormatSelection::MaxHeight(1080),
            Self::Res720p => FormatSelection::MaxHeight(720),
            Self::Res480p => FormatSelection::MaxHeight(480),
            Self::AudioMp3 => FormatSelection::AudioOnlyMp3,
            Self::AudioM4a => FormatSelection::AudioOnlyM4a,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NamingPreset {
    TitleOnly,
    TitleAndId,
    AuthorAndTitle,
    Custom,
}
impl NamingPreset {
    fn from_template(tpl: &str) -> Self {
        match tpl.trim() {
            TPL_TITLE_ONLY => Self::TitleOnly,
            TPL_TITLE_ID => Self::TitleAndId,
            TPL_AUTHOR_TITLE => Self::AuthorAndTitle,
            _ => Self::Custom,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::TitleOnly => "Título del video",
            Self::TitleAndId => "Título + código único",
            Self::AuthorAndTitle => "Autor - Título",
            Self::Custom => "Personalizado",
        }
    }
}
fn short_format_badge(sel: &FormatSelection) -> String {
    match sel {
        FormatSelection::BestVideoAudio => "MP4".to_string(),
        FormatSelection::AudioOnlyMp3 => "MP3".to_string(),
        FormatSelection::AudioOnlyM4a => "M4A".to_string(),
        FormatSelection::MaxHeight(h) => format!("{}p • MP4", h),
        FormatSelection::ExactFormat { format_id, .. } => format!("Formato {}", format_id),
    }
}
fn open_in_file_explorer(target_file: Option<&Path>, fallback_dir: &Path) {
    #[cfg(target_os = "windows")]
    {
        if let Some(file_path) = target_file.filter(|p| p.exists()) {
            let _ = std::process::Command::new("explorer.exe")
                .arg(format!("/select,{}", file_path.display()))
                .spawn();
            return;
        }
        if fallback_dir.exists() {
            let _ = std::process::Command::new("explorer.exe")
                .arg(fallback_dir)
                .spawn();
        }
    }
}
fn open_release_page(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg(url)
            .spawn();
    }
}
fn play_media_file(file_path: &Path) {
    #[cfg(target_os = "windows")]
    {
        if file_path.is_file() {
            let _ = std::process::Command::new("explorer.exe")
                .arg(file_path)
                .spawn();
        }
    }
}
fn read_clipboard_text() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    let text = cb.get_text().ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
#[derive(Debug, Clone, Copy)]
enum QueueCardAction {
    Pause(Uuid),
    Resume(Uuid),
    Cancel(Uuid),
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
}
pub struct DownRvApp {
    config: AppConfig,
    draft_config: AppConfig,
    cmd_tx: UnboundedSender<UiCommand>,
    evt_rx: UnboundedReceiver<WorkerEvent>,
    repaint_slot: Arc<Mutex<Option<egui::Context>>>,
    active_tab: ActiveTab,
    input_mode: InputMode,
    single_url_input: String,
    batch_urls_input: String,
    preset_choice: PresetChoice,
    binaries_status: Option<BinariesStatus>,
    installing_binaries: bool,
    install_progress_fraction: f32,
    install_progress_stage: String,
    onboarding_error: Option<String>,
    onboarding_completed_ack: bool,
    onboarding_dismissed: bool,
    analyzing_url: bool,
    analyzed_modal: Option<(String, MediaMetadata)>,
    show_legal_modal: bool,
    show_remove_engines_modal: bool,
    remove_also_ffmpeg: bool,
    show_uninstall_modal: bool,
    uninstall_remove_binaries: bool,
    uninstall_remove_appdata: bool,
    tasks: Vec<QueueTask>,
    history: Vec<HistoryRecord>,
    status_banner: Option<(bool, String)>,
    update_status: UpdateStatus,
    update_notice_dismissed: bool,
}
impl DownRvApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_config: AppConfig,
        cmd_tx: UnboundedSender<UiCommand>,
        evt_rx: UnboundedReceiver<WorkerEvent>,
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
    fn drain_worker_events(&mut self) {
        while let Ok(evt) = self.evt_rx.try_recv() {
            match evt {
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
                WorkerEvent::TaskAdded(task) => {
                    if let Some(g) = &task.group {
                        if let Some(pos) = self.tasks.iter().rposition(|t| t.group.as_ref() == Some(g)) {
                            self.tasks.insert(pos + 1, task);
                        } else {
                            // place new group block at top, but keep its internal order
                            self.tasks.insert(0, task);
                        }
                    } else {
                        self.tasks.insert(0, task);
                    }
                }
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
                WorkerEvent::TaskProgressUpdated { task_id, progress } => {
                    if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
                        t.progress = progress;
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
                    Ok(Some(info)) => {
                        self.update_notice_dismissed = false;
                        self.update_status = UpdateStatus::Available(info);
                    }
                    Ok(None) => {
                        self.update_status = UpdateStatus::UpToDate;
                    }
                    Err(_) => {
                        self.update_status = UpdateStatus::Idle;
                    }
                },
            }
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
                        url: clean_url,
                        format: self.preset_choice.to_format_selection(),
                    });
                } else {
                    let _ = self.cmd_tx.send(UiCommand::EnqueueDownloads {
                        urls: vec![clean_url],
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
    fn render_header_bar(&mut self, ui: &mut egui::Ui) {
        let tabs = [
            (ActiveTab::Queue, format!("Cola ({})", self.tasks.len())),
            (
                ActiveTab::History,
                format!("Historial ({})", self.history.len()),
            ),
            (ActiveTab::Settings, "Ajustes".to_string()),
        ];
        let pill_pad_x = 14.0;
        let pill_w = medir_control_segmentado(ui, &tabs, pill_pad_x);
        let pill_h = 28.0;
        let total_w = ui.available_width().max(320.0);
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, 32.0), Sense::hover());
        let left_rect = Rect::from_min_size(bar_rect.min, Vec2::new(260.0, bar_rect.height()));
        let mut left_ui = ui.child_ui(left_rect, Layout::left_to_right(Align::Center));
        pintar_marca_downrv(&mut left_ui);
        let ideal_left = bar_rect.center().x - pill_w * 0.5;
        let min_safe_left = bar_rect.left() + 264.0;
        let pill_x = ideal_left
            .max(min_safe_left)
            .min(bar_rect.right() - pill_w);
        let pill_y = bar_rect.center().y - pill_h * 0.5;
        let pill_rect = Rect::from_min_size(Pos2::new(pill_x, pill_y), Vec2::new(pill_w, pill_h));
        pintar_control_segmentado_en_rect(
            ui,
            "main_nav_segmented",
            pill_rect,
            &mut self.active_tab,
            &tabs,
            pill_pad_x,
        );
    }
    fn render_compact_input_card(&mut self, ui: &mut egui::Ui) {
        let engines_ready = self
            .binaries_status
            .as_ref()
            .map(|b| b.all_ready())
            .unwrap_or(false);
        let can_operate = engines_ready && self.config.accepted_terms;
        grupo().show(ui, |ui| {
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    let modes = [
                        (InputMode::SingleUrl, "URL única".to_string()),
                        (InputMode::BatchUrls, "Lista".to_string()),
                    ];
                    control_segmentado_inline(
                        ui,
                        "input_mode_segmented",
                        &mut self.input_mode,
                        &modes,
                        11.0,
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new("Calidad:").small().color(text_secondary()));
                    egui::ComboBox::from_id_source("compact_quality_combo")
                        .selected_text(self.preset_choice.label())
                        .width(142.0)
                        .show_ui(ui, |ui| {
                            for item in [
                                PresetChoice::BestMp4,
                                PresetChoice::Res2160p,
                                PresetChoice::Res1080p,
                                PresetChoice::Res720p,
                                PresetChoice::Res480p,
                                PresetChoice::AudioMp3,
                                PresetChoice::AudioM4a,
                            ] {
                                ui.selectable_value(&mut self.preset_choice, item, item.label());
                            }
                        });
                },
                |ui| {
                    if ui.button("Cambiar…").clicked() {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_directory(&self.config.output_dir)
                            .set_title("Seleccionar carpeta de salida")
                            .pick_folder()
                        {
                            self.config.output_dir = folder.clone();
                            self.draft_config.output_dir = folder;
                            let _ = self.cmd_tx.send(UiCommand::UpdateConfig(self.config.clone()));
                        }
                    }
                    let folder_name = self
                        .config
                        .output_dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("downRv");
                    let full_path = self.config.output_dir.to_string_lossy().to_string();
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!(
                                    "Carpeta: {}",
                                    truncate_text(folder_name, 18)
                                ))
                                .small()
                                .color(text_secondary()),
                            )
                            .frame(false),
                        )
                        .on_hover_text(format!("{}\n(Clic para abrir carpeta)", full_path))
                        .clicked()
                    {
                        open_in_file_explorer(None, &self.config.output_dir);
                    }
                },
            );
            linea_divisoria(ui);
            match self.input_mode {
                InputMode::SingleUrl => {
                    let has_url = !self.single_url_input.trim().is_empty();
                    let mut do_download = false;
                    let mut do_qualities = false;
                    let mut do_paste = false;
                    fila_acotada(ui, 30.0, Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(can_operate && has_url, boton_primario("Descargar"))
                            .clicked()
                        {
                            do_download = true;
                        }
                        if ui
                            .add_enabled(
                                can_operate && has_url && !self.analyzing_url,
                                egui::Button::new("Calidades"),
                            )
                            .on_hover_text("Consultar resoluciones y pistas de audio disponibles")
                            .clicked()
                        {
                            do_qualities = true;
                        }
                        if ui
                            .button("Pegar")
                            .on_hover_text("Pegar enlace desde el portapapeles")
                            .clicked()
                        {
                            do_paste = true;
                        }
                        let resp = ui.add_sized(
                            [ui.available_width(), 29.0],
                            egui::TextEdit::singleline(&mut self.single_url_input)
                                .hint_text("Enlace del video (https://...)")
                                .margin(egui::vec2(10.0, 5.0)),
                        );
                        if resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            && can_operate
                            && !self.single_url_input.trim().is_empty()
                        {
                            do_download = true;
                        }
                    });
                    if do_paste {
                        if let Some(clip) = read_clipboard_text() {
                            self.single_url_input = clip;
                            self.status_banner = None;
                        } else {
                            self.status_banner = Some((
                                true,
                                "No hay ningún enlace en el portapapeles.".to_string(),
                            ));
                        }
                    }
                    if do_qualities {
                        match validate_single_url(&self.single_url_input) {
                            Ok(clean_url) => {
                                self.analyzing_url = true;
                                self.status_banner = None;
                                let _ = self.cmd_tx.send(UiCommand::AnalyzeUrl { url: clean_url });
                            }
                            Err(err) => {
                                self.status_banner =
                                    Some((true, format!("Enlace inválido: {}", err)));
                            }
                        }
                    }
                    if do_download {
                        self.enqueue_single_url();
                    }
                    if self.analyzing_url {
                        fila_acotada(ui, 20.0, Layout::left_to_right(Align::Center), |ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Consultando calidades disponibles…")
                                    .small()
                                    .color(text_secondary()),
                            );
                        });
                    }
                }
                InputMode::BatchUrls => {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.batch_urls_input)
                            .hint_text("Pega varios enlaces (uno por línea)…")
                            .desired_rows(3)
                            .margin(egui::vec2(10.0, 6.0))
                            .desired_width(f32::INFINITY),
                    );
                    let has_urls = !self.batch_urls_input.trim().is_empty();
                    let mut batch_submit = false;
                    fila_izquierda_derecha(
                        ui,
                        28.0,
                        |ui| {
                            if ui.button("Pegar").clicked() {
                                if let Some(clip) = read_clipboard_text() {
                                    if !self.batch_urls_input.is_empty()
                                        && !self.batch_urls_input.ends_with('\n')
                                    {
                                        self.batch_urls_input.push('\n');
                                    }
                                    self.batch_urls_input.push_str(&clip);
                                }
                            }
                            if ui
                                .add_enabled(has_urls, egui::Button::new("Limpiar"))
                                .clicked()
                            {
                                self.batch_urls_input.clear();
                            }
                        },
                        |ui| {
                            if ui
                                .add_enabled(can_operate && has_urls, boton_primario("Descargar"))
                                .clicked()
                            {
                                batch_submit = true;
                            }
                        },
                    );
                    if batch_submit {
                        let batch = validate_url_batch(&self.batch_urls_input);
                        if !batch.valid_urls.is_empty() {
                            let count = batch.valid_urls.len();
                            let _ = self.cmd_tx.send(UiCommand::EnqueueDownloads {
                                urls: batch.valid_urls,
                                format: self.preset_choice.to_format_selection(),
                                known_title: None,
                                group: None,
                                output_dir: None,
                            });
                            if batch.rejected.is_empty() {
                                self.batch_urls_input.clear();
                                self.status_banner = Some((
                                    false,
                                    format!("{} descarga(s) añadidas a la cola.", count),
                                ));
                            } else {
                                let err = &batch.rejected[0];
                                self.status_banner = Some((
                                    true,
                                    format!(
                                        "Añadidas {}; {} omitidas (línea {}: {}).",
                                        count,
                                        batch.rejected.len(),
                                        err.0,
                                        err.2
                                    ),
                                ));
                            }
                        } else if let Some(err) = batch.rejected.first() {
                            self.status_banner = Some((
                                true,
                                format!("Enlace inválido en línea {}: {}", err.0, err.2),
                            ));
                        }
                    }
                }
            }
        });
    }
    fn render_queue_section(&mut self, ui: &mut egui::Ui) {
        let s = crate::ui::i18n::S::new(self.config.language);
        let has_completed = self
            .tasks
            .iter()
            .any(|t| !t.status.is_unfinished());
        let _active = self.tasks.iter().filter(|t| matches!(t.status, TaskStatus::Downloading|TaskStatus::Analyzing|TaskStatus::Merging|TaskStatus::Pending)).count();
        let done = self.tasks.iter().filter(|t| matches!(t.status, TaskStatus::Completed)).count();
        let total = self.tasks.len();
        let title = if total == 0 { s.queue().to_string() } else { format!("{}  •  {} {} / {} {}", s.queue(), done, s.of(), total, "total") };
        fila_izquierda_derecha(
            ui,
            26.0,
            |ui| {
                titulo_seccion(ui, &title);
            },
            |ui| {
                if has_completed && ui.small_button(if s.is_es(){"Borrar completadas"} else {"Clear completed"}).clicked() {
                    self.tasks.retain(|t| t.status.is_unfinished());
                }
            },
        );
        if self.tasks.is_empty() {
            grupo().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(s.no_downloads())
                            .size(14.5)
                            .strong()
                            .color(text_primary()),
                    );
                    ui.label(
                        RichText::new(s.no_downloads_hint())
                            .small()
                            .color(text_secondary()),
                    );
                    ui.add_space(16.0);
                });
            });
            return;
        }
        let mut card_action: Option<QueueCardAction> = None;
        let fallback_out_dir = self.config.output_dir.clone();
        let mut last_group: Option<String> = None;
        for task in &self.tasks {
            if task.group != last_group {
                if let Some(g) = &task.group {
                    let total_g = self.tasks.iter().filter(|t| t.group.as_ref()==Some(g)).count();
                    let done_g = self.tasks.iter().filter(|t| t.group.as_ref()==Some(g) && matches!(t.status, TaskStatus::Completed)).count();
                    let pending_g = total_g.saturating_sub(done_g);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(g.clone()).strong().color(text_primary()));
                        ui.label(RichText::new(format!("• {} {}  ({} {})", pending_g, s.remaining(), total_g, s.playlist_items())).small().color(text_secondary()));
                    });
                    ui.add_space(2.0);
                }
                last_group = task.group.clone();
            }
            grupo().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 7.0;
                fila_izquierda_derecha(
                    ui,
                    27.0,
                    |ui| {
                        render_status_pill_lang(ui, &task.status, self.config.language);
                        let short_title = truncate_text(&task.title, 62);
                        let r = ui.label(
                            RichText::new(short_title)
                                .strong()
                                .size(13.5)
                                .color(text_primary()),
                        );
                        if task.title.chars().count() > 62 {
                            r.on_hover_text(&task.title);
                        }
                    },
                    |ui| match &task.status {
                        TaskStatus::Pending | TaskStatus::Analyzing | TaskStatus::Downloading => {
                            if ui.add(boton_destructivo(s.cancel())).clicked() {
                                card_action = Some(QueueCardAction::Cancel(task.id));
                            }
                            if ui.button(s.pause()).clicked() {
                                card_action = Some(QueueCardAction::Pause(task.id));
                            }
                        }
                        TaskStatus::Paused => {
                            if ui.add(boton_destructivo(s.cancel())).clicked() {
                                card_action = Some(QueueCardAction::Cancel(task.id));
                            }
                            if ui.add(boton_primario(s.resume())).clicked() {
                                card_action = Some(QueueCardAction::Resume(task.id));
                            }
                        }
                        TaskStatus::Merging => {
                            if ui.add(boton_destructivo(s.cancel())).clicked() {
                                card_action = Some(QueueCardAction::Cancel(task.id));
                            }
                        }
                        TaskStatus::Completed => {
                            if let Some(p) = &task.output_path {
                                if p.is_file() && ui.button(s.play()).clicked() {
                                    play_media_file(p);
                                }
                            }
                            if ui.button(if s.is_es(){"Mostrar en carpeta"} else {"Show in folder"}).clicked() {
                                open_in_file_explorer(
                                    task.output_path.as_deref(),
                                    &fallback_out_dir,
                                );
                            }
                        }
                        TaskStatus::Cancelled | TaskStatus::Failed(_) => {}
                    },
                );
                let (fraction, bar_color) = match &task.status {
                    TaskStatus::Completed => (1.0, color_ok()),
                    TaskStatus::Failed(_) => (1.0, color_err()),
                    TaskStatus::Merging => (0.98, color_warn()),
                    TaskStatus::Paused => (
                        (task.progress.percent / 100.0).clamp(0.02, 1.0),
                        color_warn(),
                    ),
                    TaskStatus::Cancelled => (
                        (task.progress.percent / 100.0).clamp(0.0, 1.0),
                        hairline_color(),
                    ),
                    _ => ((task.progress.percent / 100.0).clamp(0.0, 1.0), accent()),
                };
                barra_progreso(ui, fraction, bar_color);
                fila_izquierda_derecha(
                    ui,
                    18.0,
                    |ui| {
                        let fmt_short = short_format_badge(&task.format_selection);
                        match &task.status {
                            TaskStatus::Downloading => {
                                let info = format!(
                                    "{:.1}% • {} • Resta {} • {}",
                                    task.progress.percent,
                                    task.progress.speed,
                                    task.progress.eta,
                                    fmt_short
                                );
                                ui.label(RichText::new(info).small().color(text_secondary()));
                            }
                            TaskStatus::Paused => {
                                let info = format!(
                                    "{:.1}% • {} • {}",
                                    task.progress.percent, s.paused(), fmt_short
                                );
                                ui.label(RichText::new(info).small().color(color_warn()));
                            }
                            TaskStatus::Analyzing => {
                                ui.label(
                                    RichText::new(format!("{} • {}", if s.is_es(){"Obteniendo datos…"} else {"Fetching info…"}, fmt_short))
                                        .small()
                                        .color(text_secondary()),
                                );
                            }
                            TaskStatus::Merging => {
                                ui.label(
                                    RichText::new(format!(
                                        "Combinando audio y video… • {}",
                                        fmt_short
                                    ))
                                    .small()
                                    .color(text_secondary()),
                                );
                            }
                            TaskStatus::Pending => {
                                ui.label(
                                    RichText::new(format!(
                                        "En espera ({}) • {}",
                                        task.created_at, fmt_short
                                    ))
                                    .small()
                                    .color(text_secondary()),
                                );
                            }
                            TaskStatus::Completed => {
                                ui.label(
                                    RichText::new(format!("100% • Completado • {}", fmt_short))
                                        .small()
                                        .color(text_secondary()),
                                );
                            }
                            TaskStatus::Cancelled => {
                                ui.label(
                                    RichText::new(format!("Cancelado • {}", fmt_short))
                                        .small()
                                        .color(text_secondary()),
                                );
                            }
                            TaskStatus::Failed(err) => {
                                let clean_err = truncate_text(err, 82);
                                let r = ui.label(
                                    RichText::new(format!("{} • {}", clean_err, fmt_short))
                                        .small()
                                        .color(color_err()),
                                );
                                if err.chars().count() > 82 {
                                    r.on_hover_text(err);
                                }
                            }
                        }
                    },
                    |ui| {
                        let short_url = truncate_text(&task.url, 44);
                        ui.label(RichText::new(short_url).small().color(text_secondary()))
                            .on_hover_text(&task.url);
                    },
                );
            });
        }
        if let Some(action) = card_action {
            let cmd = match action {
                QueueCardAction::Pause(id) => UiCommand::PauseTask { task_id: id },
                QueueCardAction::Resume(id) => UiCommand::ResumeTask { task_id: id },
                QueueCardAction::Cancel(id) => UiCommand::CancelTask { task_id: id },
            };
            let _ = self.cmd_tx.send(cmd);
        }
    }
    fn render_history_section(&mut self, ui: &mut egui::Ui) {
        fila_izquierda_derecha(
            ui,
            28.0,
            |ui| {
                ui.label(
                    RichText::new(format!("{} elemento(s)", self.history.len()))
                        .small()
                        .strong()
                        .color(text_secondary()),
                );
            },
            |ui| {
                if !self.history.is_empty()
                    && ui.add(boton_destructivo("Vaciar historial")).clicked()
                {
                    let _ = self.cmd_tx.send(UiCommand::ClearHistory);
                }
            },
        );
        if self.history.is_empty() {
            grupo().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(22.0);
                    ui.label(
                        RichText::new("Tus descargas completadas aparecerán aquí")
                            .size(15.0)
                            .strong()
                            .color(text_primary()),
                    );
                    ui.label(
                        RichText::new("El historial se guarda localmente de forma automática.")
                            .small()
                            .color(text_secondary()),
                    );
                    ui.add_space(22.0);
                });
            });
            return;
        }
        let fallback_dir = self.config.output_dir.clone();
        let count = self.history.len();
        grupo().show(ui, |ui| {
            for (idx, rec) in self.history.iter().enumerate() {
                fila_izquierda_derecha(
                    ui,
                    26.0,
                    |ui| {
                        let accent = match rec.status.as_str() {
                            "Completado" => color_ok(),
                            "Error" => color_err(),
                            _ => color_warn(),
                        };
                        render_custom_pill(ui, &rec.status, accent);
                        let short_title = truncate_text(&rec.title, 58);
                        let r = ui.label(RichText::new(short_title).strong());
                        if rec.title.chars().count() > 58 {
                            r.on_hover_text(&rec.title);
                        }
                    },
                    |ui| {
                        if let Some(path_str) = &rec.output_path {
                            let p = PathBuf::from(path_str);
                            if p.is_file() && ui.small_button("Reproducir").clicked() {
                                play_media_file(&p);
                            }
                            if ui.small_button("Mostrar en carpeta").clicked() {
                                open_in_file_explorer(Some(&p), &fallback_dir);
                            }
                        }
                        ui.label(
                            RichText::new(&rec.finished_at)
                                .small()
                                .color(text_secondary()),
                        );
                    },
                );
                let detail = rec
                    .output_path
                    .as_deref()
                    .or(rec.error_message.as_deref())
                    .unwrap_or(&rec.url);
                ui.label(
                    RichText::new(format!(
                        "{} • {}",
                        rec.format_label,
                        truncate_text(detail, 86)
                    ))
                    .small()
                    .color(text_secondary()),
                )
                .on_hover_text(detail);
                if idx + 1 < count {
                    linea_divisoria(ui);
                }
            }
        });
    }
    fn render_settings_section(&mut self, ui: &mut egui::Ui) {
        let s = crate::ui::i18n::S::new(self.config.language);
        titulo_seccion(ui, s.appearance());
        grupo().show(ui, |ui| {
            let mut commit_now = false;
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| { ui.label(s.theme()); },
                |ui| {
                    let mut chosen = self.draft_config.theme_mode;
                    let lang = self.config.language;
                    egui::ComboBox::from_id_source("settings_theme_combo")
                        .selected_text(chosen.label(lang))
                        .width(140.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut chosen, crate::config::ThemeMode::Dark, crate::config::ThemeMode::Dark.label(lang));
                            ui.selectable_value(&mut chosen, crate::config::ThemeMode::Light, crate::config::ThemeMode::Light.label(lang));
                            ui.selectable_value(&mut chosen, crate::config::ThemeMode::System, crate::config::ThemeMode::System.label(lang));
                        });
                    if chosen != self.draft_config.theme_mode {
                        self.draft_config.theme_mode = chosen;
                        set_theme_mode(chosen);
                        aplicar_tema(ui.ctx());
                        commit_now = true;
                    }
                },
            );
            ui.add_space(6.0);
            linea_divisoria(ui);
            ui.add_space(6.0);
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| { ui.label(s.language()); },
                |ui| {
                    let mut lang = self.draft_config.language;
                    egui::ComboBox::from_id_source("settings_lang_combo")
                        .selected_text(lang.label())
                        .width(140.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut lang, crate::config::Language::Es, crate::config::Language::Es.label());
                            ui.selectable_value(&mut lang, crate::config::Language::En, crate::config::Language::En.label());
                        });
                    if lang != self.draft_config.language {
                        self.draft_config.language = lang;
                        commit_now = true;
                    }
                },
            );
            if commit_now { self.commit_draft_config(); }
        });
        ui.add_space(8.0);
        let s = crate::ui::i18n::S::new(self.config.language);
        titulo_seccion(ui, s.updates());
        grupo().show(ui, |ui| {
            let mut commit_now = false;
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    ui.label("Buscar actualizaciones al iniciar");
                },
                |ui| {
                    if ui
                        .checkbox(
                            &mut self.draft_config.check_updates_on_start,
                            "",
                        )
                        .changed()
                    {
                        commit_now = true;
                    }
                },
            );
            linea_divisoria(ui);
            let status_txt = match &self.update_status {
                UpdateStatus::Idle => "Sin comprobar".to_string(),
                UpdateStatus::Checking => "Buscando...".to_string(),
                UpdateStatus::UpToDate => "Estás en la última versión".to_string(),
                UpdateStatus::Available(info) => {
                    format!("Nueva versión disponible (v{})", info.version)
                }
            };
            let col = match &self.update_status {
                UpdateStatus::Available(_) => color_warn(),
                _ => text_secondary(),
            };
            let checking = self.update_status == UpdateStatus::Checking;
            let release_url = match &self.update_status {
                UpdateStatus::Available(info) => Some(info.html_url.clone()),
                _ => None,
            };
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    ui.label(RichText::new(status_txt).small().color(col));
                },
                |ui| {
                    if ui.add_enabled(!checking, egui::Button::new("Buscar actualizaciones")).clicked() {
                        self.update_status = UpdateStatus::Checking;
                        self.update_notice_dismissed = false;
                        let _ = self.cmd_tx.send(UiCommand::CheckForUpdates);
                    }
                    if let Some(url) = release_url {
                        ui.add_space(4.0);
                        if ui.small_button("Ver release").clicked() {
                            open_release_page(&url);
                        }
                    }
                },
            );
            if commit_now {
                self.commit_draft_config();
            }
        });
        ui.add_space(8.0);
        titulo_seccion(ui, "Almacenamiento y Nombres");
        grupo().show(ui, |ui| {
            let mut commit_now = false;
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    ui.label("Carpeta de salida");
                },
                |ui| {
                    if ui.button("Cambiar…").clicked() {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_directory(&self.draft_config.output_dir)
                            .set_title("Seleccionar carpeta de descargas")
                            .pick_folder()
                        {
                            self.draft_config.output_dir = folder;
                            commit_now = true;
                        }
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(self.draft_config.output_dir.to_string_lossy())
                            .small()
                            .color(text_secondary()),
                    );
                },
            );
            linea_divisoria(ui);
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    ui.label("Nombre de archivo");
                },
                |ui| {
                    let current =
                        NamingPreset::from_template(&self.draft_config.filename_template);
                    let mut chosen = current;
                    egui::ComboBox::from_id_source("settings_naming_combo")
                        .selected_text(chosen.label())
                        .width(210.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut chosen,
                                    NamingPreset::TitleOnly,
                                    NamingPreset::TitleOnly.label(),
                                )
                                .clicked()
                            {
                                self.draft_config.filename_template = TPL_TITLE_ONLY.to_string();
                                commit_now = true;
                            }
                            if ui
                                .selectable_value(
                                    &mut chosen,
                                    NamingPreset::TitleAndId,
                                    NamingPreset::TitleAndId.label(),
                                )
                                .clicked()
                            {
                                self.draft_config.filename_template = TPL_TITLE_ID.to_string();
                                commit_now = true;
                            }
                            if ui
                                .selectable_value(
                                    &mut chosen,
                                    NamingPreset::AuthorAndTitle,
                                    NamingPreset::AuthorAndTitle.label(),
                                )
                                .clicked()
                            {
                                self.draft_config.filename_template = TPL_AUTHOR_TITLE.to_string();
                                commit_now = true;
                            }
                            ui.selectable_value(
                                &mut chosen,
                                NamingPreset::Custom,
                                NamingPreset::Custom.label(),
                            );
                        });
                },
            );
            linea_divisoria(ui);
            egui::CollapsingHeader::new(
                RichText::new("Avanzado").small().color(text_secondary()),
            )
            .default_open(false)
            .show(ui, |ui| {
                fila_acotada(ui, 28.0, Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Restaurar").clicked() {
                        self.draft_config.filename_template = TPL_TITLE_ID.to_string();
                        commit_now = true;
                    }
                    let resp = ui.add_sized(
                        [ui.available_width(), 27.0],
                        egui::TextEdit::singleline(&mut self.draft_config.filename_template)
                            .margin(egui::vec2(8.0, 4.0)),
                    );
                    if resp.lost_focus() {
                        commit_now = true;
                    }
                });
                ui.label(
                    RichText::new(format!(
                        "Plantilla segura: {}",
                        sanitize_filename_template(&self.draft_config.filename_template)
                    ))
                    .small()
                    .color(text_secondary()),
                );
            });
            if commit_now {
                self.commit_draft_config();
            }
        });
        titulo_seccion(ui, "Rendimiento y Límites");
        grupo().show(ui, |ui| {
            let mut auto_save = false;
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    ui.label("Descargas simultáneas");
                },
                |ui| {
                    if ui
                        .add(
                            egui::Slider::new(
                                &mut self.draft_config.max_concurrent_downloads,
                                1..=6,
                            )
                            .suffix(" activas"),
                        )
                        .drag_stopped()
                    {
                        auto_save = true;
                    }
                },
            );
            linea_divisoria(ui);
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    ui.label("Tamaño máximo");
                },
                |ui| {
                    if ui
                        .add(
                            egui::Slider::new(
                                &mut self.draft_config.max_filesize_mb,
                                50..=20_480,
                            )
                            .suffix(" MB"),
                        )
                        .drag_stopped()
                    {
                        auto_save = true;
                    }
                },
            );
            linea_divisoria(ui);
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    ui.label("Tiempo límite");
                },
                |ui| {
                    if ui
                        .add(
                            egui::Slider::new(
                                &mut self.draft_config.download_timeout_secs,
                                60..=14_400,
                            )
                            .suffix(" s"),
                        )
                        .drag_stopped()
                    {
                        auto_save = true;
                    }
                },
            );
            linea_divisoria(ui);
            fila_izquierda_derecha(
                ui,
                26.0,
                |ui| {
                    ui.label("Limpieza automática de archivos parciales (.part / .ytdl)");
                },
                |ui| {
                    if ui
                        .checkbox(&mut self.draft_config.auto_cleanup_part_files, "")
                        .changed()
                    {
                        auto_save = true;
                    }
                },
            );
            if auto_save {
                self.commit_draft_config();
            } else if self.draft_has_changes() {
                linea_divisoria(ui);
                fila_acotada(ui, 28.0, Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(boton_primario("Aplicar cambios")).clicked() {
                        self.commit_draft_config();
                    }
                });
            }
        });
        titulo_seccion(ui, "Componentes y Mantenimiento");
        grupo().show(ui, |ui| {
            let (yt_ok, yt_ver, yt_path, ff_ok, ff_ver, ff_path) =
                if let Some(b) = &self.binaries_status {
                    (
                        b.yt_dlp_ok,
                        b.yt_dlp_version.clone(),
                        b.yt_dlp_path.clone(),
                        b.ffmpeg_ok,
                        b.ffmpeg_version.clone(),
                        b.ffmpeg_path.clone(),
                    )
                } else {
                    (
                        false,
                        None,
                        self.config.yt_dlp_path.clone(),
                        false,
                        None,
                        self.config.ffmpeg_path.clone(),
                    )
                };
            let mut path_changed = false;
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    ui.label("yt-dlp")
                        .on_hover_text(format!("Ruta: {}", yt_path.display()));
                },
                |ui| {
                    if ui.small_button("Elegir…").clicked() {
                        if let Some(picked) = rfd::FileDialog::new()
                            .add_filter("Ejecutable", &["exe"])
                            .set_title("Seleccionar yt-dlp.exe")
                            .pick_file()
                        {
                            self.draft_config.yt_dlp_path = picked;
                            path_changed = true;
                        }
                    }
                    if let Some(ver) = yt_ver {
                        render_custom_pill(ui, &format!("v{}", ver), color_ok());
                    } else {
                        render_custom_pill(ui, "No instalado", color_warn());
                    }
                },
            );
            linea_divisoria(ui);
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    ui.label("ffmpeg")
                        .on_hover_text(format!("Ruta: {}", ff_path.display()));
                },
                |ui| {
                    if ui.small_button("Elegir…").clicked() {
                        if let Some(picked) = rfd::FileDialog::new()
                            .add_filter("Ejecutable", &["exe"])
                            .set_title("Seleccionar ffmpeg.exe")
                            .pick_file()
                        {
                            self.draft_config.ffmpeg_path = picked;
                            path_changed = true;
                        }
                    }
                    if let Some(ver) = ff_ver {
                        render_custom_pill(ui, &truncate_text(&ver, 26), color_ok());
                    } else {
                        render_custom_pill(ui, "No instalado", color_warn());
                    }
                },
            );
            if path_changed {
                self.commit_draft_config();
            }
            linea_divisoria(ui);
            let is_installing = self.installing_binaries;
            let mut req_update_engines = false;
            let mut req_cleanup = false;
            let mut req_verify = false;
            let mut req_remove_modal = false;
            fila_izquierda_derecha(
                ui,
                28.0,
                |ui| {
                    if ui
                        .add_enabled(!is_installing, egui::Button::new("Actualizar motores"))
                        .on_hover_text("Descarga oficial verificada con SHA-256")
                        .clicked()
                    {
                        req_update_engines = true;
                    }
                    if ui.button("Limpiar temporales").clicked() {
                        req_cleanup = true;
                    }
                    if ui.button("Verificar").clicked() {
                        req_verify = true;
                    }
                },
                |ui| {
                    if ui
                        .add_enabled(
                            (yt_ok || ff_ok) && !is_installing,
                            boton_destructivo("Eliminar yt-dlp…"),
                        )
                        .clicked()
                    {
                        req_remove_modal = true;
                    }
                },
            );
            if req_update_engines {
                self.installing_binaries = true;
                self.onboarding_error = None;
                self.install_progress_fraction = 0.03;
                self.install_progress_stage = "Descargando...".to_string();
                let _ = self.cmd_tx.send(UiCommand::InstallMissingBinaries {
                    install_ytdlp: true,
                    install_ffmpeg: true,
                });
            }
            if req_cleanup {
                let _ = self.cmd_tx.send(UiCommand::CleanupOrphansNow);
            }
            if req_verify {
                let _ = self.cmd_tx.send(UiCommand::VerifyBinaries);
            }
            if req_remove_modal {
                self.remove_also_ffmpeg = false;
                self.show_remove_engines_modal = true;
            }
        });
        titulo_seccion(ui, "Zona de Peligro");
        grupo().show(ui, |ui| {
            fila_izquierda_derecha(
                ui,
                34.0,
                |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new("Desinstalar downRv").strong());
                        ui.label(
                            RichText::new(
                                "Elimina la aplicación conservando tus archivos en Descargas.",
                            )
                            .small()
                            .color(text_secondary()),
                        );
                    });
                },
                |ui| {
                    if ui.add(boton_destructivo("Desinstalar downRv…")).clicked() {
                        self.uninstall_remove_binaries = true;
                        self.uninstall_remove_appdata = true;
                        self.show_uninstall_modal = true;
                    }
                },
            );
        });
    }
    fn render_engine_onboarding_sheet(&mut self, ctx: &egui::Context) {
        if !self.config.accepted_terms
            || self.show_remove_engines_modal
            || self.show_uninstall_modal
        {
            return;
        }
        let Some(status) = self.binaries_status.clone() else {
            return;
        };
        let missing_any = !status.all_ready();
        let visible = (missing_any && !self.onboarding_dismissed)
            || self.installing_binaries
            || self.onboarding_error.is_some()
            || self.onboarding_completed_ack;
        if !visible {
            return;
        }
        egui::Area::new(egui::Id::new("onboarding_backdrop"))
            .fixed_pos(egui::pos2(0.0, 0.0))
            .order(egui::Order::Middle)
            .interactable(true)
            .show(ctx, |ui| {
                let rect = ctx.screen_rect();
                ui.allocate_rect(rect, Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(145));
            });
        let title = if self.installing_binaries {
            "Preparando downRv"
        } else if self.onboarding_completed_ack && status.all_ready() {
            "Listo"
        } else {
            "Falta un componente"
        };
        egui::Area::new(egui::Id::new("onboarding_sheet"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                hoja_modal().show(ui, |ui| {
                    ui.set_width(450.0);
                    ui.label(RichText::new(title).size(17.5).strong());
                    let need_yt = !status.yt_dlp_ok;
                    let need_ff = !status.ffmpeg_ok;
                    if self.onboarding_completed_ack
                        && status.all_ready()
                        && !self.installing_binaries
                    {
                        ui.label(
                            RichText::new(
                                "Los componentes multimedia fueron verificados (SHA-256) y están listos.",
                            )
                            .color(text_secondary()),
                        );
                        barra_progreso(ui, 1.0, color_ok());
                        ui.label(RichText::new("Listo").small().strong().color(color_ok()));
                        fila_acotada(ui, 30.0, Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(boton_primario("Continuar").capsule()).clicked() {
                                self.onboarding_completed_ack = false;
                            }
                        });
                        return;
                    }
                    ui.label(
                        RichText::new(
                            "downRv requiere yt-dlp y ffmpeg para descargar y fusionar video y audio. Se obtienen desde su fuente oficial con verificación de integridad SHA-256.",
                        )
                        .color(text_secondary()),
                    );
                    ui.horizontal(|ui| {
                        render_custom_pill(
                            ui,
                            if status.yt_dlp_ok {
                                "yt-dlp: Listo"
                            } else {
                                "yt-dlp: Pendiente"
                            },
                            if status.yt_dlp_ok {
                                color_ok()
                            } else {
                                color_warn()
                            },
                        );
                        render_custom_pill(
                            ui,
                            if status.ffmpeg_ok {
                                "ffmpeg: Listo"
                            } else {
                                "ffmpeg: Pendiente"
                            },
                            if status.ffmpeg_ok {
                                color_ok()
                            } else {
                                color_warn()
                            },
                        );
                    });
                    if self.installing_binaries {
                        barra_progreso(ui, self.install_progress_fraction, accent());
                        let stage = if self.install_progress_stage.is_empty() {
                            "Descargando..."
                        } else {
                            &self.install_progress_stage
                        };
                        fila_izquierda_derecha(
                            ui,
                            20.0,
                            |ui| {
                                ui.spinner();
                                ui.label(RichText::new(stage).small().color(text_primary()));
                            },
                            |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{:.0}%",
                                        self.install_progress_fraction * 100.0
                                    ))
                                    .small()
                                    .color(text_secondary()),
                                );
                            },
                        );
                    }
                    if let Some(err) = &self.onboarding_error {
                        egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(0xFF, 0x45, 0x3A, 22))
                            .stroke(egui::Stroke::new(
                                0.75_f32,
                                Color32::from_rgba_unmultiplied(0xFF, 0x45, 0x3A, 90),
                            ))
                            .rounding(egui::Rounding::same(8.0))
                            .inner_margin(Margin::same(10.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(truncate_text(err, 170))
                                        .small()
                                        .color(color_err()),
                                );
                            });
                    }
                    ui.horizontal(|ui| {
                        let primary_txt = if self.onboarding_error.is_some() {
                            "Reintentar"
                        } else {
                            "Instalar automáticamente"
                        };
                        if ui
                            .add_enabled(
                                !self.installing_binaries,
                                boton_primario(primary_txt).capsule(),
                            )
                            .clicked()
                        {
                            self.installing_binaries = true;
                            self.onboarding_error = None;
                            self.onboarding_completed_ack = false;
                            self.install_progress_fraction = 0.03;
                            self.install_progress_stage = "Descargando...".to_string();
                            let _ = self.cmd_tx.send(UiCommand::InstallMissingBinaries {
                                install_ytdlp: need_yt || !need_ff,
                                install_ffmpeg: need_ff,
                            });
                        }
                        if ui
                            .add_enabled(
                                !self.installing_binaries,
                                egui::Button::new("Elegir archivo…"),
                            )
                            .clicked()
                        {
                            let mut picked_any = false;
                            if need_yt {
                                if let Some(picked) = rfd::FileDialog::new()
                                    .add_filter("Ejecutable", &["exe"])
                                    .set_title("Elegir yt-dlp.exe")
                                    .pick_file()
                                {
                                    self.config.yt_dlp_path = picked.clone();
                                    self.draft_config.yt_dlp_path = picked;
                                    picked_any = true;
                                }
                            } else if need_ff {
                                if let Some(picked) = rfd::FileDialog::new()
                                    .add_filter("Ejecutable", &["exe"])
                                    .set_title("Elegir ffmpeg.exe")
                                    .pick_file()
                                {
                                    self.config.ffmpeg_path = picked.clone();
                                    self.draft_config.ffmpeg_path = picked;
                                    picked_any = true;
                                }
                            }
                            if picked_any {
                                self.onboarding_error = None;
                                let _ =
                                    self.cmd_tx.send(UiCommand::UpdateConfig(self.config.clone()));
                            } else {
                                self.onboarding_dismissed = true;
                                self.active_tab = ActiveTab::Settings;
                            }
                        }
                    });
                });
            });
    }
    fn render_remove_engines_sheet(&mut self, ctx: &egui::Context) {
        if !self.show_remove_engines_modal {
            return;
        }
        egui::Area::new(egui::Id::new("remove_engines_backdrop"))
            .fixed_pos(egui::pos2(0.0, 0.0))
            .order(egui::Order::Middle)
            .interactable(true)
            .show(ctx, |ui| {
                let rect = ctx.screen_rect();
                ui.allocate_rect(rect, Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
            });
        let unfinished_count = self
            .tasks
            .iter()
            .filter(|t| t.status.is_unfinished())
            .count();
        egui::Area::new(egui::Id::new("remove_engines_sheet"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                hoja_modal().show(ui, |ui| {
                    ui.set_width(440.0);
                    ui.label(RichText::new("¿Eliminar yt-dlp?").size(17.5).strong());
                    ui.label(
                        RichText::new(
                            "Se borrará el binario descargado en AppData\\Local\\downRv. Las descargas dejarán de funcionar hasta volver a instalarlo.",
                        )
                        .color(text_secondary()),
                    );
                    ui.checkbox(
                        &mut self.remove_also_ffmpeg,
                        "Eliminar también ffmpeg (procesador multimedia)",
                    );
                    if unfinished_count > 0 {
                        ui.label(
                            RichText::new(format!(
                                "Las {} tarea(s) en curso o en pausa se cancelarán de forma segura.",
                                unfinished_count
                            ))
                            .small()
                            .color(color_warn()),
                        );
                    }
                    fila_acotada(ui, 30.0, Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(boton_destructivo("Eliminar")).clicked() {
                            self.show_remove_engines_modal = false;
                            let _ = self.cmd_tx.send(UiCommand::RemoveManagedBinaries {
                                remove_ytdlp: true,
                                remove_ffmpeg: self.remove_also_ffmpeg,
                            });
                        }
                        if ui.button("Cancelar").clicked() {
                            self.show_remove_engines_modal = false;
                        }
                    });
                });
            });
    }
    fn render_uninstall_sheet(&mut self, ctx: &egui::Context) {
        if !self.show_uninstall_modal {
            return;
        }
        egui::Area::new(egui::Id::new("uninstall_backdrop"))
            .fixed_pos(egui::pos2(0.0, 0.0))
            .order(egui::Order::Middle)
            .interactable(true)
            .show(ctx, |ui| {
                let rect = ctx.screen_rect();
                ui.allocate_rect(rect, Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(155));
            });
        let has_uninstaller = detect_registered_uninstaller().is_some();
        egui::Area::new(egui::Id::new("uninstall_sheet"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                hoja_modal().show(ui, |ui| {
                    ui.set_width(460.0);
                    ui.label(RichText::new("¿Desinstalar downRv?").size(17.5).strong());
                    let mode_desc = if has_uninstaller {
                        "Se iniciará el desinstalador registrado del sistema al cerrar la aplicación."
                    } else {
                        "Se cerrará downRv y se eliminarán de forma segura los datos seleccionados."
                    };
                    ui.label(RichText::new(mode_desc).color(text_secondary()));
                    egui::Frame::none()
                        .fill(bg_elevated())
                        .rounding(egui::Rounding::same(8.0))
                        .inner_margin(Margin::same(11.0))
                        .show(ui, |ui| {
                            ui.checkbox(
                                &mut self.uninstall_remove_binaries,
                                "Eliminar también yt-dlp y ffmpeg",
                            );
                            ui.checkbox(
                                &mut self.uninstall_remove_appdata,
                                "Eliminar historial y configuración en AppData",
                            );
                        });
                    ui.label(
                        RichText::new(format!(
                            "Tus descargas en «{}» nunca serán borradas.",
                            self.config.output_dir.display()
                        ))
                        .small()
                        .color(color_ok()),
                    );
                    fila_acotada(ui, 30.0, Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(boton_destructivo("Desinstalar ahora")).clicked() {
                            self.show_uninstall_modal = false;
                            let opts = UninstallOptions {
                                remove_binaries: self.uninstall_remove_binaries,
                                remove_appdata: self.uninstall_remove_appdata,
                            };
                            let _ = self.cmd_tx.send(UiCommand::Shutdown);
                            match launch_windows_uninstall(&self.config, opts) {
                                Ok(()) => {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                Err(err) => {
                                    self.status_banner = Some((
                                        true,
                                        format!("No se pudo iniciar la desinstalación: {}", err),
                                    ));
                                }
                            }
                        }
                        if ui.button("Cancelar").clicked() {
                            self.show_uninstall_modal = false;
                        }
                    });
                });
            });
    }
    fn render_legal_sheet(&mut self, ctx: &egui::Context) {
        let first_time = !self.config.accepted_terms;
        if !first_time && !self.show_legal_modal {
            return;
        }
        egui::Area::new(egui::Id::new("legal_backdrop"))
            .fixed_pos(egui::pos2(0.0, 0.0))
            .order(egui::Order::Middle)
            .interactable(true)
            .show(ctx, |ui| {
                let rect = ctx.screen_rect();
                ui.allocate_rect(rect, Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
            });
        let title = if first_time {
            "Bienvenido a downRv"
        } else {
            "Aviso legal"
        };
        egui::Area::new(egui::Id::new("legal_sheet"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                hoja_modal().show(ui, |ui| {
                    ui.set_width(470.0);
                    ui.label(RichText::new(title).size(17.5).strong());
                    ui.label(
                        RichText::new(
                            "Utiliza downRv únicamente para contenido propio, de dominio público, bajo licencias abiertas o con autorización expresa del titular.",
                        )
                        .color(text_secondary()),
                    );
                    egui::CollapsingHeader::new(
                        RichText::new("Detalles legales")
                            .small()
                            .color(text_secondary()),
                    )
                    .default_open(!first_time)
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .fill(bg_elevated())
                            .rounding(egui::Rounding::same(8.0))
                            .inner_margin(Margin::same(10.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(LEGAL_NOTICE_FULL).small());
                            });
                    });
                    fila_acotada(ui, 30.0, Layout::right_to_left(Align::Center), |ui| {
                        if first_time {
                            if ui
                                .add(boton_primario("Aceptar y continuar").capsule())
                                .clicked()
                            {
                                self.config.accepted_terms = true;
                                self.draft_config.accepted_terms = true;
                                self.show_legal_modal = false;
                                let _ =
                                    self.cmd_tx.send(UiCommand::UpdateConfig(self.config.clone()));
                            }
                        } else if ui.button("Cerrar").clicked() {
                            self.show_legal_modal = false;
                        }
                    });
                });
            });
    }
    fn render_qualities_modal(&mut self, ctx: &egui::Context) {
        let Some((url, meta)) = self.analyzed_modal.clone() else {
            return;
        };
        let mut keep_open = true;
        let mut chosen_selection: Option<FormatSelection> = None;
        egui::Window::new("Calidades disponibles")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(true)
            .default_width(720.0)
            .default_height(450.0)
            .show(ctx, |ui| {
                ui.label(RichText::new(&meta.title).size(15.0).strong());
                ui.horizontal_wrapped(|ui| {
                    let exact_secs = meta
                        .duration_secs
                        .map(|s| format!("{} s", s))
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(format!("Duración: {}", meta.duration_human))
                            .small()
                            .color(text_secondary()),
                    )
                    .on_hover_text(exact_secs);
                    if let Some(uploader) = &meta.uploader {
                        ui.label(RichText::new("•").small().color(text_secondary()));
                        ui.label(RichText::new(uploader).small().color(text_secondary()));
                    }
                    if !meta.id.is_empty() {
                        ui.label(RichText::new("•").small().color(text_secondary()));
                        ui.label(
                            RichText::new(format!("ID {}", meta.id))
                                .small()
                                .color(text_secondary()),
                        );
                    }
                    if let Some(thumb) = &meta.thumbnail_url {
                        ui.label(RichText::new("•").small().color(text_secondary()));
                        if ui.small_button("Copiar portada").clicked() {
                            ui.output_mut(|o| o.copied_text = thumb.clone());
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.add(boton_primario("Mejor MP4")).clicked() {
                        chosen_selection = Some(FormatSelection::BestVideoAudio);
                    }
                    for &res in &meta.available_resolutions {
                        if ui.button(format!("{}p", res)).clicked() {
                            chosen_selection = Some(FormatSelection::MaxHeight(res));
                        }
                    }
                    if ui.button("Solo audio (MP3)").clicked() {
                        chosen_selection = Some(FormatSelection::AudioOnlyMp3);
                    }
                    if ui.button("Solo audio (M4A)").clicked() {
                        chosen_selection = Some(FormatSelection::AudioOnlyM4a);
                    }
                });
                linea_divisoria(ui);
                egui::ScrollArea::vertical()
                    .id_source("formats_scroll")
                    .max_height(270.0)
                    .show(ui, |ui| {
                        egui::Grid::new("formats_grid")
                            .num_columns(6)
                            .striped(true)
                            .spacing([14.0, 7.0])
                            .show(ui, |ui| {
                                ui.strong("Calidad");
                                ui.strong("Formato");
                                ui.strong("Video");
                                ui.strong("Audio");
                                ui.strong("Tamaño");
                                ui.strong("");
                                ui.end_row();
                                for fmt in &meta.formats {
                                    ui.label(&fmt.resolution_label)
                                        .on_hover_text(format!("ID: {}", fmt.format_id));
                                    ui.label(fmt.ext.to_uppercase());
                                    ui.label(&fmt.vcodec);
                                    ui.label(&fmt.acodec);
                                    ui.label(&fmt.size_human);
                                    if ui.small_button("Descargar").clicked() {
                                        chosen_selection = Some(FormatSelection::ExactFormat {
                                            format_id: fmt.format_id.clone(),
                                            has_video: fmt.has_video,
                                            has_audio: fmt.has_audio,
                                        });
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });
        if let Some(sel) = chosen_selection {
            let _ = self.cmd_tx.send(UiCommand::EnqueueDownloads {
                urls: vec![url],
                format: sel,
                known_title: Some(meta.title),
                group: None,
                output_dir: None,
            });
            self.single_url_input.clear();
            self.analyzed_modal = None;
            self.active_tab = ActiveTab::Queue;
        } else if !keep_open {
            self.analyzed_modal = None;
        }
    }
}
impl eframe::App for DownRvApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_worker_events();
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
