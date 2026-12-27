use crate::config::{sanitize_filename_template, AppConfig};
use crate::downloader::binaries::parse_sha256_from_manifest;
use crate::downloader::formats::{parse_ytdlp_json, FormatSelection};
use crate::downloader::progress::{parse_ytdlp_line, DownloadProgress, ParsedYtDlpLine};
use crate::downloader::validation::{
    build_download_args, validate_single_url, validate_url_batch, ValidationError,
};
#[test]
fn test_validate_single_url_accepts_legitimate_https() {
    let ok = validate_single_url("  https://www.youtube.com/watch?v=dQw4w9WgXcQ  ");
    assert_eq!(
        ok.unwrap(),
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    );
}
#[test]
fn test_validate_single_url_rejects_dangerous_inputs() {
    assert_eq!(
        validate_single_url("--exec=calc.exe"),
        Err(ValidationError::StartsWithDash)
    );
    assert!(matches!(
        validate_single_url("file:///C:/Windows/System32/cmd.exe"),
        Err(ValidationError::RegexMismatch | ValidationError::UnsupportedScheme(_))
    ));
    assert!(matches!(
        validate_single_url("ftp://files.example.com/video.mp4"),
        Err(ValidationError::RegexMismatch | ValidationError::UnsupportedScheme(_))
    ));
    assert!(validate_single_url("https://admin:secret@example.com/video").is_err());
    assert!(matches!(
        validate_single_url("http://localhost:8080/stream.mp4"),
        Err(ValidationError::RestrictedOrInvalidHost(_))
    ));
    assert!(matches!(
        validate_single_url("http://127.0.0.1/private.mp4"),
        Err(ValidationError::RestrictedOrInvalidHost(_))
    ));
    assert!(matches!(
        validate_single_url("http://192.168.1.50/cam.mp4"),
        Err(ValidationError::RestrictedOrInvalidHost(_))
    ));
}
#[test]
fn test_validate_url_batch_deduplicates_and_reports_invalid_lines() {
    let batch_input = "\
        # Lista de videos Creative Commons
        https://vimeo.com/12345678
        https://vimeo.com/12345678
        http://127.0.0.1/exploit
        https://archive.org/details/sample_video
    ";
    let res = validate_url_batch(batch_input);
    assert_eq!(res.valid_urls.len(), 2);
    assert_eq!(res.valid_urls[0], "https://vimeo.com/12345678");
    assert_eq!(res.valid_urls[1], "https://archive.org/details/sample_video");
    assert_eq!(res.rejected.len(), 1);
    assert_eq!(res.rejected[0].0, 4);
}
#[test]
fn test_build_download_args_is_vectorized_and_sanitizes_template() {
    let cfg = AppConfig {
        filename_template: r"..\..\Windows\System32\%(title)s:test?.%(ext)s".to_string(),
        ..Default::default()
    };
    let safe_tpl = sanitize_filename_template(&cfg.filename_template);
    assert!(!safe_tpl.contains(".."));
    assert!(!safe_tpl.contains('\\'));
    assert!(!safe_tpl.contains(':'));
    assert!(safe_tpl.ends_with(".%(ext)s"));
    let args = build_download_args(
        "https://example.org/media/clip",
        &FormatSelection::MaxHeight(1080),
        &cfg,
    )
    .expect("Debe construir argumentos válidos");
    let as_strings: Vec<String> = args
        .iter()
        .map(|s| s.to_string_lossy().to_string())
        .collect();
    assert!(as_strings.contains(&"--no-cookies".to_string()));
    assert!(as_strings.contains(&"--no-playlist".to_string()));
    let len = as_strings.len();
    assert_eq!(as_strings[len - 2], "--");
    assert_eq!(as_strings[len - 1], "https://example.org/media/clip");
}
#[test]
fn test_parse_ytdlp_json_extracts_metadata_and_filters_storyboards() {
    let sample_json = r#"{
        "id": "cc_blender_01",
        "title": "Big Buck Bunny 60fps 4K",
        "duration": 634.6,
        "thumbnail": "https://img.example.org/thumb.jpg",
        "uploader": "Blender Foundation",
        "formats": [
            {
                "format_id": "sb0",
                "ext": "mhtml",
                "width": 48,
                "height": 27,
                "vcodec": "none",
                "acodec": "none"
            },
            {
                "format_id": "140",
                "ext": "m4a",
                "vcodec": "none",
                "acodec": "mp4a.40.2",
                "filesize": 10485760,
                "format_note": "medium"
            },
            {
                "format_id": "137",
                "ext": "mp4",
                "width": 1920,
                "height": 1080,
                "fps": 60.0,
                "vcodec": "avc1.640028",
                "acodec": "none",
                "filesize_approx": 157286400
            }
        ]
    }"#;
    let meta = parse_ytdlp_json(sample_json).expect("JSON válido de yt-dlp");
    assert_eq!(meta.id, "cc_blender_01");
    assert_eq!(meta.title, "Big Buck Bunny 60fps 4K");
    assert_eq!(meta.duration_secs, Some(635));
    assert_eq!(meta.duration_human, "10:35");
    assert_eq!(meta.available_resolutions, vec![1080]);
    assert_eq!(meta.formats.len(), 2);
    let top = &meta.formats[0];
    assert_eq!(top.format_id, "137");
    assert!(top.has_video && !top.has_audio);
    assert_eq!(top.size_human, "150.0 MiB");
}
#[test]
fn test_parse_ytdlp_progress_and_merger_lines() {
    let prog_line = "DOWNRV_PROG| 62.5% |4.80MiB/s|00:19|15728640|25165824";
    assert_eq!(
        parse_ytdlp_line(prog_line),
        ParsedYtDlpLine::Progress(DownloadProgress {
            percent: 62.5,
            speed: "4.80MiB/s".to_string(),
            eta: "00:19".to_string(),
            downloaded_bytes: Some(15_728_640),
            total_bytes: Some(25_165_824),
        })
    );
    let unknown_line = "DOWNRV_PROG|105.0%|Unknown B/s|NA|NA|None";
    assert_eq!(
        parse_ytdlp_line(unknown_line),
        ParsedYtDlpLine::Progress(DownloadProgress {
            percent: 100.0,
            speed: "-".to_string(),
            eta: "--:--".to_string(),
            downloaded_bytes: None,
            total_bytes: None,
        })
    );
    let merge_line = r#"[Merger] Merging formats into "C:\Users\Demo\Downloads\Video [abc].mp4""#;
    assert_eq!(
        parse_ytdlp_line(merge_line),
        ParsedYtDlpLine::Merging(r"C:\Users\Demo\Downloads\Video [abc].mp4".to_string())
    );
}
#[test]
fn test_parse_sha256_from_official_manifest() {
    let manifest = "\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  yt-dlp
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  yt-dlp.exe
fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *ffmpeg-master-latest-win64-gpl.zip
";
    let yt_hash = parse_sha256_from_manifest(manifest, "yt-dlp.exe").unwrap();
    assert_eq!(
        yt_hash,
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    );
    let ff_hash =
        parse_sha256_from_manifest(manifest, "ffmpeg-master-latest-win64-gpl.zip").unwrap();
    assert_eq!(
        ff_hash,
        "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"
    );
    assert!(parse_sha256_from_manifest(manifest, "inexistente.exe").is_err());
}
#[test]
fn test_uninstall_never_allows_deleting_user_downloads_folder() {
    use std::path::Path;
    use crate::config::uninstall::is_safe_deletion_target;
    let user_downloads = Path::new(r"C:\Users\Nestor\Downloads\downRv");
    let local_bin = Path::new(r"C:\Users\Nestor\AppData\Local\downRv\bin");
    let parent_downloads = Path::new(r"C:\Users\Nestor\Downloads");
    assert!(is_safe_deletion_target(local_bin, user_downloads));
    assert!(!is_safe_deletion_target(user_downloads, user_downloads));
    assert!(!is_safe_deletion_target(parent_downloads, user_downloads));
}
#[tokio::test]
async fn test_read_lossy_line_handles_windows_cp1252_non_utf8_bytes() {
    use tokio::io::BufReader;
    use crate::downloader::runner::read_lossy_line;
    let raw_stream: &[u8] = b"[download] Destination: C:\\Videos\\Canci\xf3n.mp4\r\nDOWNRV_PROG|50.0%|2.1MiB/s|00:10|100|200\n";
    let mut reader = BufReader::new(raw_stream);
    let mut buf = Vec::new();
    let first = read_lossy_line(&mut reader, &mut buf)
        .await
        .expect("No debe fallar ante bytes CP1252")
        .unwrap();
    assert_eq!(first, r"[download] Destination: C:\Videos\Canción.mp4");
    let second = read_lossy_line(&mut reader, &mut buf)
        .await
        .expect("Segunda línea válida")
        .unwrap();
    assert!(second.starts_with("DOWNRV_PROG|50.0%"));
    let eof = read_lossy_line(&mut reader, &mut buf).await.unwrap();
    assert!(eof.is_none());
}
#[test]
fn test_is_retryable_403_detects_youtube_media_forbidden() {
    use crate::downloader::runner::is_retryable_403;
    assert!(is_retryable_403(&[
        "ERROR: unable to download video data: HTTP Error 403: Forbidden".into()
    ]));
    assert!(is_retryable_403(&["HTTP Error 403: Forbidden".into()]));
    assert!(!is_retryable_403(&["ERROR: unsupported format".into()]));
}
