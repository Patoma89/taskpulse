use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Current crate version embedded at compile time.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const APPCENTER_LATEST_URL: &str = "https://patoma89.github.io/taskpulse/latest.json";
const GITHUB_API_LATEST_URL: &str =
    "https://api.github.com/repos/Patoma89/taskpulse/releases/latest";
const ALLOWED_DOWNLOAD_PREFIX: &str = "https://github.com/Patoma89/taskpulse/releases/download/";
const RELEASES_PAGE_URL: &str = "https://github.com/Patoma89/taskpulse/releases";
const MIN_EXE_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReleaseInfo {
    pub version: String,
    pub tag: String,
    pub asset_name: String,
    pub download_url: String,
    pub release_url: String,
    pub notes_summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate { current: String, latest: String },
    Available(UpdateReleaseInfo),
}

#[derive(Deserialize)]
struct AppCenterLatestJson {
    version: String,
    tag: String,
    asset: String,
    url: String,
}

#[derive(Deserialize)]
struct GitHubReleaseJson {
    tag_name: String,
    html_url: Option<String>,
    body: Option<String>,
    assets: Option<Vec<GitHubAssetJson>>,
}

#[derive(Deserialize)]
struct GitHubAssetJson {
    name: String,
    browser_download_url: String,
}

/// Parses a `major.minor.patch` semver string, ignoring optional `v`/`V` prefix and pre-release suffix.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let core = stripped.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next()?.parse::<u32>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` when `candidate` is strictly newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Restricts in-app binary downloads to official GitHub Release `.exe` assets for this repository.
pub fn is_allowed_download_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with(ALLOWED_DOWNLOAD_PREFIX)
        && trimmed.to_ascii_lowercase().ends_with(".exe")
        && !trimmed.contains("..")
}

/// Queries GitHub Releases or App Center (`latest.json`) and checks whether a newer version exists.
pub fn check_for_updates(download_source: &str) -> Result<UpdateCheckOutcome, String> {
    let prefer_github = download_source.eq_ignore_ascii_case("github");
    let first = if prefer_github {
        fetch_from_github_api()
    } else {
        fetch_from_appcenter()
    };

    let info = match first {
        Ok(i) => i,
        Err(first_err) => {
            let fallback = if prefer_github {
                fetch_from_appcenter()
            } else {
                fetch_from_github_api()
            };
            fallback.map_err(|second_err| {
                format!("No se pudo consultar actualizaciones ({first_err}; {second_err}).")
            })?
        }
    };

    if !is_allowed_download_url(&info.download_url) {
        return Err("La URL de descarga reportada no pertenece al repositorio oficial.".to_string());
    }

    if is_newer_version(CURRENT_VERSION, &info.version) {
        Ok(UpdateCheckOutcome::Available(info))
    } else {
        Ok(UpdateCheckOutcome::UpToDate {
            current: CURRENT_VERSION.to_string(),
            latest: info.version,
        })
    }
}

fn fetch_from_appcenter() -> Result<UpdateReleaseInfo, String> {
    let body = http_get_string(APPCENTER_LATEST_URL)?;
    let parsed: AppCenterLatestJson =
        serde_json::from_str(&body).map_err(|e| format!("latest.json inválido: {e}"))?;
    let version = parsed.version.trim().trim_start_matches(['v', 'V']).to_string();
    let tag = parsed.tag.trim().to_string();
    let release_url = format!("{RELEASES_PAGE_URL}/tag/{tag}");
    Ok(UpdateReleaseInfo {
        version,
        tag,
        asset_name: parsed.asset.trim().to_string(),
        download_url: parsed.url.trim().to_string(),
        release_url,
        notes_summary: None,
    })
}

fn fetch_from_github_api() -> Result<UpdateReleaseInfo, String> {
    let body = http_get_string(GITHUB_API_LATEST_URL)?;
    let parsed: GitHubReleaseJson =
        serde_json::from_str(&body).map_err(|e| format!("respuesta GitHub inválida: {e}"))?;
    let tag = parsed.tag_name.trim().to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    let asset = parsed
        .assets
        .unwrap_or_default()
        .into_iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        .ok_or_else(|| "El release no contiene ejecutable .exe portable.".to_string())?;
    let notes_summary = parsed.body.and_then(|b| {
        let trimmed = b.trim();
        if trimmed.is_empty() {
            None
        } else {
            let preview: String = trimmed.lines().take(6).collect::<Vec<_>>().join("\n");
            Some(preview)
        }
    });
    let release_url = parsed
        .html_url
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| format!("{RELEASES_PAGE_URL}/tag/{tag}"));
    Ok(UpdateReleaseInfo {
        version,
        tag,
        asset_name: asset.name,
        download_url: asset.browser_download_url,
        release_url,
        notes_summary,
    })
}

/// Downloads the official portable `.exe` to a temporary staging path and validates its PE header.
pub fn download_and_prepare_update(info: &UpdateReleaseInfo) -> Result<PathBuf, String> {
    if !is_allowed_download_url(&info.download_url) {
        return Err("URL de descarga no permitida.".to_string());
    }

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("No se pudo ubicar el ejecutable actual: {e}"))?;
    let staging_path = choose_staging_path(&current_exe)?;

    http_download_file(&info.download_url, &staging_path)?;

    let meta = std::fs::metadata(&staging_path)
        .map_err(|e| format!("No se pudo verificar el archivo descargado: {e}"))?;
    if meta.len() < MIN_EXE_BYTES {
        let _ = std::fs::remove_file(&staging_path);
        return Err("El archivo descargado está incompleto o es demasiado pequeño.".to_string());
    }

    let mut file = std::fs::File::open(&staging_path)
        .map_err(|e| format!("No se pudo abrir el ejecutable descargado: {e}"))?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)
        .map_err(|e| format!("No se pudo leer la cabecera PE: {e}"))?;
    if &magic != b"MZ" {
        let _ = std::fs::remove_file(&staging_path);
        return Err("El archivo descargado no es un ejecutable de Windows válido.".to_string());
    }

    Ok(staging_path)
}

fn choose_staging_path(current_exe: &Path) -> Result<PathBuf, String> {
    if let Some(parent) = current_exe.parent() {
        let candidate = parent.join(".taskpulse-update.exe.new");
        let probe = parent.join(".taskpulse-write-probe");
        if std::fs::write(&probe, b"ok").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return Ok(candidate);
        }
    }
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("RustyTasks");
    std::fs::create_dir_all(&base)
        .map_err(|e| format!("No se pudo crear la carpeta temporal de actualización: {e}"))?;
    Ok(base.join("taskpulse-update.exe.new"))
}

#[cfg(windows)]
fn http_get_string(url: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
                  $resp = Invoke-WebRequest -UseBasicParsing -TimeoutSec 12 -Headers @{ 'User-Agent' = 'TaskPulse-Updater' } -Uri $env:TP_UPD_URL; \
                  [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
                  Write-Output $resp.Content";

    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("TP_UPD_URL", url)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("No se pudo ejecutar PowerShell: {e}"))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let msg = err.lines().next().unwrap_or("error de red").trim();
        return Err(msg.to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(not(windows))]
fn http_get_string(_url: &str) -> Result<String, String> {
    Err("La comprobación in-app solo está disponible en Windows.".to_string())
}

#[cfg(windows)]
fn http_download_file(url: &str, dest: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
                  $ProgressPreference = 'SilentlyContinue'; \
                  Invoke-WebRequest -UseBasicParsing -TimeoutSec 90 -Headers @{ 'User-Agent' = 'TaskPulse-Updater' } -Uri $env:TP_UPD_URL -OutFile $env:TP_UPD_DEST";

    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("TP_UPD_URL", url)
        .env("TP_UPD_DEST", dest)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("No se pudo iniciar la descarga: {e}"))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let msg = err.lines().next().unwrap_or("falló la descarga").trim();
        return Err(format!("Error al descargar actualización: {msg}"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn http_download_file(_url: &str, _dest: &Path) -> Result<(), String> {
    Err("La descarga in-app solo está disponible en Windows.".to_string())
}

/// Spawns a detached helper process that waits for this PID to exit, swaps the executable,
/// and relaunches the updated TaskPulse binary.
#[cfg(windows)]
pub fn launch_update_swapper(staged_exe: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("No se pudo ubicar el ejecutable actual: {e}"))?;
    let pid = std::process::id().to_string();

    let script = "$oldPid = [int]$env:TP_OLD_PID; \
                  $src = $env:TP_STAGED_EXE; \
                  $dst = $env:TP_TARGET_EXE; \
                  for ($i = 0; $i -lt 50; $i++) { \
                    if (-not (Get-Process -Id $oldPid -ErrorAction SilentlyContinue)) { break } \
                    Start-Sleep -Milliseconds 300; \
                  } \
                  for ($j = 0; $j -lt 20; $j++) { \
                    try { \
                      Move-Item -Force -Path $src -Destination $dst -ErrorAction Stop; \
                      break; \
                    } catch { \
                      Start-Sleep -Milliseconds 300; \
                    } \
                  } \
                  if (Test-Path $dst) { Start-Process -FilePath $dst }";

    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("TP_OLD_PID", pid)
        .env("TP_STAGED_EXE", staged_exe)
        .env("TP_TARGET_EXE", current_exe)
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .map_err(|e| format!("No se pudo iniciar el instalador de actualización: {e}"))?;

    Ok(())
}

#[cfg(not(windows))]
pub fn launch_update_swapper(_staged_exe: &Path) -> Result<(), String> {
    Err("La instalación en caliente solo está disponible en Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_ordering() {
        assert_eq!(parse_semver("v0.2.1"), Some((0, 2, 1)));
        assert_eq!(parse_semver("V1.10.3-beta.1"), Some((1, 10, 3)));
        assert_eq!(parse_semver("invalid"), None);
        assert!(is_newer_version("0.2.1", "v0.2.2"));
        assert!(is_newer_version("0.2.1", "0.3.0"));
        assert!(is_newer_version("0.2.1", "1.0.0"));
        assert!(!is_newer_version("0.2.1", "v0.2.1"));
        assert!(!is_newer_version("0.2.1", "0.2.0"));
    }

    #[test]
    fn rejects_untrusted_or_non_exe_download_urls() {
        assert!(is_allowed_download_url(
            "https://github.com/Patoma89/taskpulse/releases/download/v0.2.2/TaskPulse-v0.2.2-portable-win64.exe"
        ));
        assert!(!is_allowed_download_url(
            "https://evil.example.com/TaskPulse-v0.2.2-portable-win64.exe"
        ));
        assert!(!is_allowed_download_url(
            "https://github.com/Patoma89/taskpulse/releases/download/v0.2.2/notes.txt"
        ));
        assert!(!is_allowed_download_url(
            "https://github.com/Patoma89/taskpulse/releases/download/v0.2.2/../other.exe"
        ));
    }
}
