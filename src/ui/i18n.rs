use crate::config::Language;

#[derive(Clone, Copy)]
pub struct S {
    pub lang: Language,
}

#[allow(dead_code)]
impl S {
    pub fn new(lang: Language) -> Self { Self { lang } }
    pub fn is_es(self) -> bool { matches!(self.lang, Language::Es) }

    pub fn queue(self) -> &'static str { if self.is_es() { "Cola" } else { "Queue" } }
    pub fn history(self) -> &'static str { if self.is_es() { "Historial" } else { "History" } }
    pub fn settings(self) -> &'static str { if self.is_es() { "Ajustes" } else { "Settings" } }
    pub fn single_url(self) -> &'static str { if self.is_es() { "URL única" } else { "Single URL" } }
    pub fn list(self) -> &'static str { if self.is_es() { "Lista" } else { "List" } }
    pub fn quality(self) -> &'static str { if self.is_es() { "Calidad:" } else { "Quality:" } }
    pub fn change(self) -> &'static str { if self.is_es() { "Cambiar…" } else { "Change…" } }
    pub fn folder(self) -> &'static str { if self.is_es() { "Carpeta" } else { "Folder" } }
    pub fn open_folder(self) -> &'static str { if self.is_es() { "(Clic para abrir carpeta)" } else { "(Click to open folder)" } }
    pub fn paste_url(self) -> &'static str { if self.is_es() { "Pega un enlace para comenzar" } else { "Paste a link to get started" } }
    pub fn paste(self) -> &'static str { if self.is_es() { "Pegar" } else { "Paste" } }
    pub fn analyze(self) -> &'static str { if self.is_es() { "Analizar" } else { "Analyze" } }
    pub fn analyzing(self) -> &'static str { if self.is_es() { "Analizando…" } else { "Analyzing…" } }
    pub fn download(self) -> &'static str { if self.is_es() { "Descargar" } else { "Download" } }
    pub fn paste_urls(self) -> &'static str { if self.is_es() { "Pega una o más URLs (una por línea)" } else { "Paste one or more URLs (one per line)" } }
    pub fn add_to_queue(self) -> &'static str { if self.is_es() { "Agregar a la cola" } else { "Add to queue" } }
    pub fn drop_hint_single(self) -> &'static str { if self.is_es() { "Suelta un enlace aquí para descargarlo" } else { "Drop a link here to download it" } }
    pub fn drop_hint_list(self) -> &'static str { if self.is_es() { "Suelta enlaces aquí para agregarlos a la lista" } else { "Drop links here to add them to the list" } }
    pub fn invalid_link(self) -> &'static str { if self.is_es() { "Enlace inválido" } else { "Invalid link" } }
    pub fn no_valid_links(self) -> &'static str { if self.is_es() { "No se detectaron enlaces válidos." } else { "No valid links detected." } }
    pub fn appearance(self) -> &'static str { if self.is_es() { "Apariencia" } else { "Appearance" } }
    pub fn theme(self) -> &'static str { if self.is_es() { "Tema" } else { "Theme" } }
    pub fn language(self) -> &'static str { if self.is_es() { "Idioma" } else { "Language" } }
    pub fn updates(self) -> &'static str { if self.is_es() { "Actualizaciones" } else { "Updates" } }
    pub fn check_updates_startup(self) -> &'static str { if self.is_es() { "Buscar actualizaciones al iniciar" } else { "Check for updates on startup" } }
    pub fn check_now(self) -> &'static str { if self.is_es() { "Buscar actualizaciones" } else { "Check for updates" } }
    pub fn checking(self) -> &'static str { if self.is_es() { "Buscando..." } else { "Checking..." } }
    pub fn up_to_date(self) -> &'static str { if self.is_es() { "Estás en la última versión" } else { "You're up to date" } }
    pub fn update_available(self) -> &'static str { if self.is_es() { "Actualización disponible" } else { "Update available" } }
    pub fn download_update(self) -> &'static str { if self.is_es() { "Descargar" } else { "Download" } }
    pub fn no_downloads(self) -> &'static str { if self.is_es() { "No hay descargas" } else { "No downloads" } }
    pub fn no_downloads_hint(self) -> &'static str { if self.is_es() { "Pega un enlace arriba para comenzar." } else { "Paste a link above to get started." } }
    pub fn clear(self) -> &'static str { if self.is_es() { "Limpiar" } else { "Clear" } }
    pub fn clear_history(self) -> &'static str { if self.is_es() { "Limpiar historial" } else { "Clear history" } }
    pub fn no_history(self) -> &'static str { if self.is_es() { "No hay historial todavía." } else { "No history yet." } }
    pub fn cancel(self) -> &'static str { if self.is_es() { "Cancelar" } else { "Cancel" } }
    pub fn pause(self) -> &'static str { if self.is_es() { "Pausar" } else { "Pause" } }
    pub fn resume(self) -> &'static str { if self.is_es() { "Reanudar" } else { "Resume" } }
    pub fn open(self) -> &'static str { if self.is_es() { "Abrir" } else { "Open" } }
    pub fn play(self) -> &'static str { if self.is_es() { "Reproducir" } else { "Play" } }
    pub fn pending(self) -> &'static str { if self.is_es() { "Pendiente" } else { "Pending" } }
    pub fn analyzing_status(self) -> &'static str { if self.is_es() { "Analizando" } else { "Analyzing" } }
    pub fn downloading(self) -> &'static str { if self.is_es() { "Descargando" } else { "Downloading" } }
    pub fn paused(self) -> &'static str { if self.is_es() { "Pausado" } else { "Paused" } }
    pub fn merging(self) -> &'static str { if self.is_es() { "Fusionando" } else { "Merging" } }
    pub fn completed(self) -> &'static str { if self.is_es() { "Completado" } else { "Completed" } }
    pub fn cancelled(self) -> &'static str { if self.is_es() { "Cancelado" } else { "Cancelled" } }
    pub fn error(self) -> &'static str { "Error" }
    pub fn preparing(self) -> &'static str { if self.is_es() { "Preparando descarga…" } else { "Preparing download…" } }
    pub fn completed_ok(self) -> &'static str { if self.is_es() { "Descarga completada" } else { "Download completed" } }
    pub fn paused_msg(self) -> &'static str { if self.is_es() { "Descarga pausada. Puedes reanudarla cuando quieras." } else { "Download paused. You can resume it anytime." } }
    pub fn cancelled_msg(self) -> &'static str { if self.is_es() { "Descarga cancelada." } else { "Download cancelled." } }
    pub fn could_not_fetch_qualities(self) -> &'static str { if self.is_es() { "No se pudieron obtener las calidades" } else { "Could not fetch qualities" } }
    pub fn version_available(self) -> &'static str { if self.is_es() { "Versión" } else { "Version" } }
    pub fn available(self) -> &'static str { if self.is_es() { "disponible" } else { "available" } }
    pub fn engines(self) -> &'static str { if self.is_es() { "Motores" } else { "Engines" } }
    pub fn legal(self) -> &'static str { if self.is_es() { "Aviso legal" } else { "Legal notice" } }
    pub fn terms_accepted(self) -> &'static str { if self.is_es() { "Acepto los términos de uso" } else { "I accept the terms of use" } }
    pub fn view_terms(self) -> &'static str { if self.is_es() { "Ver términos" } else { "View terms" } }
    pub fn close(self) -> &'static str { if self.is_es() { "Cerrar" } else { "Close" } }
    pub fn select_folder_title(self) -> &'static str { if self.is_es() { "Seleccionar carpeta de salida" } else { "Select output folder" } }
    pub fn playlist_detected(self) -> &'static str { if self.is_es() { "Playlist detectada: se crearán descargas en una subcarpeta" } else { "Playlist detected: downloads will go into a subfolder" } }
    pub fn playlist_items(self) -> &'static str { if self.is_es() { "elementos" } else { "items" } }
    pub fn remaining(self) -> &'static str { if self.is_es() { "restantes" } else { "remaining" } }
    pub fn of(self) -> &'static str { if self.is_es() { "de" } else { "of" } }
    pub fn pause_all(self) -> &'static str { if self.is_es() { "Pausar todo" } else { "Pause all" } }
    pub fn cancel_all(self) -> &'static str { if self.is_es() { "Detener todo" } else { "Stop all" } }
    pub fn list_label(self) -> &'static str { if self.is_es() { "Lista" } else { "List" } }
}
