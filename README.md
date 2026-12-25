# downRv

**downRv** es una interfaz gráfica nativa y ligera para Windows 10/11 x64 que orquesta herramientas locales de línea de comandos (`yt-dlp` y `ffmpeg`) para gestionar descargas multimedia de forma segura.

> **Nota legal:** downRv no aloja, indexa ni distribuye contenido multimedia. Está diseñado exclusivamente para gestionar contenido propio, de dominio público, bajo licencias abiertas o con autorización expresa del titular.

## Características principales

- **Interfaz nativa rápida:** construida en Rust con `eframe` / `egui` y tema oscuro o claro configurable.
- **Gestión segura de componentes:** descarga de `yt-dlp` y `ffmpeg` desde sus fuentes oficiales con verificación **SHA-256**, además de opciones para actualizar o eliminar los binarios.
- **Cola e historial persistente:** URL única o listas, selección de calidades, límites configurables y base de datos local embebida con **SQLite** (`rusqlite`).
- **Ejecución asíncrona:** runtime `tokio` para descargas simultáneas sin bloquear la interfaz, con pausa, reanudación y cancelación limpia.
- **Comprobador de actualizaciones:** consulta no intrusiva a GitHub Releases (activable/desactivable en Ajustes).
- **Observabilidad y limpieza:** logs rotativos diarios (`tracing-appender`) y limpieza de archivos temporales `.part` / `.ytdl`.

## Instalación y uso

### Opción 1: Instalador (recomendado)
1. Descarga `downRv_Setup_vX.Y.Z_win64.exe` desde [**Releases**](https://github.com/Nestor-DS/DownRv/releases/latest) y ejecútalo.
2. Al abrir la app por primera vez, instala `yt-dlp` y `ffmpeg` desde sus fuentes oficiales con verificación SHA-256.

### Opción 2: Ejecutable portable
1. Descarga `downRv.exe` desde [**Releases**](https://github.com/Nestor-DS/DownRv/releases/latest).
2. Verifica la integridad con el hash SHA-256 publicado en notas de la versión:
   ```powershell
   Get-FileHash .\downRv.exe -Algorithm SHA256
   ```

## Compilación desde el código fuente

```powershell
cargo build --release --locked
```
El ejecutable se genera en `target\release\downrv.exe`.

Para generar el instalador localmente (requiere Inno Setup 6):
```powershell
.\scripts\install_engines.ps1
cargo build --release --locked
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" installer\downrv_setup.iss
```

## Publicación de releases

El workflow `.github/workflows/release.yml` compila, genera SHA-256, construye el instalador y publica el Release al hacer push de un tag `v*`:
```powershell
git tag v0.1.0
git push origin v0.1.0
```
