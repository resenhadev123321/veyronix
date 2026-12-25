use serde::Deserialize;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/resenhadev123321/veyronix/releases/latest";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub notes: String,
    pub asset_name: String,
    pub download_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate(String),
    Available {
        tag: String,
        notes: String,
        asset_name: String,
        download_url: String,
    },
    Downloading(u8),
    ReadyToRestart(PathBuf),
    Error(String),
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    body: Option<String>,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let core = clean.split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(remote_tag: &str, current: &str) -> bool {
    match (parse_semver(remote_tag), parse_semver(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

fn target_asset_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Veyronix-windows-x64.exe"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "Veyronix-linux-x64"
    }
}

/// Remove leftover `.old` executable from a previous Windows self-update.
pub fn cleanup_old_binary() {
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_extension("old.exe");
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
        let old_nix = exe.with_extension("old");
        if old_nix.exists() {
            let _ = std::fs::remove_file(old_nix);
        }
    }
}

pub fn check_latest_release() -> Result<Option<ReleaseInfo>, String> {
    let resp = ureq::get(GITHUB_LATEST_RELEASE_API)
        .set("User-Agent", "Veyronix-Updater/0.1")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Falha ao consultar GitHub: {e}"))?;

    let rel: GhRelease = resp
        .into_json()
        .map_err(|e| format!("Resposta inválida do GitHub: {e}"))?;

    if !is_newer_version(&rel.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    let wanted = target_asset_name();
    let asset = rel
        .assets
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| format!("Versão {} encontrada, mas sem binário {}", rel.tag_name, wanted))?;

    Ok(Some(ReleaseInfo {
        tag: rel.tag_name,
        notes: rel.body.unwrap_or_default(),
        asset_name: asset.name,
        download_url: asset.browser_download_url,
    }))
}

pub fn spawn_check_updates(slot: Arc<Mutex<UpdateState>>, silent_if_current: bool) {
    {
        let mut st = slot.lock().unwrap();
        if matches!(
            *st,
            UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::ReadyToRestart(_)
        ) {
            return;
        }
        *st = UpdateState::Checking;
    }

    std::thread::spawn(move || match check_latest_release() {
        Ok(Some(info)) => {
            *slot.lock().unwrap() = UpdateState::Available {
                tag: info.tag,
                notes: info.notes,
                asset_name: info.asset_name,
                download_url: info.download_url,
            };
        }
        Ok(None) => {
            let mut st = slot.lock().unwrap();
            *st = if silent_if_current {
                UpdateState::Idle
            } else {
                UpdateState::UpToDate(format!("v{CURRENT_VERSION}"))
            };
        }
        Err(e) => {
            let mut st = slot.lock().unwrap();
            *st = if silent_if_current {
                UpdateState::Idle
            } else {
                UpdateState::Error(e)
            };
        }
    });
}

pub fn spawn_download_and_apply(slot: Arc<Mutex<UpdateState>>, download_url: String) {
    {
        let mut st = slot.lock().unwrap();
        if matches!(*st, UpdateState::Downloading(_)) {
            return;
        }
        *st = UpdateState::Downloading(0);
    }

    std::thread::spawn(move || {
        match download_and_replace(&slot, &download_url) {
            Ok(exe_path) => {
                *slot.lock().unwrap() = UpdateState::ReadyToRestart(exe_path);
            }
            Err(e) => {
                *slot.lock().unwrap() = UpdateState::Error(e);
            }
        }
    });
}

fn download_and_replace(slot: &Arc<Mutex<UpdateState>>, url: &str) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let parent = exe
        .parent()
        .ok_or_else(|| "Diretório do executável inválido".to_string())?;
    let tmp_path = parent.join(format!("veyronix_update_{}.tmp", std::process::id()));

    let resp = ureq::get(url)
        .set("User-Agent", "Veyronix-Updater/0.1")
        .call()
        .map_err(|e| format!("Erro no download: {e}"))?;

    let total_len = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);

    let mut reader = resp.into_reader();
    let mut out = std::fs::File::create(&tmp_path)
        .map_err(|e| format!("Erro ao criar arquivo temporário: {e}"))?;

    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Erro lendo atualização: {e}"))?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut out, &buf[..n])
            .map_err(|e| format!("Erro gravando atualização: {e}"))?;
        downloaded += n as u64;
        if total_len > 0 {
            let pct = ((downloaded * 100) / total_len).min(99) as u8;
            *slot.lock().unwrap() = UpdateState::Downloading(pct);
        }
    }
    drop(out);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o755));
        let backup = exe.with_extension("old");
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(&exe, &backup)
            .map_err(|e| format!("Erro ao substituir executável atual: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp_path, &exe) {
            let _ = std::fs::rename(&backup, &exe);
            return Err(format!("Erro ao finalizar atualização: {e}"));
        }
        let _ = std::fs::remove_file(&backup);
    }

    #[cfg(windows)]
    {
        let backup = exe.with_extension("old.exe");
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(&exe, &backup)
            .map_err(|e| format!("Erro ao mover executável atual: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp_path, &exe) {
            let _ = std::fs::rename(&backup, &exe);
            return Err(format!("Erro ao aplicar novo executável: {e}"));
        }
    }

    Ok(exe)
}

pub fn restart_into(exe: &PathBuf) {
    let _ = std::process::Command::new(exe).spawn();
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("v0.1.1", "0.1.0"));
        assert!(is_newer_version("v0.2.0", "0.1.9"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(!is_newer_version("v0.1.0", "0.1.0"));
        assert!(!is_newer_version("v0.0.9", "0.1.0"));
        assert!(!is_newer_version("invalid", "0.1.0"));
    }
}
