pub mod uninstall;
use std::fs;
use std::path::{Path, PathBuf};
use anyhow::{Context, Result};
use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};
pub const DEFAULT_FILENAME_TEMPLATE: &str = "%(title).120B [%(id)s].%(ext)s";
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    Es,
    En,
}
impl Language {
    pub fn label(self) -> &'static str {
        match self {
            Self::Es => "Español",
            Self::En => "English",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}
impl ThemeMode {
    pub fn label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Dark, Language::Es) => "Oscuro",
            (Self::Dark, Language::En) => "Dark",
            (Self::Light, Language::Es) => "Claro",
            (Self::Light, Language::En) => "Light",
            (Self::System, Language::Es) => "Sistema",
            (Self::System, Language::En) => "System",
        }
    }
    pub fn resolved(self) -> ResolvedTheme {
        match self {
            Self::Dark => ResolvedTheme::Dark,
            Self::Light => ResolvedTheme::Light,
            Self::System => detect_system_theme(),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTheme {
    Dark,
    Light,
}
fn detect_system_theme() -> ResolvedTheme {
    static CACHED: std::sync::OnceLock<ResolvedTheme> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        #[cfg(target_os = "windows")]
        {
            use std::process::Command;
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let out = Command::new("reg")
                .args([
                    "query",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                    "/v",
                    "AppsUseLightTheme",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            if let Ok(out) = out {
                let text = String::from_utf8_lossy(&out.stdout);
                if text.contains("0x0") {
                    return ResolvedTheme::Dark;
                }
                if text.contains("0x1") {
                    return ResolvedTheme::Light;
                }
            }
        }
        ResolvedTheme::Dark
    })
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub yt_dlp_path: PathBuf,
    pub ffmpeg_path: PathBuf,
    pub output_dir: PathBuf,
    pub filename_template: String,
    pub max_concurrent_downloads: usize,
    pub max_filesize_mb: u64,
    pub download_timeout_secs: u64,
    pub auto_cleanup_part_files: bool,
    #[serde(default, alias = "legal_notice_accepted")]
    pub accepted_terms: bool,
    #[serde(default)]
    pub theme_mode: ThemeMode,
    #[serde(default = "default_check_updates_on_start")]
    pub check_updates_on_start: bool,
    #[serde(default)]
    pub language: Language,
}
fn default_check_updates_on_start() -> bool {
    true
}
impl Default for AppConfig {
    fn default() -> Self {
        let bin_dir = Self::preferred_bin_dir();
        let output_dir = UserDirs::new()
            .and_then(|u| u.download_dir().map(|d| d.join("downRv")))
            .unwrap_or_else(|| PathBuf::from(r"C:\Downloads\downRv"));
        Self {
            yt_dlp_path: bin_dir.join("yt-dlp.exe"),
            ffmpeg_path: bin_dir.join("ffmpeg.exe"),
            output_dir,
            filename_template: DEFAULT_FILENAME_TEMPLATE.to_string(),
            max_concurrent_downloads: 2,
            max_filesize_mb: 2048,
            download_timeout_secs: 3600,
            auto_cleanup_part_files: true,
            accepted_terms: false,
            theme_mode: ThemeMode::System,
            check_updates_on_start: default_check_updates_on_start(),
            language: Language::Es,
        }
    }
}
impl AppConfig {
    pub fn app_data_dir() -> PathBuf {
        ProjectDirs::from("com", "downrv", "downRv")
            .map(|p| p.config_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".downrv_data"))
    }
    pub fn local_data_root_dir() -> PathBuf {
        ProjectDirs::from("com", "downrv", "downRv")
            .map(|p| p.data_local_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".downrv_local"))
    }
    pub fn managed_local_bin_dir() -> PathBuf {
        Self::local_data_root_dir().join("bin")
    }
    pub fn preferred_bin_dir() -> PathBuf {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                let portable_dir = strip_extended_win_prefix(&exe_dir.join("resources"));
                if portable_dir.join("yt-dlp.exe").is_file()
                    || portable_dir.join("ffmpeg.exe").is_file()
                {
                    return portable_dir;
                }
            }
        }
        Self::managed_local_bin_dir()
    }
    pub fn logs_dir() -> PathBuf {
        Self::app_data_dir().join("logs")
    }
    pub fn history_db_path() -> PathBuf {
        Self::app_data_dir().join("history.db")
    }
    pub fn config_file_path() -> PathBuf {
        Self::app_data_dir().join("config.json")
    }
    pub fn load_or_default() -> Self {
        let cfg_path = to_extended_win_path(&Self::config_file_path());
        if let Ok(raw) = fs::read_to_string(&cfg_path) {
            if let Ok(parsed) = serde_json::from_str::<AppConfig>(&raw) {
                return parsed.sanitized();
            }
        }
        let default_cfg = Self::default().sanitized();
        let _ = default_cfg.save();
        default_cfg
    }
    pub fn sanitized(&self) -> Self {
        Self {
            yt_dlp_path: strip_extended_win_prefix(&self.yt_dlp_path),
            ffmpeg_path: strip_extended_win_prefix(&self.ffmpeg_path),
            output_dir: strip_extended_win_prefix(&self.output_dir),
            filename_template: sanitize_filename_template(&self.filename_template),
            max_concurrent_downloads: self.max_concurrent_downloads.clamp(1, 6),
            max_filesize_mb: self.max_filesize_mb.clamp(10, 51_200),
            download_timeout_secs: self.download_timeout_secs.clamp(60, 21_600),
            auto_cleanup_part_files: self.auto_cleanup_part_files,
            accepted_terms: self.accepted_terms,
            theme_mode: self.theme_mode,
            check_updates_on_start: self.check_updates_on_start,
            language: self.language,
        }
    }
    pub fn save(&self) -> Result<()> {
        let clean = self.sanitized();
        let cfg_file = Self::config_file_path();
        if let Some(parent) = cfg_file.parent() {
            fs::create_dir_all(to_extended_win_path(parent))
                .with_context(|| format!("No se pudo crear carpeta de config {:?}", parent))?;
        }
        fs::create_dir_all(to_extended_win_path(&clean.output_dir)).with_context(|| {
            format!(
                "No se pudo crear la carpeta de descargas {:?}",
                clean.output_dir
            )
        })?;
        let serialized = serde_json::to_string_pretty(&clean)?;
        fs::write(to_extended_win_path(&cfg_file), serialized)
            .with_context(|| format!("No se pudo guardar {:?}", cfg_file))?;
        Ok(())
    }
}
pub fn to_extended_win_path(path: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let raw = path.to_string_lossy();
        if raw.starts_with(r"\\?\") {
            return path.to_path_buf();
        }
        if path.is_absolute() && raw.len() >= 240 {
            if let Some(unc_tail) = raw.strip_prefix(r"\\") {
                return PathBuf::from(format!(r"\\?\UNC\{}", unc_tail));
            }
            return PathBuf::from(format!(r"\\?\{}", raw));
        }
    }
    path.to_path_buf()
}
pub fn strip_extended_win_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw.len() > 259 {
        return path.to_path_buf();
    }
    if let Some(unc_tail) = raw.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{}", unc_tail));
    }
    if let Some(std_tail) = raw.strip_prefix(r"\\?\") {
        return PathBuf::from(std_tail);
    }
    path.to_path_buf()
}
pub fn sanitize_filename_template(raw: &str) -> String {
    let forbidden_chars = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
    let mut cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !forbidden_chars.contains(c))
        .collect();
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "_");
    }
    cleaned = cleaned.trim_matches(|c| c == '.' || c == ' ').to_string();
    if cleaned.is_empty() {
        return DEFAULT_FILENAME_TEMPLATE.to_string();
    }
    if !cleaned.ends_with(".%(ext)s") {
        cleaned.push_str(".%(ext)s");
    }
    cleaned
}
