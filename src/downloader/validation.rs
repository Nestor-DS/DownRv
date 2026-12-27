use std::ffi::OsString;
use std::net::IpAddr;
use std::sync::OnceLock;
use regex::Regex;
use thiserror::Error;
use url::{Host, Url};
use crate::config::{sanitize_filename_template, strip_extended_win_prefix, AppConfig};
use crate::downloader::formats::FormatSelection;

fn url_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^https?://[A-Za-z0-9.-]+(?::\d{1,5})?(?:/[^\s]*)?$")
            .expect("Regex estático de URL válido")
    })
}

fn format_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9._+-]{1,40}$").expect("Regex de format_id válido"))
}
const MAX_URL_LENGTH: usize = 2048;
#[derive(Debug, Error, PartialEq, Eq, Clone)]
pub enum ValidationError {
    #[error("La URL está vacía")]
    EmptyInput,
    #[error("La URL supera el límite de seguridad de {0} caracteres")]
    TooLong(usize),
    #[error("La entrada contiene caracteres de control no permitidos")]
    ForbiddenControlChars,
    #[error("La URL no puede comenzar con '-' (prevención de inyección de banderas)")]
    StartsWithDash,
    #[error("Sintaxis de URL inválida: {0}")]
    InvalidUrlSyntax(String),
    #[error("Esquema '{0}' no permitido; solo se aceptan http y https")]
    UnsupportedScheme(String),
    #[error("No se permiten credenciales (usuario/contraseña) incrustadas en la URL")]
    EmbeddedCredentialsForbidden,
    #[error("El host '{0}' es inválido, local o pertenece a una red privada restringida")]
    RestrictedOrInvalidHost(String),
    #[error("La URL no cumple el patrón estructural HTTP/HTTPS requerido")]
    RegexMismatch,
    #[error("El identificador de formato '{0}' contiene caracteres no permitidos")]
    InvalidFormatId(String),
}
#[derive(Debug, Clone, Default)]
pub struct BatchValidationResult {
    pub valid_urls: Vec<String>,
    pub rejected: Vec<(usize, String, String)>,
}
fn is_restricted_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.octets()[0] == 0
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}
pub fn validate_single_url(raw: &str) -> Result<String, ValidationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ValidationError::EmptyInput);
    }
    if trimmed.len() > MAX_URL_LENGTH {
        return Err(ValidationError::TooLong(MAX_URL_LENGTH));
    }
    if trimmed.starts_with('-') {
        return Err(ValidationError::StartsWithDash);
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(ValidationError::ForbiddenControlChars);
    }
    if !url_re().is_match(trimmed) {
        return Err(ValidationError::RegexMismatch);
    }
    let parsed =
        Url::parse(trimmed).map_err(|e| ValidationError::InvalidUrlSyntax(e.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(ValidationError::UnsupportedScheme(other.to_string())),
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ValidationError::EmbeddedCredentialsForbidden);
    }
    match parsed.host() {
        None => {
            return Err(ValidationError::RestrictedOrInvalidHost(
                "sin host".to_string(),
            ))
        }
        Some(Host::Ipv4(v4)) if is_restricted_ip(IpAddr::V4(v4)) => {
            return Err(ValidationError::RestrictedOrInvalidHost(v4.to_string()));
        }
        Some(Host::Ipv6(v6)) if is_restricted_ip(IpAddr::V6(v6)) => {
            return Err(ValidationError::RestrictedOrInvalidHost(v6.to_string()));
        }
        Some(Host::Domain(domain)) => {
            let lower = domain.to_ascii_lowercase();
            if lower == "localhost"
                || lower.ends_with(".localhost")
                || lower.ends_with(".local")
                || !lower.contains('.')
            {
                return Err(ValidationError::RestrictedOrInvalidHost(domain.to_string()));
            }
        }
        _ => {}
    }
    Ok(parsed.to_string())
}
pub fn validate_url_batch(multiline_input: &str) -> BatchValidationResult {
    let mut result = BatchValidationResult::default();
    for (idx, line) in multiline_input.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        match validate_single_url(trimmed) {
            Ok(clean_url) => {
                if !result.valid_urls.contains(&clean_url) {
                    result.valid_urls.push(clean_url);
                }
            }
            Err(err) => {
                result
                    .rejected
                    .push((idx + 1, trimmed.to_string(), err.to_string()));
            }
        }
    }
    result
}
pub fn validate_format_id(format_id: &str) -> Result<(), ValidationError> {
    if format_id_re().is_match(format_id) && !format_id.starts_with('-') {
        Ok(())
    } else {
        Err(ValidationError::InvalidFormatId(format_id.to_string()))
    }
}
pub fn build_probe_args(raw_url: &str) -> Result<Vec<OsString>, ValidationError> {
    let clean_url = validate_single_url(raw_url)?;
    Ok(vec![
        OsString::from("--encoding"),
        OsString::from("utf-8"),
        OsString::from("--no-playlist"),
        OsString::from("--no-cookies"),
        OsString::from("--no-cache-dir"),
        OsString::from("--no-warnings"),
        OsString::from("--socket-timeout"),
        OsString::from("30"),
        OsString::from("--dump-single-json"),
        OsString::from("--"),
        OsString::from(clean_url),
    ])
}

pub fn build_playlist_probe_args(raw_url: &str) -> Result<Vec<OsString>, ValidationError> {
    let clean_url = validate_single_url(raw_url)?;
    Ok(vec![
        OsString::from("--encoding"),
        OsString::from("utf-8"),
        OsString::from("--flat-playlist"),
        OsString::from("--yes-playlist"),
        OsString::from("--no-cookies"),
        OsString::from("--no-cache-dir"),
        OsString::from("--no-warnings"),
        OsString::from("--socket-timeout"),
        OsString::from("30"),
        OsString::from("--dump-single-json"),
        OsString::from("--"),
        OsString::from(clean_url),
    ])
}

pub fn is_playlist_url(raw_url: &str) -> bool {
    let lower = raw_url.to_ascii_lowercase();
    if lower.contains("/playlist") || lower.contains("/sets/") || lower.contains("/album/") {
        return true;
    }
    if lower.contains("list=") {
        let is_watch = lower.contains("youtube.com/watch") || lower.contains("youtu.be/");
        return !is_watch;
    }
    false
}
pub fn build_download_args(
    raw_url: &str,
    selection: &FormatSelection,
    config: &AppConfig,
) -> Result<Vec<OsString>, ValidationError> {
    let clean_url = validate_single_url(raw_url)?;
    let safe_template = sanitize_filename_template(&config.filename_template);
    let safe_output_dir = strip_extended_win_prefix(&config.output_dir);
    let safe_ffmpeg = strip_extended_win_prefix(&config.ffmpeg_path);
    let mut args: Vec<OsString> = vec![
        OsString::from("--encoding"),
        OsString::from("utf-8"),
        OsString::from("--no-playlist"),
        OsString::from("--no-cookies"),
        OsString::from("--no-cache-dir"),
        OsString::from("--continue"),
        OsString::from("--windows-filenames"),
        OsString::from("--newline"),
        OsString::from("--progress"),
        OsString::from("--progress-template"),
        OsString::from(
            "download:DOWNRV_PROG|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes_estimate)s",
        ),
        OsString::from("--max-filesize"),
        OsString::from(format!("{}M", config.max_filesize_mb.clamp(10, 51_200))),
        OsString::from("--retries"),
        OsString::from("10"),
        OsString::from("--fragment-retries"),
        OsString::from("10"),
        OsString::from("--ffmpeg-location"),
        safe_ffmpeg.into_os_string(),
        OsString::from("--paths"),
        safe_output_dir.into_os_string(),
        OsString::from("-o"),
        OsString::from(safe_template),
    ];
    match selection {
        FormatSelection::BestVideoAudio => {
            args.push(OsString::from("-f"));
            args.push(OsString::from("bv*+ba/b"));
            args.push(OsString::from("--merge-output-format"));
            args.push(OsString::from("mp4"));
        }
        FormatSelection::AudioOnlyMp3 => {
            args.push(OsString::from("-f"));
            args.push(OsString::from("bestaudio/best"));
            args.push(OsString::from("-x"));
            args.push(OsString::from("--audio-format"));
            args.push(OsString::from("mp3"));
            args.push(OsString::from("--audio-quality"));
            args.push(OsString::from("0"));
        }
        FormatSelection::AudioOnlyM4a => {
            args.push(OsString::from("-f"));
            args.push(OsString::from("bestaudio[ext=m4a]/bestaudio/best"));
            args.push(OsString::from("-x"));
            args.push(OsString::from("--audio-format"));
            args.push(OsString::from("m4a"));
        }
        FormatSelection::MaxHeight(height) => {
            let clamped_h = (*height).clamp(144, 4320);
            args.push(OsString::from("-f"));
            args.push(OsString::from(format!(
                "bv*[height<={0}]+ba/b[height<={0}]/bv*+ba/b",
                clamped_h
            )));
            args.push(OsString::from("--merge-output-format"));
            args.push(OsString::from("mp4"));
        }
        FormatSelection::ExactFormat {
            format_id,
            has_video,
            has_audio,
        } => {
            validate_format_id(format_id)?;
            args.push(OsString::from("-f"));
            if *has_video && !*has_audio {
                args.push(OsString::from(format!("{}+bestaudio/best", format_id)));
                args.push(OsString::from("--merge-output-format"));
                args.push(OsString::from("mp4"));
            } else {
                args.push(OsString::from(format_id));
            }
        }
    }
    args.push(OsString::from("--"));
    args.push(OsString::from(clean_url));
    Ok(args)
}
