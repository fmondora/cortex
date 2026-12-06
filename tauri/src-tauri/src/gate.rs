//! Il cancello delle scritture: ogni scrittura nella cartella dati passa da `check()`.
//!
//! Sola lettura decisa all'avvio (dati reali protetti, altra istanza, cartella non scrivibile) →
//! nessuna scrittura. Sulla cartella reale l'app Swift si ricontrolla **prima di ogni scrittura**
//! (non solo all'avvio): se è aperta, la scrittura non avviene, la cartella passa in sola lettura
//! per il resto della sessione e chi ascolta (`on_change`) lo dice alla UI con il banner. Sulla
//! cartella isolata (`CORTEX_DATA_DIR` in `/tmp`) l'app Swift lavora su un'altra cartella e non
//! conta, come in T0.

use crate::data_dir::{DataDirInfo, ProcessProbe, ReadonlyReason};
use crate::error::{CortexError, CortexResult};
use std::path::PathBuf;
use std::sync::Mutex;

type OnChange = Box<dyn Fn(&DataDirInfo) + Send + Sync>;

pub struct WriteGate {
    info: Mutex<DataDirInfo>,
    probe: Box<dyn ProcessProbe + Send + Sync>,
    on_change: Mutex<Option<OnChange>>,
}

pub fn readonly_message(reason: Option<&ReadonlyReason>) -> String {
    match reason {
        Some(ReadonlyReason::RealDataProtected) => {
            "Sola lettura: i dati reali sono protetti finché non fai il passaggio (Impostazioni › Dati).".into()
        }
        Some(ReadonlyReason::OtherInstance { app, pid }) => {
            format!(
                "Sola lettura: un'altra istanza di Cortex ({app}, pid {pid}) usa questa cartella."
            )
        }
        Some(ReadonlyReason::SwiftAppRunning) => {
            "Sola lettura: l'app Cortex Swift è aperta su questi dati.".into()
        }
        Some(ReadonlyReason::NotWritable) | None => {
            "Sola lettura: la cartella dei dati non è scrivibile.".into()
        }
    }
}

impl WriteGate {
    pub fn new(info: DataDirInfo, probe: Box<dyn ProcessProbe + Send + Sync>) -> Self {
        WriteGate {
            info: Mutex::new(info),
            probe,
            on_change: Mutex::new(None),
        }
    }

    pub fn set_on_change(&self, f: OnChange) {
        if let Ok(mut g) = self.on_change.lock() {
            *g = Some(f);
        }
    }

    pub fn info(&self) -> DataDirInfo {
        self.info
            .lock()
            .map(|i| i.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    pub fn path(&self) -> PathBuf {
        self.info().path
    }

    pub fn writable(&self) -> bool {
        self.info().writable
    }

    /// Passa in sola lettura per il resto della sessione (es. «Scrivi sui dati reali» spento) e lo
    /// dice a chi ascolta.
    pub fn set_readonly(&self, reason: ReadonlyReason) {
        let changed = {
            let mut info = self.info.lock().unwrap_or_else(|e| e.into_inner());
            if !info.writable && info.readonly_reason.as_ref() == Some(&reason) {
                return;
            }
            info.writable = false;
            info.readonly_reason = Some(reason);
            info.clone()
        };
        if let Ok(g) = self.on_change.lock() {
            if let Some(f) = g.as_ref() {
                f(&changed);
            }
        }
    }

    /// `Ok` se adesso si può scrivere. Da chiamare subito prima di ogni scrittura.
    pub fn check(&self) -> CortexResult<()> {
        let changed = {
            let mut info = self.info.lock().unwrap_or_else(|e| e.into_inner());
            if !info.writable {
                return Err(CortexError::ReadOnly(readonly_message(
                    info.readonly_reason.as_ref(),
                )));
            }
            if info.isolated || !self.probe.swift_app_running() {
                return Ok(());
            }
            info.writable = false;
            info.readonly_reason = Some(ReadonlyReason::SwiftAppRunning);
            info.clone()
        };
        if let Ok(g) = self.on_change.lock() {
            if let Some(f) = g.as_ref() {
                f(&changed);
            }
        }
        Err(CortexError::ReadOnly(readonly_message(
            changed.readonly_reason.as_ref(),
        )))
    }
}
