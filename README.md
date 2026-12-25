# downRv

**downRv** es una interfaz gráfica nativa y ligera para Windows 10/11 x64 que orquesta herramientas locales de línea de comandos (`yt-dlp` y `ffmpeg`) para gestionar descargas multimedia de forma segura[cite: 16].

> **Nota legal:** downRv no aloja, indexa ni distribuye contenido multimedia. Está diseñado exclusivamente para gestionar contenido propio, de dominio público, bajo licencias abiertas o con autorización expresa del titular.

## Características principales

- **Interfaz nativa rápida:** Construida en Rust con `eframe` / `egui` y estilo oscuro minimalista[cite: 16].
- **Gestión segura de componentes:** Descarga opcional de `yt-dlp` y `ffmpeg` desde sus fuentes oficiales con verificación de integridad **SHA-256**, además de opciones para actualizar o eliminar los binarios en cualquier momento[cite: 16].
- **Cola e historial persistente:** Soporte para URL única o listas, selección de calidades, límites configurables y base de datos local embebida con **SQLite** (`rusqlite`)[cite: 16].
- **Ejecución asíncrona:** Runtime con `tokio` para descargas simultáneas sin bloquear la interfaz y cancelación limpia de tareas[cite: 16].
- **Observabilidad y limpieza:** Logs rotativos diarios (`tracing-appender`) y limpieza de archivos temporales `.part` / `.ytdl`[cite: 16].

## Instalación y uso

### Opción 1: Ejecutable portable (Recomendado)
1. Ve a la sección de [**Releases**](https://github.com/<tu-usuario>/downRv/releases/latest) y descarga `downRv.exe`.
2. (Opcional) Verifica la integridad del archivo con el hash SHA-256 incluido en las notas de la versión:
   ```powershell
   Get-FileHash .\downRv.exe -Algorithm SHA256
