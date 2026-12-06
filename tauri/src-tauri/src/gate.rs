//! The write gate: every write in the data folder goes through `check()`.
//!
//! Read-only decided at startup (protected real data, another instance, folder not writable) → no
//! writes. On the real folder the Swift app is checked again **before every write** (not only at
//! startup): if it is open, the write does not happen, the folder becomes read-only for the rest of
//! the session and the listener (`on_change`) tells the UI with the banner. On the isolated folder
//! (`CORTEX_DATA_DIR` in `/tmp`) the Swift app works on another folder and does not matter, as in T0.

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
            "Read-only: the real data is protected until you do the switch-over (Settings › Data)."
                .into()
        }
        Some(ReadonlyReason::OtherInstance { app, pid }) => {
            format!("Read-only: another Cortex instance ({app}, pid {pid}) is using this folder.")
        }
        Some(ReadonlyReason::SwiftAppRunning) => {
            "Read-only: the Cortex Swift app is open on this data.".into()
        }
        Some(ReadonlyReason::NotWritable) | None => {
            "Read-only: the data folder is not writable.".into()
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

    /// Becomes read-only for the rest of the session (e.g. «Write to real data» turned off) and tells
    /// the listeners.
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

    /// `Ok` if writing is possible now. Call it right before every write.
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
