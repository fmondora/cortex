#![allow(dead_code)]
//! Aiuti condivisi dai test: cartelle solo sotto /tmp, sonda dei processi finta.

use cortex_tauri_lib::data_dir::ProcessProbe;
use std::path::{Path, PathBuf};

/// Una cartella temporanea sotto /tmp (mai la vera Application Support).
pub fn tmp() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("cortex-tauri-test-")
        .tempdir_in("/tmp")
        .expect("tempdir in /tmp")
}

pub struct FakeProbe {
    pub swift: bool,
    pub alive: Vec<u32>,
    pub own: u32,
}

impl FakeProbe {
    pub fn quiet() -> Self {
        FakeProbe {
            swift: false,
            alive: vec![],
            own: 4242,
        }
    }
}

impl ProcessProbe for FakeProbe {
    fn swift_app_running(&self) -> bool {
        self.swift
    }
    fn pid_alive(&self, pid: u32) -> bool {
        pid == self.own || self.alive.contains(&pid)
    }
    fn own_pid(&self) -> u32 {
        self.own
    }
}

/// Scrive la fixture Swift `projects-swift.json` in `data`, con le cartelle dei progetti sotto `root`.
pub fn write_projects_fixture(data: &Path, root: &Path) {
    let src = include_str!("../fixtures/projects-swift.json");
    let escaped = root.to_string_lossy().replace('/', "\\/");
    std::fs::write(
        data.join("projects.json"),
        src.replace("__ROOT__", &escaped),
    )
    .unwrap();
}

/// Elenco (nome, mtime) di una cartella, per dire «nulla è cambiato».
pub fn snapshot(dir: &Path) -> Vec<(PathBuf, std::time::SystemTime)> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (e.path(), e.metadata().unwrap().modified().unwrap())
        })
        .collect();
    v.sort();
    v
}
