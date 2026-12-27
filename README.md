# downRv

[Español](README.md) · [English](README.en.md)

**downRv** es una interfaz gráfica nativa y ligera para **Windows 10/11 x64** que orquesta `yt-dlp` y `ffmpeg` locales para gestionar descargas multimedia de forma segura, sin empaquetar binarios de terceros ni recopilar telemetría.

> **Aviso legal:** downRv no aloja, indexa ni distribuye contenido multimedia. Está pensado exclusivamente para material propio, de dominio público, con licencias abiertas o con autorización expresa del titular.

## Características

- **Interfaz nativa en Rust (`eframe`/`egui`):** tema oscuro, claro o del sistema, e idioma **Español / English** configurables en Ajustes.
- **Cola en cascada:** las playlists se agrupan bajo `Lista {nombre}` con sus elementos indentados; admite URL única, lote de URLs y detección automática de playlists.
- **Control total de la cola:** pausar, reanudar o cancelar cada tarea, además de **Pausar todo** y **Detener todo**; reanudación con archivos `.part` conservados.
- **Formatos y límites:** presets de mejor MP4, 4K/1080p/720p/480p, solo audio MP3/M4A o selección exacta de formato; concurrencia (1–6, por defecto 2), tamaño máximo y timeout configurables.
- **Resiliencia ante 403:** ante `HTTP Error 403: Forbidden` en datos de vídeo, relanza automáticamente yt-dlp hasta 3 intentos con nueva extracción de tokens, respetando pausa y cancelación.
- **Motores verificados:** descarga de `yt-dlp` y `ffmpeg` desde fuentes oficiales con verificación **SHA-256**, actualización y desinstalación desde la propia app.
- **Persistencia local:** historial en **SQLite** (`rusqlite`) y configuración JSON; sin servicios ni cuentas externas.
- **Actualizaciones y diagnóstico:** comprobación opcional de GitHub Releases, logs rotativos diarios y limpieza de temporales `.part` / `.ytdl`.

## Requisitos

- Windows 10/11 x64.
- Conexión a Internet para instalar/actualizar `yt-dlp` y `ffmpeg` y para comprobar releases.
- Solo para compilar desde código: Rust **1.75+** y, si se genera el instalador localmente, **Inno Setup 6**.

## Instalación

### Opción 1: Instalador (recomendado)

1. Descarga `downRv_Setup_vX.Y.Z_win64.exe` desde [Releases](https://github.com/Nestor-DS/DownRv/releases/latest) y ejecútalo.
2. Al abrir la app por primera vez, instala y verifica `yt-dlp` y `ffmpeg` con SHA-256 desde sus fuentes oficiales.

### Opción 2: Ejecutable portable

1. Descarga `downRv.exe` desde [Releases](https://github.com/Nestor-DS/DownRv/releases/latest).
2. Comprueba el hash publicado en las notas de la versión:

   ```powershell
   Get-FileHash .\downRv.exe -Algorithm SHA256
   ```

> Los ejecutables de `yt-dlp` y `ffmpeg` **no se incluyen** en el paquete; se instalan bajo demanda y se validan criptográficamente.

## Uso rápido

1. Pega una URL o varias líneas en el modo **Lote de URLs** y pulsa `Enter` o el botón de añadir.
2. Elige el preset de formato y la carpeta de salida.
3. Gestiona la cola con las acciones por elemento o con **Pausar todo** / **Detener todo**.
4. Consulta descargas anteriores en la pestaña **Historial** y ajusta límites, tema, idioma y motores en **Ajustes**.

### Ubicaciones de datos

| Dato | Ruta habitual |
| --- | --- |
| Configuración, base de datos y logs | `%APPDATA%\downrv\downRv\config\` (`config.json`, `history.db`, `logs\`) |
| Binarios gestionados por la app | `%LOCALAPPDATA%\downrv\downRv\data\bin\` (o `resources\` junto al portable) |
| Descargas por defecto | `%USERPROFILE%\Downloads\downRv` |

## Seguridad y privacidad

- Validación estricta de URLs y sanitización de plantillas de nombre (`sanitize_filename_template`).
- Descarga de binarios solo sobre HTTPS desde manifiestos oficiales de [yt-dlp](https://github.com/yt-dlp/yt-dlp) y [FFmpeg](https://ffmpeg.org), con comparación SHA-256 antes de usarlos.
- Sin cookies de navegador (`--no-cookies`), sin caché persistente de yt-dlp (`--no-cache-dir`) y sin telemetría.
- El comprobador de actualizaciones solo consulta `https://api.github.com/repos/Nestor-DS/DownRv/releases/latest` y puede desactivarse en Ajustes.

## Solución de problemas

- **`HTTP Error 403: Forbidden` intermitente:** suele deberse a URLs de media o tokens caducados. downRv reintenta automáticamente hasta 3 veces con un proceso nuevo; si persiste, actualiza `yt-dlp` desde Ajustes y reduce la concurrencia.
- **Fallo al analizar una URL:** verifica que la URL sea accesible públicamente y que `yt-dlp.exe` esté actualizado.
- **Archivos `.part` huérfanos:** se limpian automáticamente o desde la opción de limpieza de Ajustes.

## Compilación desde el código fuente

```powershell
cargo build --release --locked
```

El ejecutable se genera en `target\release\downrv.exe`.

Verificaciones recomendadas:

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release --locked
```

Para generar el instalador localmente (requiere Inno Setup 6):

```powershell
.\scripts\install_engines.ps1
cargo build --release --locked
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" installer\downrv_setup.iss
```

## Publicación de releases

El workflow `.github/workflows/release.yml` compila, genera SHA-256, construye el instalador y publica el Release al hacer push de un tag `v*` (o manualmente vía `workflow_dispatch`):

```powershell
git tag v0.1.1
git push origin v0.1.1
```

## Licencia

[MIT](LICENSE) © 2026 Nestor Sanchez.
