[CmdletBinding()]
param(
    [string]$InstallDir = "$env:LOCALAPPDATA\downRv\bin",
    [string]$ConfigDir  = "$env:APPDATA\downRv",
    [switch]$ForceReinstall
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 -bor [Net.SecurityProtocolType]::Tls13

function Write-Step {
    param([string]$Message)
    Write-Host "[downRv-Setup] $Message" -ForegroundColor Cyan
}

function Assert-Sha256 {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [Parameter(Mandatory = $true)][string]$ExpectedHex
    )
    $cleanExpected = $ExpectedHex.Trim().ToLowerInvariant()
    if ($cleanExpected -notmatch '^[a-f0-9]{64}$') {
        throw "El hash SHA-256 esperado no tiene un formato hexadecimal válido de 64 caracteres: '$ExpectedHex'"
    }

    $actual = (Get-FileHash -Path $FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $cleanExpected) {
        Remove-Item -Path $FilePath -Force -ErrorAction SilentlyContinue
        throw "FALLO CRÍTICO DE INTEGRIDAD SHA-256 en '$FilePath'. Esperado: $cleanExpected | Obtenido: $actual"
    }
    Write-Host "  [OK] SHA-256 verificado: $actual" -ForegroundColor Green
}

function Test-BinaryVersion {
    param(
        [Parameter(Mandatory = $true)][string]$BinaryPath,
        [Parameter(Mandatory = $true)][string[]]$VersionArgs
    )
    if (-not (Test-Path -LiteralPath $BinaryPath -PathType Leaf)) {
        return $null
    }
    try {
        $output = & $BinaryPath @VersionArgs 2>&1 | Select-Object -First 1
        if ($LASTEXITCODE -eq 0 -and $output) {
            return ($output | Out-String).Trim()
        }
    } catch {
        return $null
    }
    return $null
}

New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
New-Item -ItemType Directory -Path $ConfigDir -Force | Out-Null

$YtDlpPath   = Join-Path $InstallDir "yt-dlp.exe"
$FfmpegPath  = Join-Path $InstallDir "ffmpeg.exe"
$FfprobePath = Join-Path $InstallDir "ffprobe.exe"

$ytVersion = Test-BinaryVersion -BinaryPath $YtDlpPath -VersionArgs @("--version")
if ($ytVersion -and -not $ForceReinstall) {
    Write-Step "yt-dlp.exe ya está instalado (versión: $ytVersion) en '$YtDlpPath'"
} else {
    Write-Step "Descargando manifiesto oficial SHA2-256SUMS de yt-dlp..."
    $ytBaseUrl = "https://github.com/yt-dlp/yt-dlp/releases/latest/download"
    $sumsContent = (Invoke-WebRequest -Uri "$ytBaseUrl/SHA2-256SUMS" -UseBasicParsing).Content
    if ($sumsContent -is [byte[]]) {
        $sumsContent = [System.Text.Encoding]::UTF8.GetString($sumsContent)
    }

    $expectedYtHash = $null
    foreach ($line in ($sumsContent -split "`r?`n")) {
        if ($line -match '^([a-fA-F0-9]{64})\s+yt-dlp\.exe$') {
            $expectedYtHash = $Matches[1]
            break
        }
    }
    if (-not $expectedYtHash) {
        throw "No se encontró la entrada 'yt-dlp.exe' dentro del archivo oficial SHA2-256SUMS."
    }

    $tempYt = "$YtDlpPath.download"
    Write-Step "Descargando yt-dlp.exe desde GitHub oficial..."
    Invoke-WebRequest -Uri "$ytBaseUrl/yt-dlp.exe" -OutFile $tempYt -UseBasicParsing
    Assert-Sha256 -FilePath $tempYt -ExpectedHex $expectedYtHash

    Move-Item -LiteralPath $tempYt -Destination $YtDlpPath -Force
    $ytVersion = Test-BinaryVersion -BinaryPath $YtDlpPath -VersionArgs @("--version")
    Write-Step "yt-dlp.exe instalado correctamente (versión: $ytVersion)"
}

$ffVersion = Test-BinaryVersion -BinaryPath $FfmpegPath -VersionArgs @("-version")
if ($ffVersion -and -not $ForceReinstall) {
    Write-Step "ffmpeg.exe ya está instalado ($ffVersion) en '$FfmpegPath'"
} else {
    $zipName = "ffmpeg-master-latest-win64-gpl.zip"
    $btbnBase = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest"
    Write-Step "Descargando checksums.sha256 oficial de BtbN/FFmpeg-Builds..."

    $ffSums = (Invoke-WebRequest -Uri "$btbnBase/checksums.sha256" -UseBasicParsing).Content
    if ($ffSums -is [byte[]]) {
        $ffSums = [System.Text.Encoding]::UTF8.GetString($ffSums)
    }

    $expectedFfHash = $null
    foreach ($line in ($ffSums -split "`r?`n")) {
        if ($line -match "^([a-fA-F0-9]{64})\s+\*?$([regex]::Escape($zipName))$") {
            $expectedFfHash = $Matches[1]
            break
        }
    }
    if (-not $expectedFfHash) {
        throw "No se encontró el hash SHA-256 para '$zipName' en checksums.sha256."
    }

    $tempZip = Join-Path $InstallDir "ffmpeg_bundle.zip.download"
    $extractDir = Join-Path $InstallDir "_ffmpeg_extract_tmp"

    Write-Step "Descargando paquete FFmpeg x64 GPL desde GitHub (BtbN)..."
    Invoke-WebRequest -Uri "$btbnBase/$zipName" -OutFile $tempZip -UseBasicParsing
    Assert-Sha256 -FilePath $tempZip -ExpectedHex $expectedFfHash

    if (Test-Path -LiteralPath $extractDir) {
        Remove-Item -LiteralPath $extractDir -Recurse -Force
    }
    $validZip = Join-Path $InstallDir "ffmpeg_verified.zip"
    Move-Item -LiteralPath $tempZip -Destination $validZip -Force

    Write-Step "Extrayendo únicamente ffmpeg.exe y ffprobe.exe..."
    Expand-Archive -LiteralPath $validZip -DestinationPath $extractDir -Force
    Remove-Item -LiteralPath $validZip -Force

    $foundFfmpeg  = Get-ChildItem -Path $extractDir -Filter "ffmpeg.exe" -Recurse | Select-Object -First 1
    $foundFfprobe = Get-ChildItem -Path $extractDir -Filter "ffprobe.exe" -Recurse | Select-Object -First 1

    if (-not $foundFfmpeg) {
        Remove-Item -LiteralPath $extractDir -Recurse -Force -ErrorAction SilentlyContinue
        throw "El archivo ZIP verificado no contenía ffmpeg.exe."
    }

    Move-Item -LiteralPath $foundFfmpeg.FullName -Destination $FfmpegPath -Force
    if ($foundFfprobe) {
        Move-Item -LiteralPath $foundFfprobe.FullName -Destination $FfprobePath -Force
    }
    Remove-Item -LiteralPath $extractDir -Recurse -Force

    $ffVersion = Test-BinaryVersion -BinaryPath $FfmpegPath -VersionArgs @("-version")
    Write-Step "ffmpeg.exe instalado correctamente ($ffVersion)"
}

$ConfigFile = Join-Path $ConfigDir "config.json"
$DefaultDownloads = Join-Path $env:USERPROFILE "Downloads\downRv"
New-Item -ItemType Directory -Path $DefaultDownloads -Force | Out-Null

if (Test-Path -LiteralPath $ConfigFile) {
    $cfg = Get-Content -LiteralPath $ConfigFile -Raw | ConvertFrom-Json
    $cfg.yt_dlp_path = $YtDlpPath
    $cfg.ffmpeg_path = $FfmpegPath
} else {
    $cfg = [ordered]@{
        yt_dlp_path              = $YtDlpPath
        ffmpeg_path              = $FfmpegPath
        output_dir               = $DefaultDownloads
        filename_template        = "%(title).120B [%(id)s].%(ext)s"
        max_concurrent_downloads = 2
        max_filesize_mb          = 2048
        download_timeout_secs    = 3600
        auto_cleanup_part_files  = $true
        legal_notice_accepted    = $false
    }
}

$cfg | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $ConfigFile -Encoding UTF8
Write-Step "Configuración guardada en '$ConfigFile'"
Write-Host "`nResumen de motores verificados:" -ForegroundColor Green
Write-Host "  yt-dlp : $YtDlpPath ($ytVersion)"
Write-Host "  ffmpeg : $FfmpegPath ($ffVersion)"
