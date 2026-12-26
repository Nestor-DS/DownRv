use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormatSelection {
    BestVideoAudio,
    AudioOnlyMp3,
    AudioOnlyM4a,
    MaxHeight(u32),
    ExactFormat {
        format_id: String,
        has_video: bool,
        has_audio: bool,
    },
}
impl FormatSelection {
    pub fn human_label(&self) -> String {
        match self {
            Self::BestVideoAudio => "Mejor Video + Audio (MP4)".to_string(),
            Self::AudioOnlyMp3 => "Solo Audio (MP3)".to_string(),
            Self::AudioOnlyM4a => "Solo Audio (M4A)".to_string(),
            Self::MaxHeight(h) => format!("Video hasta {}p + Audio (MP4)", h),
            Self::ExactFormat {
                format_id,
                has_video,
                has_audio,
            } => {
                if *has_video && !*has_audio {
                    format!("Formato {} + Mejor Audio", format_id)
                } else {
                    format!("Formato específico ({})", format_id)
                }
            }
        }
    }
}
#[derive(Debug, Clone, Deserialize)]
struct RawYtDlpMetadata {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    thumbnail: Option<String>,
    #[serde(default)]
    uploader: Option<String>,
    #[serde(default)]
    formats: Vec<RawFormatEntry>,
}
#[derive(Debug, Clone, Deserialize)]
struct RawFormatEntry {
    #[serde(default)]
    format_id: String,
    #[serde(default)]
    ext: String,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f32>,
    vcodec: Option<String>,
    acodec: Option<String>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
    format_note: Option<String>,
}
#[derive(Debug, Clone)]
pub struct FormatSummary {
    pub format_id: String,
    pub ext: String,
    pub resolution_label: String,
    pub height: Option<u32>,
    pub vcodec: String,
    pub acodec: String,
    pub estimated_bytes: Option<u64>,
    pub size_human: String,
    pub has_video: bool,
    pub has_audio: bool,
}
#[derive(Debug, Clone)]
pub struct MediaMetadata {
    pub id: String,
    pub title: String,
    pub duration_secs: Option<u64>,
    pub duration_human: String,
    pub thumbnail_url: Option<String>,
    pub uploader: Option<String>,
    pub available_resolutions: Vec<u32>,
    pub formats: Vec<FormatSummary>,
}
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KiB", b / KIB)
    } else {
        format!("{} B", bytes)
    }
}
pub fn format_duration(total_secs: u64) -> String {
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    if hours > 0 {
        format!("{:02}:{:02}:{:02}", hours, minutes, seconds)
    } else {
        format!("{:02}:{:02}", minutes, seconds)
    }
}
fn clean_codec(opt: Option<&str>) -> Option<String> {
    let raw = opt?.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("none") {
        None
    } else {
        Some(raw.to_string())
    }
}
pub fn parse_ytdlp_json(raw_json: &str) -> Result<MediaMetadata> {
    let raw: RawYtDlpMetadata = serde_json::from_str(raw_json)
        .context("No se pudo deserializar el JSON de metadatos devuelto por yt-dlp")?;
    let duration_secs = raw.duration.filter(|d| *d >= 0.0).map(|d| d.round() as u64);
    let duration_human = duration_secs
        .map(format_duration)
        .unwrap_or_else(|| "Desconocida".to_string());
    let mut resolutions: Vec<u32> = Vec::new();
    let mut formats: Vec<FormatSummary> = Vec::new();
    for entry in raw.formats {
        if entry.format_id.is_empty() || entry.ext == "mhtml" {
            continue;
        }
        let vcodec_opt = clean_codec(entry.vcodec.as_deref());
        let acodec_opt = clean_codec(entry.acodec.as_deref());
        let has_video = vcodec_opt.is_some() || entry.height.unwrap_or(0) > 0;
        let has_audio = acodec_opt.is_some();
        if !has_video && !has_audio {
            continue;
        }
        if let Some(h) = entry.height.filter(|h| *h >= 144) {
            if !resolutions.contains(&h) {
                resolutions.push(h);
            }
        }
        let resolution_label = match (entry.width, entry.height, has_video) {
            (Some(w), Some(h), true) => match entry.fps {
                Some(fps) if fps > 31.0 => format!("{}x{} ({}p{:.0})", w, h, h, fps),
                _ => format!("{}x{} ({}p)", w, h, h),
            },
            (None, Some(h), true) => format!("{}p", h),
            (_, _, false) => match entry.format_note.as_deref() {
                Some(note) if !note.is_empty() => format!("Solo audio ({})", note),
                _ => "Solo audio".to_string(),
            },
            _ => entry
                .format_note
                .unwrap_or_else(|| "Video".to_string()),
        };
        let estimated_bytes = entry.filesize.or(entry.filesize_approx);
        let size_human = estimated_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "N/D".to_string());
        formats.push(FormatSummary {
            format_id: entry.format_id,
            ext: entry.ext,
            resolution_label,
            height: entry.height,
            vcodec: vcodec_opt.unwrap_or_else(|| "-".to_string()),
            acodec: acodec_opt.unwrap_or_else(|| "-".to_string()),
            estimated_bytes,
            size_human,
            has_video,
            has_audio,
        });
    }
    resolutions.sort_unstable_by(|a, b| b.cmp(a));
    formats.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| b.estimated_bytes.unwrap_or(0).cmp(&a.estimated_bytes.unwrap_or(0)))
    });
    let title = if raw.title.trim().is_empty() {
        "Video sin título".to_string()
    } else {
        raw.title.trim().to_string()
    };
    Ok(MediaMetadata {
        id: raw.id,
        title,
        duration_secs,
        duration_human,
        thumbnail_url: raw.thumbnail.filter(|t| !t.trim().is_empty()),
        uploader: raw.uploader.filter(|u| !u.trim().is_empty()),
        available_resolutions: resolutions,
        formats,
    })
}

#[derive(Debug, Clone, Deserialize)]
struct RawPlaylist {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    entries: Vec<RawPlaylistEntry>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawPlaylistEntry {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    webpage_url: Option<String>,
    #[serde(default)]
    ie_key: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct PlaylistMetadata {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
}








pub fn sanitize_folder_name(raw: &str) -> String {
    let mut cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "_");
    }
    let cleaned = cleaned.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    let trimmed: String = cleaned.chars().take(80).collect();
    let trimmed = trimmed.trim().to_string();
    if trimmed.is_empty() {
        "Playlist".to_string()
    } else {
        trimmed
    }
}

pub fn parse_ytdlp_playlist_json(raw_json: &str) -> Result<PlaylistMetadata> {
    let raw: RawPlaylist = serde_json::from_str(raw_json)
        .context("No se pudo deserializar el JSON de playlist devuelto por yt-dlp")?;
    let title = raw
        .title
        .filter(|t| !t.trim().is_empty())
        .or_else(|| raw.id.filter(|i| !i.trim().is_empty()))
        .unwrap_or_else(|| "Playlist".to_string());
    let mut entries = Vec::new();
    for e in raw.entries {
        let url = if let Some(w) = e.webpage_url.filter(|u| u.starts_with("http://") || u.starts_with("https://")) {
            w
        } else if let Some(u) = e.url.as_ref().filter(|u| u.starts_with("http://") || u.starts_with("https://")) {
            u.clone()
        } else if let Some(id) = e.id.as_ref().filter(|id| !id.trim().is_empty()) {
            let ie = e.ie_key.as_deref().unwrap_or("").to_ascii_lowercase();
            if ie.contains("youtube") || e.url.as_ref().map(|u| !u.contains("://")).unwrap_or(true) {
                format!("https://www.youtube.com/watch?v={}", id.trim())
            } else if let Some(u) = e.url.clone() {
                u
            } else {
                continue;
            }
        } else {
            continue;
        };
        let t = e.title.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "Video".to_string());
        entries.push(PlaylistEntry { url, title: t });
    }
    Ok(PlaylistMetadata { title, entries })
}
