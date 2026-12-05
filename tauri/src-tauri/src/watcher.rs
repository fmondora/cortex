//! Osserva `projects.json` e `sessions.json` nella cartella dati (notify, FSEvents su macOS) con un
//! debounce: tante notifiche ravvicinate (scrittura atomica = crea + rinomina) diventano una sola
//! chiamata. Nessun polling: il thread dorme sul canale di notify.

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

pub const DEBOUNCE: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Changed {
    pub projects: bool,
    pub sessions: bool,
}

/// Avvia l'osservazione. Il watcher restituito va tenuto in vita.
pub fn watch(
    dir: &Path,
    on_change: impl Fn(Changed) + Send + 'static,
) -> notify::Result<RecommendedWatcher> {
    let (tx, rx) = std::sync::mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(tx)?;
    watcher.watch(dir, RecursiveMode::NonRecursive)?;
    std::thread::Builder::new()
        .name("osservatore-dati".into())
        .spawn(move || {
            let mut pending = Changed::default();
            loop {
                let msg = if pending == Changed::default() {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                } else {
                    rx.recv_timeout(DEBOUNCE)
                };
                match msg {
                    Ok(Ok(event)) => {
                        for p in &event.paths {
                            match p.file_name().and_then(|n| n.to_str()) {
                                Some(crate::projects::PROJECTS_FILE) => pending.projects = true,
                                Some(crate::sessions::SESSIONS_FILE) => pending.sessions = true,
                                _ => {}
                            }
                        }
                    }
                    Ok(Err(_)) => {}
                    Err(RecvTimeoutError::Timeout) => {
                        on_change(pending);
                        pending = Changed::default();
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .map_err(|e| notify::Error::generic(&e.to_string()))?;
    Ok(watcher)
}
