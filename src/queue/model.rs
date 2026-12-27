use std::path::PathBuf;
use uuid::Uuid;
use crate::config::AppConfig;
use crate::downloader::binaries::{BinariesStatus, BinaryInstallUpdate};
use crate::downloader::formats::{FormatSelection, MediaMetadata};
use crate::downloader::progress::DownloadProgress;
use crate::downloader::updater::UpdateInfo;
use crate::storage::HistoryRecord;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskStatus {
    Pending,
    Analyzing,
    Downloading,
    Paused,
    Merging,
    Completed,
    Cancelled,
    Failed(String),
}

impl TaskStatus {
    pub fn label(&self) -> &'static str {
        self.label_lang(crate::config::Language::Es)
    }
    pub fn label_lang(&self, lang: crate::config::Language) -> &'static str {
        let es = matches!(lang, crate::config::Language::Es);
        match self {
            Self::Pending => if es { "Pendiente" } else { "Pending" },
            Self::Analyzing => if es { "Analizando" } else { "Analyzing" },
            Self::Downloading => if es { "Descargando" } else { "Downloading" },
            Self::Paused => if es { "Pausado" } else { "Paused" },
            Self::Merging => if es { "Fusionando" } else { "Merging" },
            Self::Completed => if es { "Completado" } else { "Completed" },
            Self::Cancelled => if es { "Cancelado" } else { "Cancelled" },
            Self::Failed(_) => "Error",
        }
    }
    pub fn is_running_or_queued(&self) -> bool {
        matches!(self, Self::Pending | Self::Analyzing | Self::Downloading | Self::Merging)
    }
    pub fn is_unfinished(&self) -> bool {
        self.is_running_or_queued() || matches!(self, Self::Paused)
    }
}

#[derive(Debug, Clone)]
pub struct QueueTask {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    pub format_selection: FormatSelection,
    pub status: TaskStatus,
    pub progress: DownloadProgress,
    pub output_path: Option<PathBuf>,
    pub created_at: String,
    pub group: Option<String>,
}

#[derive(Debug)]
pub enum UiCommand {
    VerifyBinaries,
    InstallMissingBinaries { install_ytdlp: bool, install_ffmpeg: bool },
    RemoveManagedBinaries { remove_ytdlp: bool, remove_ffmpeg: bool },
    AnalyzeUrl { url: String },
    EnqueueDownloads {
        urls: Vec<String>,
        format: FormatSelection,
        known_title: Option<String>,
        group: Option<String>,
        output_dir: Option<PathBuf>,
    },
    EnqueuePlaylist { url: String, format: FormatSelection },
    PauseTask { task_id: Uuid },
    ResumeTask { task_id: Uuid },
    CancelTask { task_id: Uuid },
    PauseAll,
    CancelAll,
    UpdateConfig(AppConfig),
    CheckForUpdates,
    CleanupOrphansNow,
    ClearHistory,
    Shutdown,
}

#[derive(Debug)]
pub enum WorkerEvent {
    BinariesChecked(BinariesStatus),
    BinaryInstallProgress(BinaryInstallUpdate),
    BinaryInstallFinished(Result<(BinariesStatus, AppConfig), String>),
    BinariesRemoved(Result<(BinariesStatus, AppConfig, usize), String>),
    AnalysisFinished { url: String, result: Result<MediaMetadata, String> },
    TaskAdded(QueueTask),
    TaskStatusChanged { task_id: Uuid, status: TaskStatus, title: Option<String>, output_path: Option<PathBuf> },
    TaskProgressUpdated { task_id: Uuid, progress: DownloadProgress },
    HistoryUpdated(Vec<HistoryRecord>),
    CleanupReport { removed_count: usize },
    Notification { is_error: bool, message: String },
    UpdateChecked { result: Result<Option<UpdateInfo>, String> },
}
