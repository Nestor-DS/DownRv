#[derive(Debug, Clone, PartialEq)]
pub struct DownloadProgress {
    pub percent: f32,
    pub speed: String,
    pub eta: String,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}
impl Default for DownloadProgress {
    fn default() -> Self {
        Self {
            percent: 0.0,
            speed: "-".to_string(),
            eta: "--:--".to_string(),
            downloaded_bytes: None,
            total_bytes: None,
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedYtDlpLine {
    Progress(DownloadProgress),
    Merging(String),
    Destination(String),
    AlreadyDownloaded(String),
    Other(String),
}
fn parse_optional_u64(field: &str) -> Option<u64> {
    let clean = field.trim();
    if clean.is_empty() || clean.eq_ignore_ascii_case("NA") || clean.eq_ignore_ascii_case("None") {
        return None;
    }
    clean
        .parse::<u64>()
        .ok()
        .or_else(|| clean.parse::<f64>().ok().filter(|v| *v >= 0.0).map(|v| v as u64))
}
fn clean_status_token(token: &str, fallback: &str) -> String {
    let trimmed = token.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("NA")
        || trimmed.eq_ignore_ascii_case("Unknown")
        || trimmed.contains("Unknown")
    {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}
pub fn parse_ytdlp_line(raw_line: &str) -> ParsedYtDlpLine {
    let line = raw_line.trim();
    if let Some(payload) = line.strip_prefix("DOWNRV_PROG|") {
        let parts: Vec<&str> = payload.split('|').collect();
        if parts.len() >= 3 {
            let pct_raw = parts[0].trim().trim_end_matches('%').trim();
            let percent = pct_raw
                .parse::<f32>()
                .unwrap_or(0.0)
                .clamp(0.0, 100.0);
            let speed = clean_status_token(parts[1], "-");
            let eta = clean_status_token(parts[2], "--:--");
            let downloaded_bytes = parts.get(3).and_then(|s| parse_optional_u64(s));
            let total_bytes = parts.get(4).and_then(|s| parse_optional_u64(s));
            return ParsedYtDlpLine::Progress(DownloadProgress {
                percent,
                speed,
                eta,
                downloaded_bytes,
                total_bytes,
            });
        }
    }
    if let Some(rest) = line.strip_prefix("[Merger] Merging formats into \"") {
        if let Some(path_str) = rest.strip_suffix('"') {
            return ParsedYtDlpLine::Merging(path_str.to_string());
        }
    }
    if let Some(rest) = line.strip_prefix("[ExtractAudio] Destination: ") {
        return ParsedYtDlpLine::Merging(rest.trim().to_string());
    }
    if line.starts_with("[Merger]")
        || line.starts_with("[ExtractAudio]")
        || line.starts_with("[Fixup")
        || line.starts_with("[VideoConvertor]")
    {
        return ParsedYtDlpLine::Merging(line.to_string());
    }
    if let Some(rest) = line.strip_prefix("[download] ") {
        if let Some(existing) = rest.strip_suffix(" has already been downloaded") {
            return ParsedYtDlpLine::AlreadyDownloaded(existing.trim().to_string());
        }
        if let Some(dest) = rest.strip_prefix("Destination: ") {
            return ParsedYtDlpLine::Destination(dest.trim().to_string());
        }
    }
    ParsedYtDlpLine::Other(line.to_string())
}
