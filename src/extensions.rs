use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentScriptRule {
    pub matches: Vec<String>,
    pub exclude_matches: Vec<String>,
    pub js: Vec<String>,
    pub css: Vec<String>,
    pub run_at: String,
    pub all_frames: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionManifestInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub has_background: bool,
    pub has_side_panel: bool,
    pub has_action: bool,
    pub content_scripts: Vec<ContentScriptRule>,
}

/// Extracts a 32-character Chrome Web Store extension ID (`a`..`p`) from a URL or raw ID.
pub fn parse_webstore_extension_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if is_valid_extension_id(trimmed) {
        return Some(trimmed.to_ascii_lowercase());
    }
    let candidate_source = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    for segment in candidate_source.split('/').rev() {
        let seg = segment.trim();
        if is_valid_extension_id(seg) {
            return Some(seg.to_ascii_lowercase());
        }
    }
    None
}

pub fn is_valid_extension_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'a'..=b'p' | b'A'..=b'P'))
}

/// Chrome version the Web Store update service should think we are running.
///
/// update2 answers `204 No Content` (an empty body with a success status,
/// not an error) when the extension's current version declares a
/// `minimum_chrome_version` above this value — e.g. "Muse from Meta"
/// v2.1.86 requires Chrome 137, so the old hardcoded 131.0.0.0 got an
/// empty response and every install failed with "empty extension archive".
/// Keep this near current Chrome stable; bump it when installs of new
/// extensions start returning 204 again.
pub const CRX_PRODVERSION_PRIMARY: &str = "142.0.0.0";

/// Legacy fallback: a few older packages are only offered to older
/// clients, so an empty primary response is retried once at this version.
pub const CRX_PRODVERSION_LEGACY: &str = "131.0.0.0";

pub fn crx_download_url(ext_id: &str) -> String {
    crx_download_url_for(ext_id, CRX_PRODVERSION_PRIMARY)
}

pub fn crx_download_url_for(ext_id: &str, prodversion: &str) -> String {
    format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&acceptformat=crx2,crx3&prodversion={prodversion}&x=id%3D{ext_id}%26installsource%3Dondemand%26uc"
    )
}

/// Locates the ZIP payload slice inside a CRX2, CRX3, or raw ZIP buffer.
pub fn crx_zip_slice(bytes: &[u8]) -> Result<&[u8], String> {
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return Ok(bytes);
    }
    if bytes.len() < 12 || &bytes[0..4] != b"Cr24" {
        return Err("Not a valid Chrome .crx or .zip extension archive".to_string());
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let offset = match version {
        2 => {
            if bytes.len() < 16 {
                return Err("Truncated CRX2 header".to_string());
            }
            let pub_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            let sig_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
            16usize
                .checked_add(pub_len)
                .and_then(|v| v.checked_add(sig_len))
                .ok_or_else(|| "CRX2 header length overflow".to_string())?
        }
        3 => {
            let hdr_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            12usize
                .checked_add(hdr_len)
                .ok_or_else(|| "CRX3 header length overflow".to_string())?
        }
        other => return Err(format!("Unsupported CRX version: {other}")),
    };

    if offset < bytes.len() && bytes[offset..].starts_with(b"PK") {
        return Ok(&bytes[offset..]);
    }
    if let Some(pos) = bytes[12..].windows(4).position(|w| w == b"PK\x03\x04") {
        return Ok(&bytes[12 + pos..]);
    }
    Err("Could not locate ZIP payload inside CRX archive".to_string())
}

/// Unpacks a `.crx` or `.zip` archive safely into `dest_dir` and ensures `manifest.json` exists.
pub fn extract_crx_or_zip_bytes(bytes: &[u8], dest_dir: &Path) -> Result<PathBuf, String> {
    let zip_bytes = crx_zip_slice(bytes)?;
    let _ = std::fs::remove_dir_all(dest_dir);
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("Could not create directory: {e}"))?;

    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| format!("Invalid extension ZIP archive: {e}"))?;

    for idx in 0..archive.len() {
        let mut file = archive
            .by_index(idx)
            .map_err(|e| format!("Failed reading archive entry: {e}"))?;
        let Some(rel_path) = file.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(&rel_path);
        if file.is_dir() {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed creating extension directory: {e}"))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating parent directory: {e}"))?;
        }
        let mut out_file = std::fs::File::create(&out_path)
            .map_err(|e| format!("Failed creating extension file: {e}"))?;
        std::io::copy(&mut file, &mut out_file)
            .map_err(|e| format!("Failed writing extension file: {e}"))?;
    }

    if dest_dir.join("manifest.json").exists() {
        return Ok(dest_dir.to_path_buf());
    }

    // Handle archives wrapped in a single top-level folder (common for GitHub release ZIPs)
    if let Ok(entries) = std::fs::read_dir(dest_dir) {
        let subdirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        if subdirs.len() == 1 && subdirs[0].join("manifest.json").exists() {
            return Ok(subdirs[0].clone());
        }
    }

    let _ = std::fs::remove_dir_all(dest_dir);
    Err("Archive does not contain a Chrome extension manifest.json".to_string())
}

fn resolve_localized_message(ext_dir: &Path, raw: &str, default_locale: Option<&str>) -> String {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("__MSG_") && trimmed.ends_with("__") && trimmed.len() > 8) {
        return trimmed.to_string();
    }
    let key = &trimmed[6..trimmed.len() - 2];
    let locales_dir = ext_dir.join("_locales");
    let mut candidates = Vec::new();
    if let Some(dl) = default_locale {
        candidates.push(locales_dir.join(dl).join("messages.json"));
    }
    candidates.push(locales_dir.join("en").join("messages.json"));
    candidates.push(locales_dir.join("en_US").join("messages.json"));
    if let Ok(entries) = std::fs::read_dir(&locales_dir) {
        for entry in entries.flatten() {
            let p = entry.path().join("messages.json");
            if p.exists() && !candidates.contains(&p) {
                candidates.push(p);
            }
        }
    }

    for path in candidates {
        let Ok(raw_json) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw_json) else {
            continue;
        };
        if let Some(obj) = val.as_object() {
            for (k, v) in obj {
                if k.eq_ignore_ascii_case(key)
                    && let Some(msg) = v.get("message").and_then(|m| m.as_str())
                    && !msg.trim().is_empty()
                {
                    return msg.trim().to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

/// Parses `manifest.json` inside an unpacked extension directory.
pub fn parse_manifest(ext_dir: &Path, fallback_id: &str) -> Result<ExtensionManifestInfo, String> {
    let manifest_path = ext_dir.join("manifest.json");
    let raw = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Could not read manifest.json: {e}"))?;
    let val: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid manifest.json: {e}"))?;

    let default_locale = val.get("default_locale").and_then(|v| v.as_str());
    let raw_name = val
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(fallback_id);
    let name = resolve_localized_message(ext_dir, raw_name, default_locale);
    let version = val
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("1.0")
        .to_string();
    let raw_desc = val
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let description = resolve_localized_message(ext_dir, raw_desc, default_locale);

    let has_background = val.get("background").is_some();
    let has_side_panel = val.get("side_panel").is_some()
        || val
            .get("permissions")
            .and_then(|p| p.as_array())
            .is_some_and(|arr| arr.iter().any(|x| x.as_str() == Some("sidePanel")));
    let has_action = val.get("action").is_some() || val.get("browser_action").is_some();

    let mut content_scripts = Vec::new();
    if let Some(arr) = val.get("content_scripts").and_then(|v| v.as_array()) {
        for item in arr {
            let matches = item
                .get("matches")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let exclude_matches = item
                .get("exclude_matches")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let js = item
                .get("js")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let css = item
                .get("css")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let run_at = item
                .get("run_at")
                .and_then(|v| v.as_str())
                .unwrap_or("document_idle")
                .to_string();
            let all_frames = item
                .get("all_frames")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if !matches.is_empty() && (!js.is_empty() || !css.is_empty()) {
                content_scripts.push(ContentScriptRule {
                    matches,
                    exclude_matches,
                    js,
                    css,
                    run_at,
                    all_frames,
                });
            }
        }
    }

    Ok(ExtensionManifestInfo {
        name,
        version,
        description,
        has_background,
        has_side_panel,
        has_action,
        content_scripts,
    })
}

/// Downloads a `.crx` archive from Chrome Web Store by extension ID and unpacks it.
pub fn download_and_unpack_webstore_extension(
    ext_id: &str,
    extensions_dir: &Path,
) -> Result<(PathBuf, ExtensionManifestInfo), String> {
    if !is_valid_extension_id(ext_id) {
        return Err("Invalid Chrome extension ID".to_string());
    }
    let clean_id = ext_id.to_ascii_lowercase();
    let tmp_crx = std::env::temp_dir().join(format!("pacbrowse-ext-{clean_id}.crx"));
    let _ = std::fs::remove_file(&tmp_crx);

    // The update service returns an empty body (HTTP 204) when it offers
    // no version for the requested prodversion, and both downloaders treat
    // 204 as success — so "download worked, file is empty" is a normal,
    // expected outcome to handle, not an exception. Try the current
    // prodversion first, then the legacy one.
    let mut bytes: Vec<u8> = Vec::new();
    let mut last_status = String::new();
    for prodversion in [CRX_PRODVERSION_PRIMARY, CRX_PRODVERSION_LEGACY] {
        let url = crx_download_url_for(&clean_id, prodversion);
        let outcome = download_binary(&url, &tmp_crx)?;
        last_status = outcome.http_status;
        bytes = std::fs::read(&tmp_crx)
            .map_err(|e| format!("Could not read downloaded .crx file: {e}"))?;
        if !bytes.is_empty() {
            break;
        }
    }
    let _ = std::fs::remove_file(&tmp_crx);

    if bytes.is_empty() {
        return Err(format!(
            "Chrome Web Store returned no package for extension {clean_id} \
             (HTTP {last_status}, 0 bytes downloaded; tried prodversion {} and {}). \
             The update service answers 204 No Content when no version of the \
             extension is offered for the requested Chrome version — the \
             extension may need a newer prodversion in crx_download_url.",
            CRX_PRODVERSION_PRIMARY, CRX_PRODVERSION_LEGACY
        ));
    }

    let dest_dir = extensions_dir.join(&clean_id);
    let unpacked_dir = extract_crx_or_zip_bytes(&bytes, &dest_dir)
        .map_err(|e| format!("{e} (downloaded {} bytes)", bytes.len()))?;
    let info = parse_manifest(&unpacked_dir, &clean_id)?;
    Ok((unpacked_dir, info))
}

/// Unpacks a local `.crx` or `.zip` file into `extensions_dir`.
pub fn install_archive_file(
    archive_path: &Path,
    extensions_dir: &Path,
) -> Result<(String, PathBuf, ExtensionManifestInfo), String> {
    let bytes =
        std::fs::read(archive_path).map_err(|e| format!("Could not read extension file: {e}"))?;
    let stem = archive_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("extension")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    let dest_dir = extensions_dir.join(&stem);
    let unpacked_dir = extract_crx_or_zip_bytes(&bytes, &dest_dir)?;
    let info = parse_manifest(&unpacked_dir, &stem)?;
    Ok((stem, unpacked_dir, info))
}

pub fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dest_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dest_path)?;
        } else {
            std::fs::copy(entry.path(), dest_path)?;
        }
    }
    Ok(())
}

/// Reads `_locales` messages as a JSON string for lightweight `chrome.i18n` shimming.
#[cfg(target_os = "linux")]
pub fn load_locales_json(ext_dir: &Path) -> String {
    let locales_dir = ext_dir.join("_locales");
    for candidate in ["en", "en_US"] {
        let p = locales_dir.join(candidate).join("messages.json");
        if let Ok(raw) = std::fs::read_to_string(&p)
            && serde_json::from_str::<serde_json::Value>(&raw).is_ok()
        {
            return raw;
        }
    }
    if let Ok(entries) = std::fs::read_dir(&locales_dir) {
        for entry in entries.flatten() {
            let p = entry.path().join("messages.json");
            if let Ok(raw) = std::fs::read_to_string(&p)
                && serde_json::from_str::<serde_json::Value>(&raw).is_ok()
            {
                return raw;
            }
        }
    }
    "{}".to_string()
}

/// What a download actually produced, so callers can distinguish
/// "server offered nothing" (HTTP 204, 0 bytes) from a real package.
#[allow(dead_code)]
pub struct DownloadOutcome {
    pub http_status: String,
    pub bytes: u64,
}

fn download_binary(url: &str, out_path: &Path) -> Result<DownloadOutcome, String> {
    #[cfg(target_os = "linux")]
    {
        let output = std::process::Command::new("curl")
            .args([
                "-fL",
                "-sS",
                "-A",
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36",
                url,
                "-o",
            ])
            .arg(out_path)
            .args(["-w", "%{http_code}"])
            .output()
            .map_err(|e| format!("Failed to run curl: {e}"))?;
        if !output.status.success() || !out_path.exists() {
            return Err(format!(
                "Failed to download .crx package from Chrome Web Store (curl {})",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Ok(DownloadOutcome {
            http_status: String::from_utf8_lossy(&output.stdout).trim().to_string(),
            bytes: std::fs::metadata(out_path).map(|m| m.len()).unwrap_or(0),
        })
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let cmd = format!(
            "$r = Invoke-WebRequest -Uri '{}' -OutFile '{}' -UserAgent 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36' -UseBasicParsing -PassThru; $r.StatusCode",
            url.replace('\'', "''"),
            out_path.display().to_string().replace('\'', "''")
        );
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to download .crx package: {e}"))?;
        if !output.status.success() || !out_path.exists() {
            return Err("Failed to download .crx package from Chrome Web Store".to_string());
        }
        Ok(DownloadOutcome {
            http_status: String::from_utf8_lossy(&output.stdout).trim().to_string(),
            bytes: std::fs::metadata(out_path).map(|m| m.len()).unwrap_or(0),
        })
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (url, out_path);
        Err("CRX downloads are only supported on Windows and Linux".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn crx_url_embeds_requested_prodversion() {
        let url = crx_download_url_for("abcdefghijklmnopabcdefghijklmnop", "999.0.0.0");
        assert!(url.contains("prodversion=999.0.0.0"));
        assert_ne!(CRX_PRODVERSION_PRIMARY, CRX_PRODVERSION_LEGACY);
    }

    #[test]
    fn parses_webstore_urls_and_ids() {
        assert_eq!(
            parse_webstore_extension_id(
                "https://chromewebstore.google.com/detail/opencode-browse/abcdefghijklmnopabcdefghijklmnop?hl=en"
            ),
            Some("abcdefghijklmnopabcdefghijklmnop".to_string())
        );
        assert_eq!(
            parse_webstore_extension_id(
                "https://chrome.google.com/webstore/detail/ublock-origin/cjpalhdlnbpafiamejdnhcphjbkeiagm"
            ),
            Some("cjpalhdlnbpafiamejdnhcphjbkeiagm".to_string())
        );
        assert_eq!(
            parse_webstore_extension_id("CJPALHDLNBPAFIAMEJDNHCPHJBKEIAGM"),
            Some("cjpalhdlnbpafiamejdnhcphjbkeiagm".to_string())
        );
        assert_eq!(parse_webstore_extension_id("not-an-id"), None);
    }

    #[test]
    fn extracts_crx3_and_parses_localized_manifest() {
        let mut zip_buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(Cursor::new(&mut zip_buf));
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(
                br#"{
                    "manifest_version": 3,
                    "name": "__MSG_appName__",
                    "version": "1.2.3",
                    "default_locale": "en",
                    "content_scripts": [{
                        "matches": ["https://*.example.com/*"],
                        "js": ["content.js"],
                        "run_at": "document_start"
                    }]
                }"#,
            )
            .unwrap();
            zw.start_file("_locales/en/messages.json", opts).unwrap();
            zw.write_all(br#"{"appName":{"message":"Demo Ext"}}"#)
                .unwrap();
            zw.start_file("content.js", opts).unwrap();
            zw.write_all(b"console.log('hi');").unwrap();
            zw.finish().unwrap();
        }

        // Wrap ZIP inside a CRX3 header
        let fake_hdr = b"\x0a\x04test";
        let mut crx = Vec::new();
        crx.extend_from_slice(b"Cr24");
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&(fake_hdr.len() as u32).to_le_bytes());
        crx.extend_from_slice(fake_hdr);
        crx.extend_from_slice(&zip_buf);

        let tmp = std::env::temp_dir().join("pacbrowse-crx3-test");
        let _ = std::fs::remove_dir_all(&tmp);
        let dir = extract_crx_or_zip_bytes(&crx, &tmp).unwrap();
        let info = parse_manifest(&dir, "fallback").unwrap();
        assert_eq!(info.name, "Demo Ext");
        assert_eq!(info.version, "1.2.3");
        assert_eq!(info.content_scripts.len(), 1);
        assert_eq!(info.content_scripts[0].run_at, "document_start");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
