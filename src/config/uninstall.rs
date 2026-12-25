use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use anyhow::{Context, Result};
use tracing::{info, warn};
use uuid::Uuid;
use crate::config::{strip_extended_win_prefix, AppConfig};
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const INNO_REGISTRY_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{8F9D4F8E-4A21-4E53-9B27-7D9C61C58E10}_is1";
#[derive(Debug, Clone, Copy)]
pub struct UninstallOptions {
    pub remove_binaries: bool,
    pub remove_appdata: bool,
}
const PORTABLE_CLEANUP_PS1: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$targetPid   = $env:DOWNRV_PID
$binDir      = $env:DOWNRV_BIN_DIR
$localRoot   = $env:DOWNRV_LOCAL_ROOT
$roamingDir  = $env:DOWNRV_APPDATA_DIR
$exePath     = $env:DOWNRV_EXE_PATH
$uninstaller = $env:DOWNRV_UNINSTALLER
$safeOutDir  = $env:DOWNRV_PROTECTED_DOWNLOADS
if ($targetPid) {
    Wait-Process -Id ([int]$targetPid) -Timeout 15 -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 400
function Test-IsSafeToDelete([string]$Candidate, [string]$ProtectedPath) {
    if ([string]::IsNullOrWhiteSpace($Candidate)) { return $false }
    if (-not (Test-Path -LiteralPath $Candidate)) { return $false }
    if (-not [string]::IsNullOrWhiteSpace($ProtectedPath)) {
        $candNorm = [System.IO.Path]::GetFullPath($Candidate).TrimEnd('\').ToLowerInvariant()
        $protNorm = [System.IO.Path]::GetFullPath($ProtectedPath).TrimEnd('\').ToLowerInvariant()
        if ($candNorm -eq $protNorm -or $protNorm.StartsWith("$candNorm\")) {
            return $false
        }
    }
    return $true
}
if (Test-IsSafeToDelete $binDir $safeOutDir) {
    Remove-Item -LiteralPath $binDir -Recurse -Force -ErrorAction SilentlyContinue
}
if (Test-IsSafeToDelete $localRoot $safeOutDir) {
    $remaining = Get-ChildItem -LiteralPath $localRoot -Force -ErrorAction SilentlyContinue
    if (-not $remaining) {
        Remove-Item -LiteralPath $localRoot -Force -ErrorAction SilentlyContinue
    }
}
if (Test-IsSafeToDelete $roamingDir $safeOutDir) {
    Remove-Item -LiteralPath $roamingDir -Recurse -Force -ErrorAction SilentlyContinue
}
if (-not [string]::IsNullOrWhiteSpace($uninstaller) -and (Test-Path -LiteralPath $uninstaller)) {
    Start-Process -FilePath $uninstaller
} elseif (Test-IsSafeToDelete $exePath $safeOutDir) {
    $exeDir = Split-Path -Parent $exePath
    $portableRes = Join-Path $exeDir 'resources'
    if ($env:DOWNRV_REMOVE_PORTABLE_RES -eq '1' -and (Test-IsSafeToDelete $portableRes $safeOutDir)) {
        Remove-Item -LiteralPath (Join-Path $portableRes 'yt-dlp.exe') -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath (Join-Path $portableRes 'ffmpeg.exe') -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath (Join-Path $portableRes 'ffprobe.exe') -Force -ErrorAction SilentlyContinue
        $left = Get-ChildItem -LiteralPath $portableRes -Force -ErrorAction SilentlyContinue
        if (-not $left) {
            Remove-Item -LiteralPath $portableRes -Force -ErrorAction SilentlyContinue
        }
    }
    for ($i = 0; $i -lt 10; $i++) {
        Remove-Item -LiteralPath $exePath -Force -ErrorAction SilentlyContinue
        if (-not (Test-Path -LiteralPath $exePath)) { break }
        Start-Sleep -Milliseconds 300
    }
}
Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
"#;
pub fn is_safe_deletion_target(candidate: &Path, protected_downloads_dir: &Path) -> bool {
    let cand_clean = strip_extended_win_prefix(candidate)
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase();
    let prot_clean = strip_extended_win_prefix(protected_downloads_dir)
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase();
    if cand_clean.is_empty() {
        return false;
    }
    if !prot_clean.is_empty()
        && (cand_clean == prot_clean || prot_clean.starts_with(&format!(r"{}\", cand_clean)))
    {
        warn!(
            "Operación bloqueada: {:?} solapa con la carpeta de descargas del usuario {:?}",
            candidate, protected_downloads_dir
        );
        return false;
    }
    true
}
pub fn detect_registered_uninstaller() -> Option<PathBuf> {
    if let Ok(exe) = env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            for candidate_name in ["unins000.exe", "unins001.exe", "uninstall.exe", "uninst.exe"] {
                let candidate = strip_extended_win_prefix(&exe_dir.join(candidate_name));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        for root in ["HKCU", "HKLM"] {
            let full_key = format!(r"{}\{}", root, INNO_REGISTRY_SUBKEY);
            let mut cmd = Command::new("reg.exe");
            cmd.creation_flags(CREATE_NO_WINDOW)
                .args(["query", &full_key, "/v", "UninstallString"]);
            if let Ok(out) = cmd.output() {
                if out.status.success() {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    for line in stdout.lines() {
                        if line.contains("UninstallString") {
                            if let Some(idx) = line.find("REG_SZ") {
                                let raw_val = line[idx + 6..].trim().trim_matches('"');
                                let p = PathBuf::from(raw_val);
                                if p.is_file() {
                                    return Some(p);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}
pub fn launch_windows_uninstall(config: &AppConfig, opts: UninstallOptions) -> Result<()> {
    let protected_out = strip_extended_win_prefix(&config.output_dir);
    let current_pid = std::process::id();
    let uninstaller_opt = detect_registered_uninstaller();
    let exe_opt = env::current_exe()
        .ok()
        .map(|p| strip_extended_win_prefix(&p))
        .filter(|p| {
            let s = p.to_string_lossy().to_ascii_lowercase();
            !s.contains(r"\target\debug\") && !s.contains(r"\target\release\")
        });
    let bin_dir = if opts.remove_binaries {
        let dir = AppConfig::managed_local_bin_dir();
        if is_safe_deletion_target(&dir, &protected_out) {
            Some(dir)
        } else {
            None
        }
    } else {
        None
    };
    let local_root = if opts.remove_binaries {
        let dir = AppConfig::local_data_root_dir();
        if is_safe_deletion_target(&dir, &protected_out) {
            Some(dir)
        } else {
            None
        }
    } else {
        None
    };
    let roaming_dir = if opts.remove_appdata {
        let dir = AppConfig::app_data_dir();
        if is_safe_deletion_target(&dir, &protected_out) {
            Some(dir)
        } else {
            None
        }
    } else {
        None
    };
    let script_path = env::temp_dir().join(format!("downrv_uninstall_{}.ps1", Uuid::new_v4()));
    fs::write(&script_path, PORTABLE_CLEANUP_PS1)
        .with_context(|| format!("No se pudo escribir script temporal en {:?}", script_path))?;
    let mut cmd = Command::new("powershell.exe");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-WindowStyle",
        "Hidden",
        "-File",
    ])
    .arg(&script_path)
    .env("DOWNRV_PID", current_pid.to_string())
    .env("DOWNRV_PROTECTED_DOWNLOADS", &protected_out)
    .env(
        "DOWNRV_BIN_DIR",
        bin_dir.as_deref().unwrap_or_else(|| Path::new("")),
    )
    .env(
        "DOWNRV_LOCAL_ROOT",
        local_root.as_deref().unwrap_or_else(|| Path::new("")),
    )
    .env(
        "DOWNRV_APPDATA_DIR",
        roaming_dir.as_deref().unwrap_or_else(|| Path::new("")),
    )
    .env(
        "DOWNRV_UNINSTALLER",
        uninstaller_opt.as_deref().unwrap_or_else(|| Path::new("")),
    )
    .env(
        "DOWNRV_EXE_PATH",
        exe_opt.as_deref().unwrap_or_else(|| Path::new("")),
    )
    .env(
        "DOWNRV_REMOVE_PORTABLE_RES",
        if opts.remove_binaries { "1" } else { "0" },
    );
    info!(
        "Iniciando secuencia de desinstalación (binarios={}, appdata={}, uninstaller={:?})",
        opts.remove_binaries, opts.remove_appdata, uninstaller_opt
    );
    cmd.spawn()
        .context("No se pudo lanzar el asistente temporal de desinstalación")?;
    Ok(())
}
