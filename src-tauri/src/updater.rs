use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/pbdworks/NgeBackup/releases?per_page=10";
const REPO_URL: &str = "https://github.com/pbdworks/NgeBackup";
const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppVersionInfo {
    pub version: String,
    pub install_kind: String,
    pub repo_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub is_prerelease: bool,
    pub install_kind: String,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub download_url: Option<String>,
    pub checksum_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub phase: String,
    pub downloaded: u64,
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    assets: Vec<GhAsset>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn detect_install_kind() -> &'static str {
    if std::env::var_os("APPIMAGE").is_some() {
        "appimage"
    } else if cfg!(target_os = "linux") {
        "deb"
    } else {
        "other"
    }
}

pub fn get_app_version_info() -> AppVersionInfo {
    AppVersionInfo {
        version: current_version().to_string(),
        install_kind: detect_install_kind().to_string(),
        repo_url: REPO_URL.to_string(),
    }
}

fn target_arch_tokens() -> &'static [&'static str] {
    match std::env::consts::ARCH {
        "x86_64" => &["amd64", "x86_64"],
        "aarch64" => &["arm64", "aarch64"],
        _ => &[],
    }
}

fn select_release_asset<'a>(
    assets: &'a [GhAsset],
    install_kind: &str,
    arch_tokens: &[&str],
) -> Option<&'a GhAsset> {
    let ext = match install_kind {
        "appimage" => ".appimage",
        "deb" => ".deb",
        _ => return None,
    };

    let candidates: Vec<&GhAsset> = assets
        .iter()
        .filter(|a| a.name.to_ascii_lowercase().ends_with(ext))
        .collect();

    if candidates.is_empty() {
        return None;
    }

    if !arch_tokens.is_empty() {
        if let Some(arch_match) = candidates.iter().copied().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            arch_tokens.iter().any(|tok| lower.contains(tok))
        }) {
            return Some(arch_match);
        }
    }

    candidates.into_iter().next()
}

fn parse_sha256sums(content: &str, asset_name: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        let file = parts.next()?.trim().trim_start_matches('*');
        if file == asset_name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("Gagal membuka file update: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Gagal membaca file update: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    Ok(out)
}

fn pick_best_release<'a>(
    releases: &'a [GhRelease],
    current: &semver::Version,
) -> Option<(&'a GhRelease, semver::Version)> {
    let include_prereleases = !current.pre.is_empty();
    let mut best: Option<(&'a GhRelease, semver::Version)> = None;

    for rel in releases {
        if rel.draft {
            continue;
        }
        if !include_prereleases && rel.prerelease {
            continue;
        }
        let tag = rel.tag_name.trim().trim_start_matches('v');
        let Ok(ver) = semver::Version::parse(tag) else {
            continue;
        };
        let replace = match &best {
            None => true,
            Some((_, best_ver)) => ver > *best_ver,
        };
        if replace {
            best = Some((rel, ver));
        }
    }

    best
}

fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("NgeBackup/{}", current_version()))
        .timeout(Duration::from_secs(300))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Gagal menyiapkan HTTP client: {e}"))
}

pub async fn check_for_updates() -> Result<UpdateInfo, String> {
    let current_str = current_version().to_string();
    let current_ver = semver::Version::parse(&current_str)
        .map_err(|e| format!("Versi aplikasi tidak valid: {e}"))?;
    let install_kind = detect_install_kind();

    let client = build_http_client()?;
    let resp = client
        .get(GITHUB_RELEASES_API)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Tidak dapat menghubungi GitHub: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API mengembalikan status {}", resp.status()));
    }

    let releases: Vec<GhRelease> = resp
        .json()
        .await
        .map_err(|e| format!("Gagal membaca daftar rilis GitHub: {e}"))?;

    let Some((rel, latest_ver)) = pick_best_release(&releases, &current_ver) else {
        return Ok(UpdateInfo {
            current_version: current_str.clone(),
            latest_version: current_str,
            update_available: false,
            is_prerelease: false,
            install_kind: install_kind.to_string(),
            release_name: String::new(),
            release_notes: String::new(),
            release_url: format!("{REPO_URL}/releases"),
            published_at: None,
            asset_name: None,
            asset_size: None,
            download_url: None,
            checksum_url: None,
        });
    };

    let matched_asset = select_release_asset(&rel.assets, install_kind, target_arch_tokens());
    let checksum_asset = rel.assets.iter().find(|a| a.name == "SHA256SUMS.txt");

    Ok(UpdateInfo {
        current_version: current_str,
        latest_version: latest_ver.to_string(),
        update_available: latest_ver > current_ver,
        is_prerelease: rel.prerelease,
        install_kind: install_kind.to_string(),
        release_name: rel.name.clone().unwrap_or_else(|| rel.tag_name.clone()),
        release_notes: rel.body.clone().unwrap_or_default(),
        release_url: rel.html_url.clone(),
        published_at: rel.published_at.clone(),
        asset_name: matched_asset.map(|a| a.name.clone()),
        asset_size: matched_asset.map(|a| a.size),
        download_url: matched_asset.map(|a| a.browser_download_url.clone()),
        checksum_url: checksum_asset.map(|a| a.browser_download_url.clone()),
    })
}

fn emit_progress(app: &AppHandle, phase: &str, downloaded: u64, total: Option<u64>) {
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            phase: phase.to_string(),
            downloaded,
            total,
        },
    );
}

#[cfg(target_os = "linux")]
fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let perms = fs::Permissions::from_mode(mode);
    fs::set_permissions(path, perms).map_err(|e| format!("Gagal mengatur izin file: {e}"))
}

#[cfg(target_os = "linux")]
fn install_linux_package(
    app: &AppHandle,
    final_path: &Path,
    asset_name: &str,
    install_kind: &str,
) -> Result<(), String> {
    use std::process::{Command, Stdio};

    if install_kind == "appimage" {
        let target = std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .ok_or_else(|| "Path AppImage saat ini tidak ditemukan.".to_string())?;
        set_mode(final_path, 0o755)?;
        if fs::rename(final_path, &target).is_err() {
            fs::copy(final_path, &target)
                .map_err(|e| format!("Gagal mengganti file AppImage: {e}"))?;
            let _ = fs::remove_file(final_path);
        }
        set_mode(&target, 0o755)?;
        emit_progress(app, "Done", 0, None);

        let _ = Command::new("sh")
            .arg("-c")
            .arg("sleep 1; nohup \"$1\" >/dev/null 2>&1 &")
            .arg("--")
            .arg(&target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        app.exit(0);
        return Ok(());
    }

    // Install .deb package via pkexec + apt-get using a world-readable temp copy in /tmp
    let tmp_deb = PathBuf::from("/tmp").join(asset_name);
    fs::copy(final_path, &tmp_deb)
        .map_err(|e| format!("Gagal menyiapkan paket instalasi di /tmp: {e}"))?;
    let _ = set_mode(&tmp_deb, 0o644);

    let output = Command::new("pkexec")
        .arg("apt-get")
        .arg("install")
        .arg("-y")
        .arg("-o")
        .arg("Dpkg::Options::=--force-confdef")
        .arg("-o")
        .arg("Dpkg::Options::=--force-confold")
        .arg(&tmp_deb)
        .output();

    let _ = fs::remove_file(&tmp_deb);

    let out = output.map_err(|e| format!("Gagal menjalankan pkexec apt-get: {e}"))?;
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        if code == 126 || code == 127 {
            return Err("Instalasi update dibatalkan oleh pengguna.".to_string());
        }
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Err(format!("Gagal memasang update (kode {code}): {detail}"));
    }

    emit_progress(app, "Done", 0, None);
    let _ = Command::new("sh")
        .arg("-c")
        .arg("sleep 1; nohup /usr/bin/ngebackup >/dev/null 2>&1 &")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    app.exit(0);
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn install_linux_package(
    _app: &AppHandle,
    _final_path: &Path,
    _asset_name: &str,
    _install_kind: &str,
) -> Result<(), String> {
    Err("Instalasi update otomatis saat ini hanya didukung di Linux (.deb / AppImage).".to_string())
}

pub async fn download_and_install_update(app: &AppHandle, info: UpdateInfo) -> Result<String, String> {
    let download_url = info
        .download_url
        .clone()
        .ok_or_else(|| "URL paket update tidak tersedia untuk sistem ini.".to_string())?;
    let asset_name = info
        .asset_name
        .clone()
        .ok_or_else(|| "Nama paket update tidak tersedia.".to_string())?;

    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| format!("Gagal mengakses folder cache: {e}"))?;
    let updates_dir = cache_dir.join("updates");
    fs::create_dir_all(&updates_dir)
        .map_err(|e| format!("Gagal membuat folder updates: {e}"))?;

    let part_path = updates_dir.join(format!("{asset_name}.part"));
    let final_path = updates_dir.join(&asset_name);

    let client = build_http_client()?;
    let mut resp = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| format!("Gagal mengunduh update: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Gagal mengunduh update (HTTP {})", resp.status()));
    }

    let total = resp.content_length().or(info.asset_size);
    emit_progress(app, "Downloading", 0, total);

    let mut out_file =
        File::create(&part_path).map_err(|e| format!("Gagal membuat file sementara: {e}"))?;
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Koneksi unduhan terputus: {e}"))?
    {
        out_file
            .write_all(&chunk)
            .map_err(|e| format!("Gagal menyimpan unduhan: {e}"))?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if last_emit.elapsed() >= PROGRESS_MIN_INTERVAL {
            emit_progress(app, "Downloading", downloaded, total);
            last_emit = Instant::now();
        }
    }
    out_file
        .flush()
        .map_err(|e| format!("Gagal menyelesaikan penulisan file: {e}"))?;
    drop(out_file);

    emit_progress(app, "Downloading", downloaded, total.or(Some(downloaded)));
    emit_progress(app, "Verifying", downloaded, total.or(Some(downloaded)));

    if let Some(checksum_url) = info.checksum_url.as_deref() {
        let sum_resp = client
            .get(checksum_url)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| format!("Gagal mengunduh SHA256SUMS.txt: {e}"))?;
        if sum_resp.status().is_success() {
            let sum_text = sum_resp
                .text()
                .await
                .map_err(|e| format!("Gagal membaca SHA256SUMS.txt: {e}"))?;
            if let Some(expected_sha) = parse_sha256sums(&sum_text, &asset_name) {
                let path_for_hash = part_path.clone();
                let actual_sha = tauri::async_runtime::spawn_blocking(move || sha256_file_hex(&path_for_hash))
                    .await
                    .map_err(|e| format!("Gagal memverifikasi checksum: {e}"))??;
                if actual_sha != expected_sha {
                    let _ = fs::remove_file(&part_path);
                    return Err("Verifikasi checksum SHA-256 tidak cocok; unduhan dibatalkan.".to_string());
                }
            }
        }
    }

    fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Gagal memindahkan paket terverifikasi: {e}"))?;

    emit_progress(app, "Installing", downloaded, total.or(Some(downloaded)));

    let app_clone = app.clone();
    let final_clone = final_path.clone();
    let install_kind = info.install_kind.clone();
    tauri::async_runtime::spawn_blocking(move || {
        install_linux_package(&app_clone, &final_clone, &asset_name, &install_kind)
    })
    .await
    .map_err(|e| format!("Gagal menjalankan instalasi: {e}"))??;

    Ok(final_path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_release(tag: &str, prerelease: bool, draft: bool) -> GhRelease {
        GhRelease {
            tag_name: tag.to_string(),
            name: Some(format!("NgeBackup {tag}")),
            body: None,
            html_url: format!("{REPO_URL}/releases/tag/{tag}"),
            draft,
            prerelease,
            published_at: None,
            assets: vec![
                GhAsset {
                    name: format!("NgeBackup_{}_amd64.deb", tag.trim_start_matches('v')),
                    size: 7_800_000,
                    browser_download_url: "https://example.com/app.deb".into(),
                },
                GhAsset {
                    name: format!("NgeBackup_{}_amd64.AppImage", tag.trim_start_matches('v')),
                    size: 85_000_000,
                    browser_download_url: "https://example.com/app.AppImage".into(),
                },
            ],
        }
    }

    #[test]
    fn test_semver_selection_beta_and_stable() {
        let releases = vec![
            make_release("v0.0.1-beta", true, false),
            make_release("v0.0.3-beta", true, false),
            make_release("v0.1.0-rc.1", true, true), // draft must be skipped
        ];

        // Beta current sees higher beta
        let beta_cur = semver::Version::parse("0.0.2-beta").unwrap();
        let (_, best_beta) = pick_best_release(&releases, &beta_cur).unwrap();
        assert_eq!(best_beta.to_string(), "0.0.3-beta");
        assert!(best_beta > beta_cur);

        // Stable current skips prereleases until stable release exists
        let stable_cur = semver::Version::parse("0.1.0").unwrap();
        assert!(pick_best_release(&releases, &stable_cur).is_none());

        let mut with_stable = releases;
        with_stable.push(make_release("v0.2.0", false, false));
        let (_, best_stable) = pick_best_release(&with_stable, &stable_cur).unwrap();
        assert_eq!(best_stable.to_string(), "0.2.0");
    }

    #[test]
    fn test_parse_sha256sums() {
        let sample = "\
85858808  NgeBackup_0.0.2-beta_amd64.AppImage
abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789  NgeBackup_0.0.2-beta_amd64.AppImage
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef *NgeBackup_0.0.2-beta_amd64.deb
";
        assert_eq!(
            parse_sha256sums(sample, "NgeBackup_0.0.2-beta_amd64.deb").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            parse_sha256sums(sample, "NgeBackup_0.0.2-beta_amd64.AppImage").as_deref(),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
        );
        assert!(parse_sha256sums(sample, "missing.deb").is_none());
    }

    #[test]
    fn test_select_release_asset_deb_and_appimage() {
        let rel = make_release("v0.0.2-beta", true, false);
        let deb = select_release_asset(&rel.assets, "deb", &["amd64", "x86_64"]).unwrap();
        assert_eq!(deb.name, "NgeBackup_0.0.2-beta_amd64.deb");

        let appimg = select_release_asset(&rel.assets, "appimage", &["amd64", "x86_64"]).unwrap();
        assert_eq!(appimg.name, "NgeBackup_0.0.2-beta_amd64.AppImage");
    }
}
