use std::path::Path;
use uuid::Uuid;
use crate::config::DEFAULT_FILENAME_TEMPLATE;
use crate::downloader::formats::FormatSelection;
use crate::downloader::updater::UpdateInfo;

pub(super) const LEGAL_NOTICE_FULL: &str = include_str!("../../assets/legal_notice.txt");
pub(super) const TPL_TITLE_ONLY: &str = "%(title).120B.%(ext)s";
pub(super) const TPL_TITLE_ID: &str = DEFAULT_FILENAME_TEMPLATE;
pub(super) const TPL_AUTHOR_TITLE: &str = "%(uploader).40B - %(title).100B.%(ext)s";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActiveTab {
    Queue,
    History,
    Settings,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputMode {
    SingleUrl,
    BatchUrls,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PresetChoice {
    BestMp4,
    Res2160p,
    Res1080p,
    Res720p,
    Res480p,
    AudioMp3,
    AudioM4a,
}
impl PresetChoice {
    pub(super) fn label(self) -> &'static str {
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
    pub(super) fn to_format_selection(self) -> FormatSelection {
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
pub(crate) enum NamingPreset {
    TitleOnly,
    TitleAndId,
    AuthorAndTitle,
    Custom,
}
impl NamingPreset {
    pub(super) fn from_template(tpl: &str) -> Self {
        match tpl.trim() {
            TPL_TITLE_ONLY => Self::TitleOnly,
            TPL_TITLE_ID => Self::TitleAndId,
            TPL_AUTHOR_TITLE => Self::AuthorAndTitle,
            _ => Self::Custom,
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::TitleOnly => "Título del video",
            Self::TitleAndId => "Título + código único",
            Self::AuthorAndTitle => "Autor - Título",
            Self::Custom => "Personalizado",
        }
    }
}
pub(super) fn short_format_badge(sel: &FormatSelection) -> String {
    match sel {
        FormatSelection::BestVideoAudio => "MP4".to_string(),
        FormatSelection::AudioOnlyMp3 => "MP3".to_string(),
        FormatSelection::AudioOnlyM4a => "M4A".to_string(),
        FormatSelection::MaxHeight(h) => format!("{}p • MP4", h),
        FormatSelection::ExactFormat { format_id, .. } => format!("Formato {}", format_id),
    }
}
pub(super) fn open_in_file_explorer(target_file: Option<&Path>, fallback_dir: &Path) {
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
pub(super) fn open_release_page(url: &str) {
    let ok = url.starts_with("https://github.com/Nestor-DS/DownRv/")
        || url == "https://github.com/Nestor-DS/DownRv/releases"
        || url == "https://github.com/Nestor-DS/DownRv/releases/latest";
    if !ok {
        tracing::warn!("URL de release bloqueada por seguridad: {}", url);
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg(url)
            .spawn();
    }
}
pub(super) fn play_media_file(file_path: &Path) {
    #[cfg(target_os = "windows")]
    {
        if file_path.is_file() {
            let _ = std::process::Command::new("explorer.exe")
                .arg(file_path)
                .spawn();
        }
    }
}
pub(super) fn read_clipboard_text() -> Option<String> {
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
pub(crate) enum QueueCardAction {
    Pause(Uuid),
    Resume(Uuid),
    Cancel(Uuid),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
}
