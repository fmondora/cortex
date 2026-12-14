// T35 (docs/impl/T35-updates-in-about.md §1.4): the build's identity for About («0.2.0 · <commit> · <date>»):
// CORTEX_COMMIT, the short commit hash (`git rev-parse --short=7 HEAD`, the same hash scripts/tauri.mjs gives
// CFBundleVersion; «unknown» without git), and CORTEX_BUILD_DATE, the UTC date of the build that compiled this commit
// (YYYY-MM-DD). Both may be given in the environment (a hex hash, a date) instead.
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Days since 1970-01-01 → (year, month, day), proleptic Gregorian (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn main() {
    println!("cargo:rerun-if-env-changed=CORTEX_COMMIT");
    println!("cargo:rerun-if-env-changed=CORTEX_BUILD_DATE");
    let hex = |s: &str| s.len() >= 7 && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let commit = std::env::var("CORTEX_COMMIT")
        .ok()
        .filter(|c| hex(c))
        .map(|c| c[..7].to_lowercase())
        .or_else(|| git(&["rev-parse", "--short=7", "HEAD"]).filter(|c| hex(c)))
        .unwrap_or_else(|| "unknown".into());
    // A new commit (HEAD or the branch it points to moves) rebuilds the identity.
    if let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head}");
    }
    if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
        if let Some(path) = git(&["rev-parse", "--git-path", &branch]) {
            if std::path::Path::new(&path).exists() {
                println!("cargo:rerun-if-changed={path}");
            }
        }
    }
    let date = std::env::var("CORTEX_BUILD_DATE")
        .ok()
        .filter(|d| d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-')
        .unwrap_or_else(|| {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let (y, m, d) = civil(secs.div_euclid(86_400));
            format!("{y:04}-{m:02}-{d:02}")
        });
    println!("cargo:rustc-env=CORTEX_COMMIT={commit}");
    println!("cargo:rustc-env=CORTEX_BUILD_DATE={date}");
    tauri_build::build()
}
