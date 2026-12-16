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
    /// `action.default_popup` / `browser_action.default_popup` /
    /// `page_action.default_popup`, relative to the extension root.
    /// Empty when the extension declares no popup.
    pub default_popup: String,
    /// `options_page` or `options_ui.page`, relative to the extension
    /// root. Empty when the extension has no options page.
    pub options_page: String,
    /// `side_panel.default_path`, relative to the extension root.
    /// Empty when the extension declares no side panel. Side-panel-only
    /// extensions (e.g. Muse from Meta) have no action popup and no
    /// options page; this path is their only UI surface.
    pub side_panel_path: String,
    /// Best toolbar icon file, relative to the extension root ("" if the
    /// manifest declares no usable icon).
    pub icon_rel_path: String,
    pub content_scripts: Vec<ContentScriptRule>,
}

/// What clicking an extension's toolbar button should open, in priority
/// order: its action popup, else its options page, else the extensions
/// management view (details).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionOpenTarget {
    Popup(String),
    SidePanel(String),
    Options(String),
    Details,
}

/// The popup -> side panel -> options -> details fallback ladder, kept
/// pure so it is unit-testable without a browser. The side-panel rung
/// matters: side-panel-only extensions (Muse from Meta is one) declare
/// no popup and no options page, so without it they can never open
/// their UI at all.
pub fn resolve_open_target(
    popup_path: &str,
    side_panel_path: &str,
    options_page: &str,
) -> ExtensionOpenTarget {
    let popup = popup_path.trim().trim_start_matches('/');
    if !popup.is_empty() {
        return ExtensionOpenTarget::Popup(popup.to_string());
    }
    let panel = side_panel_path.trim().trim_start_matches('/');
    if !panel.is_empty() {
        return ExtensionOpenTarget::SidePanel(panel.to_string());
    }
    let options = options_page.trim().trim_start_matches('/');
    if !options.is_empty() {
        return ExtensionOpenTarget::Options(options.to_string());
    }
    ExtensionOpenTarget::Details
}

/// UI-facing details for one installed extension folder: localized
/// description, toolbar icon as a data URI, popup and options paths.
#[derive(Debug, Clone, Default)]
pub struct ExtensionUiDetails {
    pub description: String,
    pub icon_data_uri: String,
    pub popup_path: String,
    pub options_page: String,
    pub side_panel_path: String,
}

pub fn extension_ui_details(ext_dir: &Path, fallback_id: &str) -> ExtensionUiDetails {
    let Ok(info) = parse_manifest(ext_dir, fallback_id) else {
        return ExtensionUiDetails::default();
    };
    ExtensionUiDetails {
        description: info.description.clone(),
        icon_data_uri: extension_icon_data_uri(ext_dir, &info.icon_rel_path),
        popup_path: info.default_popup.clone(),
        options_page: info.options_page.clone(),
        side_panel_path: info.side_panel_path.clone(),
    }
}

/// Reads an extension icon file and returns it as a `data:` URI ("" when
/// the file is missing, oversized, or an unsupported image type).
pub fn extension_icon_data_uri(ext_dir: &Path, icon_rel: &str) -> String {
    use base64::Engine;
    let rel = icon_rel.trim().trim_start_matches('/');
    if rel.is_empty() {
        return String::new();
    }
    let mime = match rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => return String::new(),
    };
    // Manifest icon paths are package-controlled: never read outside
    // the extension folder (../ traversal or a symlink pointing out).
    if rel.split(['/', '\\']).any(|c| c == "..") {
        return String::new();
    }
    let path = ext_dir.join(rel);
    let (Ok(base), Ok(path)) = (
        std::fs::canonicalize(ext_dir),
        std::fs::canonicalize(&path),
    ) else {
        return String::new();
    };
    if !path.starts_with(&base) {
        return String::new();
    }
    let Ok(meta) = std::fs::metadata(&path) else {
        return String::new();
    };
    // Toolbar icons are tiny; refuse anything implausibly large so a
    // hostile/broken package cannot bloat every UI payload.
    if !meta.is_file() || meta.len() > 512 * 1024 {
        return String::new();
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return String::new();
    };
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    )
}

/// Picks the best toolbar icon from a manifest `icons` /
/// `default_icon` value: a plain string path, or a size->path map where
/// the largest size at or below 128px wins (smallest above that as a
/// fallback).
fn pick_icon_path(val: Option<&serde_json::Value>) -> String {
    let Some(val) = val else {
        return String::new();
    };
    if let Some(s) = val.as_str() {
        return s.to_string();
    }
    let Some(map) = val.as_object() else {
        return String::new();
    };
    let mut best_le: Option<(u32, &str)> = None;
    let mut best_gt: Option<(u32, &str)> = None;
    for (size_key, path_val) in map {
        let (Ok(size), Some(path)) = (size_key.parse::<u32>(), path_val.as_str()) else {
            continue;
        };
        if size <= 128 {
            if best_le.is_none_or(|(s, _)| size > s) {
                best_le = Some((size, path));
            }
        } else if best_gt.is_none_or(|(s, _)| size < s) {
            best_gt = Some((size, path));
        }
    }
    best_le
        .or(best_gt)
        .map(|(_, p)| p.to_string())
        .unwrap_or_default()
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

/// Outcome of attempting to stamp a recovered store key into an
/// unpacked extension's `manifest.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestKeyStatus {
    /// The manifest had no `key`; the recovered key was written in.
    Injected,
    /// The manifest already carried a different `key`; it was
    /// overwritten with the recovered one. Only ever produced by
    /// [`replace_manifest_key`], for store installs whose stamped key
    /// provably derives the wrong ID.
    Replaced,
    /// The manifest already carried a `key`; left untouched (a
    /// sideloaded dev key is never overwritten).
    AlreadyPresent,
    /// The manifest could not be read or parsed; left untouched.
    Unreadable,
}

fn write_manifest_key(ext_dir: &Path, key_b64: &str, overwrite: bool) -> ManifestKeyStatus {
    let manifest_path = ext_dir.join("manifest.json");
    let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
        return ManifestKeyStatus::Unreadable;
    };
    let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return ManifestKeyStatus::Unreadable;
    };
    let Some(obj) = val.as_object_mut() else {
        return ManifestKeyStatus::Unreadable;
    };
    let existing = obj
        .get("key")
        .and_then(|k| k.as_str())
        .filter(|k| !k.trim().is_empty());
    if let Some(current) = existing {
        if current == key_b64 || !overwrite {
            return ManifestKeyStatus::AlreadyPresent;
        }
    }
    let replaced = existing.is_some();
    obj.insert(
        "key".to_string(),
        serde_json::Value::String(key_b64.to_string()),
    );
    let Ok(pretty) = serde_json::to_string_pretty(&val) else {
        return ManifestKeyStatus::Unreadable;
    };
    match std::fs::write(&manifest_path, format!("{pretty}\n")) {
        Ok(()) => {
            if replaced {
                ManifestKeyStatus::Replaced
            } else {
                ManifestKeyStatus::Injected
            }
        }
        Err(_) => ManifestKeyStatus::Unreadable,
    }
}

/// Writes `key_b64` (base64 DER public key from the extension's `.crx`
/// header) into `manifest.json` as its `key` field, unless the manifest
/// already has one. WebView2/Chromium derive the extension's ID from
/// this key, so an extension unpacked from a store `.crx` keeps its
/// real store ID instead of a fresh self-assigned one.
pub fn inject_manifest_key(ext_dir: &Path, key_b64: &str) -> ManifestKeyStatus {
    write_manifest_key(ext_dir, key_b64, false)
}

/// Like [`inject_manifest_key`], but overwrites an existing `key`.
/// Reserved for the store repair pass, which only calls this after
/// proving the existing key derives an ID other than the extension's
/// known store ID and the replacement derives exactly that ID — a
/// dev/sideload key on an extension with no known store ID is never
/// replaced (see `repair_extension_key`).
pub fn replace_manifest_key(ext_dir: &Path, key_b64: &str) -> ManifestKeyStatus {
    write_manifest_key(ext_dir, key_b64, true)
}

/// The `key` field of an unpacked extension's manifest, if it has one.
pub fn manifest_key(ext_dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(ext_dir.join("manifest.json")).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    val.get("key")?
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// The ID derived from an unpacked extension's manifest `key`, if it
/// has a valid one. This is the ID the runtime WILL assign on (re)load,
/// so it is the only sound basis for deciding a registered extension
/// sits under the wrong ID: without a key, re-adding the folder would
/// just derive the same ID again.
pub fn manifest_key_id(ext_dir: &Path) -> Option<String> {
    use base64::Engine;
    let key_b64 = manifest_key(ext_dir)?;
    let der = base64::engine::general_purpose::STANDARD
        .decode(&key_b64)
        .ok()?;
    if der.is_empty() {
        return None;
    }
    Some(crate::extension_id::extension_id_for_public_key(&der))
}

/// The ID an unpacked extension is expected to register under: derived
/// from its manifest `key` when present, else the folder name when that
/// is a store ID (Web Store installs are foldered by ID), else `None`.
pub fn expected_extension_id(ext_dir: &Path) -> Option<String> {
    if let Some(id) = manifest_key_id(ext_dir) {
        return Some(id);
    }
    ext_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| is_valid_extension_id(n))
        .map(|n| n.to_ascii_lowercase())
}

/// Recovers the signing key from `.crx` package bytes and stamps it
/// into the unpacked manifest, so the extension registers under its
/// real store ID. `expected_id` is the ID the package is believed to
/// belong to (the Web Store ID it was downloaded by); a mismatch
/// between the key-derived ID and it is logged, never silently
/// installed past. Raw ZIPs carry no key and are a no-op.
fn stamp_crx_key(bytes: &[u8], unpacked_dir: &Path, expected_id: Option<&str>) {
    let Some(der) = crate::extension_id::crx_public_key(bytes) else {
        return;
    };
    let derived = crate::extension_id::extension_id_for_public_key(&der);
    // Multi-proof packages: say which identities were on offer and
    // which one the package declares for itself, so a future identity
    // surprise is diagnosable from the log alone.
    let candidates = crate::extension_id::crx_proof_ids(bytes);
    if candidates.len() > 1 {
        eprintln!(
            "pacbrowse: .crx carries {} signing proofs (candidate IDs {candidates:?}); \
             package declares {:?} (header field {:?}), selected key derives {derived}",
            candidates.len(),
            crate::extension_id::crx_embedded_id(bytes),
            crate::extension_id::crx_embedded_id_field(bytes),
        );
    }
    if let Some(expected) = expected_id
        && derived != expected
    {
        eprintln!(
            "pacbrowse: WARNING: key in .crx for {expected} derives extension ID \
             {derived} instead — the package may be mislabelled; stamping its key anyway \
             so it registers under the ID its signature actually implies"
        );
    }
    let key_b64 = crate::extension_id::base64_encode(&der);
    if inject_manifest_key(unpacked_dir, &key_b64) == ManifestKeyStatus::Injected {
        eprintln!(
            "pacbrowse: stamped store key into {} (extension ID {derived})",
            unpacked_dir.display()
        );
    }
}

/// Outcome of the startup repair pass for one installed extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionKeyRepair {
    /// Manifest already carries the right key; nothing to do.
    AlreadyKeyed,
    /// The manifest had no key; the recovered store key was stamped
    /// into it.
    Repaired,
    /// The manifest carried a key that derived the WRONG ID for a
    /// store install with a known expected ID; it was replaced with
    /// the key the extension's `.crx` declares for that ID.
    Replaced,
    /// No usable key, and none could be recovered (folder name is not
    /// a store ID, or the re-download failed). The extension keeps
    /// the ID it already has.
    NoKeyAvailable,
}

/// Repair pass for an already-installed extension whose manifest
/// carries no store `key` — or the WRONG one.
///
/// Missing key: the extension was unpacked before keys were stamped,
/// so the runtime registered it under a self-assigned ID. Wrong key:
/// an earlier repair stamped the first CRX signing proof, but
/// multi-proof packages (the Web Store re-signs developer packages)
/// derive their store ID from a different proof — Muse ended up
/// stamped with a key deriving `lfoeajg…` instead of `jnakhhjm…`.
/// Either way, when the folder name is a Web Store ID (the expected
/// ID), the `.crx` is re-downloaded purely to recover its header key;
/// `extension_id::crx_public_key` selects the proof matching the
/// package's declared ID, and the key is written only if it derives
/// exactly the expected ID. A keyed extension whose folder has no
/// known expected ID (local/folder/dev install) is never overwritten.
pub fn repair_extension_key(ext_dir: &Path) -> ExtensionKeyRepair {
    let folder_id = ext_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| is_valid_extension_id(n))
        .map(|n| n.to_ascii_lowercase());
    if manifest_key(ext_dir).is_some() {
        match (&folder_id, &manifest_key_id(ext_dir)) {
            // Keyed, and the key derives the expected store ID: done.
            (Some(expected), Some(actual)) if expected == actual => {
                return ExtensionKeyRepair::AlreadyKeyed;
            }
            // Keyed, and no expected ID is known for this folder:
            // a dev/sideload key — never overwritten.
            (None, _) => return ExtensionKeyRepair::AlreadyKeyed,
            // Keyed but wrong (or underivable) for a known store ID:
            // fall through and replace it below.
            _ => {}
        }
    }
    let Some(folder_id) = folder_id else {
        return ExtensionKeyRepair::NoKeyAvailable;
    };
    let Ok(bytes) = download_crx_bytes(&folder_id) else {
        return ExtensionKeyRepair::NoKeyAvailable;
    };
    apply_repair_crx(ext_dir, &bytes, &folder_id)
}

/// The network-free half of [`repair_extension_key`]: given the
/// extension's re-downloaded `.crx` bytes, select the key the package
/// declares for `expected_id` and stamp it into the manifest —
/// replacing an existing key only because this path is reached solely
/// when the expected ID is known and any existing key is missing or
/// provably wrong for it.
fn apply_repair_crx(ext_dir: &Path, bytes: &[u8], expected_id: &str) -> ExtensionKeyRepair {
    let Some(der) = crate::extension_id::crx_public_key(bytes) else {
        return ExtensionKeyRepair::NoKeyAvailable;
    };
    if crate::extension_id::extension_id_for_public_key(&der) != expected_id {
        eprintln!(
            "pacbrowse: WARNING: re-downloaded .crx for {expected_id} selects a key \
             deriving a different extension ID (package declares {:?} via header \
             field {:?}, proof candidates {:?}) — refusing to stamp a mismatched \
             key during repair of {}",
            crate::extension_id::crx_embedded_id(bytes),
            crate::extension_id::crx_embedded_id_field(bytes),
            crate::extension_id::crx_proof_ids(bytes),
            ext_dir.display()
        );
        return ExtensionKeyRepair::NoKeyAvailable;
    }
    let key_b64 = crate::extension_id::base64_encode(&der);
    match replace_manifest_key(ext_dir, &key_b64) {
        ManifestKeyStatus::Injected => {
            eprintln!(
                "pacbrowse: repaired missing store key for extension {expected_id} \
                 ({}) — it will re-register under its real ID",
                ext_dir.display()
            );
            ExtensionKeyRepair::Repaired
        }
        ManifestKeyStatus::Replaced => {
            eprintln!(
                "pacbrowse: replaced wrong store key for extension {expected_id} \
                 ({}) — it will re-register under its real ID",
                ext_dir.display()
            );
            ExtensionKeyRepair::Replaced
        }
        ManifestKeyStatus::AlreadyPresent => ExtensionKeyRepair::AlreadyKeyed,
        ManifestKeyStatus::Unreadable => ExtensionKeyRepair::NoKeyAvailable,
    }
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

    // Toolbar popup + options page: MV3 `action`, MV2 `browser_action` /
    // `page_action`. First non-empty `default_popup` wins.
    let action_obj = val
        .get("action")
        .or_else(|| val.get("browser_action"))
        .or_else(|| val.get("page_action"));
    let default_popup = action_obj
        .and_then(|a| a.get("default_popup"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .trim_start_matches('/')
        .to_string();
    let options_page = val
        .get("options_page")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().trim_start_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            val.get("options_ui")
                .and_then(|o| o.get("page"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().trim_start_matches('/').to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default();
    let side_panel_path = val
        .get("side_panel")
        .and_then(|sp| sp.get("default_path"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .trim_start_matches('/')
        .to_string();
    // Icon preference: the action's own icon (what Chrome shows in the
    // toolbar), then the top-level `icons` map.
    let mut icon_rel_path = action_obj
        .map(|a| pick_icon_path(a.get("default_icon")))
        .unwrap_or_default();
    if icon_rel_path.is_empty() {
        icon_rel_path = pick_icon_path(val.get("icons"));
    }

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
        default_popup,
        options_page,
        side_panel_path,
        icon_rel_path,
        content_scripts,
    })
}

/// Downloads the raw `.crx` bytes for a Web Store extension ID,
/// trying the current prodversion first, then the legacy one.
fn download_crx_bytes(clean_id: &str) -> Result<Vec<u8>, String> {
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
        let url = crx_download_url_for(clean_id, prodversion);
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
    Ok(bytes)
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
    let bytes = download_crx_bytes(&clean_id)?;

    let dest_dir = extensions_dir.join(&clean_id);
    let unpacked_dir = extract_crx_or_zip_bytes(&bytes, &dest_dir)
        .map_err(|e| format!("{e} (downloaded {} bytes)", bytes.len()))?;
    // Stamp the store key from the CRX header into the manifest BEFORE
    // the folder is registered, so the runtime derives the extension's
    // real store ID from it (see extension_id.rs).
    stamp_crx_key(&bytes, &unpacked_dir, Some(&clean_id));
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
    // A local `.crx` carries its signing key in the header just like a
    // store download; stamp it so the extension keeps its real ID.
    // (Raw `.zip` archives have no key — no-op for those.)
    stamp_crx_key(&bytes, &unpacked_dir, None);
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
    fn open_target_ladder_prefers_popup_then_options_then_details() {
        assert_eq!(
            resolve_open_target("popup.html", "", "options.html"),
            ExtensionOpenTarget::Popup("popup.html".to_string())
        );
        assert_eq!(
            resolve_open_target("", "", "options.html"),
            ExtensionOpenTarget::Options("options.html".to_string())
        );
        assert_eq!(
            resolve_open_target("  ", " ", ""),
            ExtensionOpenTarget::Details
        );
        // Leading slashes in manifests are normalized away.
        assert_eq!(
            resolve_open_target("/ui/popup.html", "", ""),
            ExtensionOpenTarget::Popup("ui/popup.html".to_string())
        );
    }

    #[test]
    fn side_panel_only_extension_resolves_to_side_panel() {
        // Muse from Meta's shape: action with only an icon, no
        // default_popup, no options page, side_panel.default_path set.
        assert_eq!(
            resolve_open_target("", "panel/index.html", ""),
            ExtensionOpenTarget::SidePanel("panel/index.html".to_string())
        );
        // A real popup still outranks the side panel.
        assert_eq!(
            resolve_open_target("popup.html", "panel/index.html", "options.html"),
            ExtensionOpenTarget::Popup("popup.html".to_string())
        );
    }

    #[test]
    fn parses_side_panel_default_path() {
        let tmp = std::env::temp_dir().join("pacbrowse-manifest-sidepanel-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("manifest.json"),
            br#"{
                "manifest_version": 3,
                "name": "Panel Only",
                "version": "2.1",
                "action": { "default_icon": { "32": "icons/a32.png" } },
                "side_panel": { "default_path": "panel/index.html" }
            }"#,
        )
        .unwrap();
        let info = parse_manifest(&tmp, "fallback").unwrap();
        assert_eq!(info.default_popup, "");
        assert_eq!(info.options_page, "");
        assert_eq!(info.side_panel_path, "panel/index.html");
        assert!(info.has_side_panel);
        let details = extension_ui_details(&tmp, "fallback");
        assert_eq!(details.side_panel_path, "panel/index.html");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_action_popup_options_and_icon() {
        let tmp = std::env::temp_dir().join("pacbrowse-manifest-ui-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("icons")).unwrap();
        std::fs::write(
            tmp.join("manifest.json"),
            br#"{
                "manifest_version": 3,
                "name": "Popup Demo",
                "version": "2.0",
                "description": "Has a popup",
                "icons": { "16": "icons/16.png", "48": "icons/48.png", "256": "icons/256.png" },
                "action": { "default_popup": "popup.html", "default_icon": { "32": "icons/a32.png", "128": "icons/a128.png" } },
                "options_ui": { "page": "options.html" }
            }"#,
        )
        .unwrap();
        std::fs::write(tmp.join("icons/a32.png"), b"\x89PNG").unwrap();
        let info = parse_manifest(&tmp, "fallback").unwrap();
        assert_eq!(info.default_popup, "popup.html");
        assert_eq!(info.options_page, "options.html");
        // Action icon wins over the top-level icons map; largest <=128.
        assert_eq!(info.icon_rel_path, "icons/a128.png");
        let details = extension_ui_details(&tmp, "fallback");
        assert_eq!(details.popup_path, "popup.html");
        assert_eq!(details.description, "Has a popup");
        // Missing icon file -> empty data URI, never a panic.
        assert_eq!(details.icon_data_uri, "");
        // Existing icon file -> data URI with PNG mime.
        let uri = extension_icon_data_uri(&tmp, "icons/a32.png");
        assert!(uri.starts_with("data:image/png;base64,"));
        // Paths escaping the extension folder are refused.
        assert_eq!(extension_icon_data_uri(&tmp, "../a32.png"), "");
        assert_eq!(extension_icon_data_uri(&tmp, "icons/../../a32.png"), "");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_mv2_browser_action_and_options_page() {
        let tmp = std::env::temp_dir().join("pacbrowse-manifest-mv2-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("manifest.json"),
            br#"{
                "manifest_version": 2,
                "name": "Old School",
                "version": "0.9",
                "browser_action": { "default_popup": "/old-popup.html", "default_icon": "icon.png" },
                "options_page": "opts.html",
                "icons": { "48": "icon48.png" }
            }"#,
        )
        .unwrap();
        let info = parse_manifest(&tmp, "fallback").unwrap();
        assert_eq!(info.default_popup, "old-popup.html");
        assert_eq!(info.options_page, "opts.html");
        assert_eq!(info.icon_rel_path, "icon.png");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn injects_key_into_keyless_manifest() {
        let tmp = std::env::temp_dir().join("pacbrowse-key-inject-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("manifest.json"),
            br#"{"manifest_version": 3, "name": "Keyless", "version": "1.0"}"#,
        )
        .unwrap();
        assert_eq!(manifest_key(&tmp), None);
        assert_eq!(
            inject_manifest_key(&tmp, "QUJDZA=="),
            ManifestKeyStatus::Injected
        );
        assert_eq!(manifest_key(&tmp), Some("QUJDZA==".to_string()));
        // The rewritten manifest is still valid JSON with its fields.
        let info = parse_manifest(&tmp, "fallback").unwrap();
        assert_eq!(info.name, "Keyless");
        // Second pass: key now present, no further change.
        assert_eq!(
            inject_manifest_key(&tmp, "WFla"),
            ManifestKeyStatus::AlreadyPresent
        );
        assert_eq!(manifest_key(&tmp), Some("QUJDZA==".to_string()));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn existing_manifest_key_is_never_overwritten() {
        let tmp = std::env::temp_dir().join("pacbrowse-key-preserve-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let original = br#"{"manifest_version": 3, "name": "Dev Build", "version": "0.1", "key": "b3JpZ2luYWwta2V5"}"#;
        std::fs::write(tmp.join("manifest.json"), original).unwrap();
        assert_eq!(
            inject_manifest_key(&tmp, "bmV3LWtleQ=="),
            ManifestKeyStatus::AlreadyPresent
        );
        assert_eq!(
            std::fs::read(tmp.join("manifest.json")).unwrap(),
            original.to_vec()
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn malformed_manifest_is_left_alone() {
        let tmp = std::env::temp_dir().join("pacbrowse-key-malformed-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let broken = b"{not json at all";
        std::fs::write(tmp.join("manifest.json"), broken).unwrap();
        assert_eq!(
            inject_manifest_key(&tmp, "QUJDZA=="),
            ManifestKeyStatus::Unreadable
        );
        assert_eq!(
            std::fs::read(tmp.join("manifest.json")).unwrap(),
            broken.to_vec()
        );
        // A manifest that is valid JSON but not an object is also left alone.
        std::fs::write(tmp.join("manifest.json"), b"[1, 2, 3]").unwrap();
        assert_eq!(
            inject_manifest_key(&tmp, "QUJDZA=="),
            ManifestKeyStatus::Unreadable
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn expected_id_prefers_manifest_key_then_folder_name() {
        // Key-derived: "QUJD" is base64 for bytes 0x41 0x42 0x43.
        let tmp = std::env::temp_dir().join("pacbrowse-expected-id-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("manifest.json"),
            br#"{"manifest_version": 3, "name": "Keyed", "version": "1.0", "key": "QUJD"}"#,
        )
        .unwrap();
        assert_eq!(
            expected_extension_id(&tmp),
            Some(crate::extension_id::extension_id_for_public_key(b"ABC"))
        );
        let _ = std::fs::remove_dir_all(&tmp);

        // Folder-name fallback: a keyless manifest inside a folder named
        // by a store ID expects that ID.
        let named = std::env::temp_dir()
            .join("pacbrowse-expected-id-test2")
            .join("jnakhhjmpmoohbjgfccbccfoifnmbdjd");
        let _ = std::fs::remove_dir_all(named.parent().unwrap());
        std::fs::create_dir_all(&named).unwrap();
        std::fs::write(
            named.join("manifest.json"),
            br#"{"manifest_version": 3, "name": "Keyless", "version": "1.0"}"#,
        )
        .unwrap();
        assert_eq!(
            expected_extension_id(&named),
            Some("jnakhhjmpmoohbjgfccbccfoifnmbdjd".to_string())
        );
        let _ = std::fs::remove_dir_all(named.parent().unwrap());
    }

    // --- CRX3 fixtures for the key-repair tests -------------------
    // Duplicated in miniature from extension_id.rs's test builders:
    // a proof is a protobuf message {1: key, 2: signature}; the
    // header is repeated proof fields (2 = RSA, 3 = ECDSA) plus an
    // optional field 4 signed_header_data {1: crx_id bytes}.

    fn pb_varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }

    fn pb_len_field(field: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = pb_varint(((field as u64) << 3) | 2);
        out.extend(pb_varint(payload.len() as u64));
        out.extend_from_slice(payload);
        out
    }

    fn fixture_crx3(proofs: &[(u32, &[u8])], declared_for: Option<&[u8]>) -> Vec<u8> {
        let mut header = Vec::new();
        for (field, key) in proofs {
            let mut proof = pb_len_field(1, key);
            proof.extend(pb_len_field(2, b"fake-signature"));
            header.extend(pb_len_field(*field, &proof));
        }
        if let Some(key) = declared_for {
            let digest = crate::extension_id::sha256(key);
            header.extend(pb_len_field(4, &pb_len_field(1, &digest[..16])));
        }
        let mut crx = Vec::new();
        crx.extend_from_slice(b"Cr24");
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&(header.len() as u32).to_le_bytes());
        crx.extend_from_slice(&header);
        crx.extend_from_slice(b"PK\x03\x04fake-zip");
        crx
    }

    fn pattern_key(mul: u32, add: u32, len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| ((i as u32 * mul + add) % 256) as u8)
            .collect()
    }

    /// Creates `<tmp>/<folder_name>/manifest.json` with the given
    /// body and returns the extension dir.
    fn repair_test_dir(tag: &str, folder_name: &str, manifest: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("pacbrowse-{tag}-test-{}", std::process::id()))
            .join(folder_name);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manifest.json"), manifest).unwrap();
        dir
    }

    #[test]
    fn replace_manifest_key_overwrites_but_keeps_identical() {
        let tmp = std::env::temp_dir().join("pacbrowse-key-replace-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let original = br#"{"manifest_version": 3, "name": "Wrong Key", "version": "1.0", "key": "d3Jvbmcta2V5"}"#;
        std::fs::write(tmp.join("manifest.json"), original).unwrap();
        // Replacing with the same value is a byte-identical no-op.
        assert_eq!(
            replace_manifest_key(&tmp, "d3Jvbmcta2V5"),
            ManifestKeyStatus::AlreadyPresent
        );
        assert_eq!(
            std::fs::read(tmp.join("manifest.json")).unwrap(),
            original.to_vec()
        );
        // A different value is written over the old one.
        assert_eq!(
            replace_manifest_key(&tmp, "cnQtb2YtdGhlLXBhY2thZ2U="),
            ManifestKeyStatus::Replaced
        );
        assert_eq!(
            manifest_key(&tmp),
            Some("cnQtb2YtdGhlLXBhY2thZ2U=".to_string())
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn repair_replaces_wrong_key_with_declared_proof() {
        // Sage's exact state after v0.3.6: the manifest carries the
        // first proof's key (derives the wrong ID); the package
        // declares the SECOND proof's ID, which is also the folder's
        // store ID.
        let wrong = pattern_key(37, 11, 200);
        let right = pattern_key(91, 7, 180);
        let store_id = crate::extension_id::extension_id_for_public_key(&right);
        let manifest = format!(
            r#"{{"manifest_version": 3, "name": "Muse", "version": "2.1.99", "key": "{}"}}"#,
            crate::extension_id::base64_encode(&wrong)
        );
        let dir = repair_test_dir("repair-wrong", &store_id, manifest.as_bytes());
        assert_eq!(
            manifest_key_id(&dir),
            Some(crate::extension_id::extension_id_for_public_key(&wrong))
        );
        let crx = fixture_crx3(&[(2, &wrong), (2, &right)], Some(&right));
        assert_eq!(
            apply_repair_crx(&dir, &crx, &store_id),
            ExtensionKeyRepair::Replaced
        );
        assert_eq!(
            manifest_key(&dir),
            Some(crate::extension_id::base64_encode(&right))
        );
        assert_eq!(manifest_key_id(&dir), Some(store_id));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn repair_stamps_keyless_manifest() {
        let right = pattern_key(91, 7, 180);
        let store_id = crate::extension_id::extension_id_for_public_key(&right);
        let dir = repair_test_dir(
            "repair-keyless",
            &store_id,
            br#"{"manifest_version": 3, "name": "Keyless", "version": "1.0"}"#,
        );
        let crx = fixture_crx3(&[(2, &right)], Some(&right));
        assert_eq!(
            apply_repair_crx(&dir, &crx, &store_id),
            ExtensionKeyRepair::Repaired
        );
        assert_eq!(manifest_key_id(&dir), Some(store_id));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn repair_leaves_correct_key_byte_identical() {
        let right = pattern_key(91, 7, 180);
        let store_id = crate::extension_id::extension_id_for_public_key(&right);
        let manifest = format!(
            r#"{{"manifest_version": 3, "name": "Good", "version": "1.0", "key": "{}"}}"#,
            crate::extension_id::base64_encode(&right)
        );
        let dir = repair_test_dir("repair-good", &store_id, manifest.as_bytes());
        let crx = fixture_crx3(&[(2, &right)], Some(&right));
        assert_eq!(
            apply_repair_crx(&dir, &crx, &store_id),
            ExtensionKeyRepair::AlreadyKeyed
        );
        assert_eq!(
            std::fs::read(dir.join("manifest.json")).unwrap(),
            manifest.into_bytes()
        );
        // And the full pass short-circuits before any download.
        assert_eq!(repair_extension_key(&dir), ExtensionKeyRepair::AlreadyKeyed);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn repair_refuses_package_that_derives_a_different_id() {
        let wrong = pattern_key(37, 11, 200);
        let other = pattern_key(91, 7, 180);
        let expected = crate::extension_id::extension_id_for_public_key(&pattern_key(53, 3, 91));
        let manifest = format!(
            r#"{{"manifest_version": 3, "name": "Muse", "version": "2.1.99", "key": "{}"}}"#,
            crate::extension_id::base64_encode(&wrong)
        );
        let dir = repair_test_dir("repair-mismatch", &expected, manifest.as_bytes());
        let before = std::fs::read(dir.join("manifest.json")).unwrap();
        // The served package declares `other`, not `expected`.
        let crx = fixture_crx3(&[(2, &other)], Some(&other));
        assert_eq!(
            apply_repair_crx(&dir, &crx, &expected),
            ExtensionKeyRepair::NoKeyAvailable
        );
        assert_eq!(std::fs::read(dir.join("manifest.json")).unwrap(), before);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn repair_never_touches_folders_without_a_store_id() {
        // Keyed dev folder (name is not a store ID): never
        // overwritten, and no download is attempted.
        let dir = repair_test_dir(
            "repair-dev",
            "some-dev-extension",
            br#"{"manifest_version": 3, "name": "Dev", "version": "0.1", "key": "ZGV2LWtleQ=="}"#,
        );
        assert_eq!(repair_extension_key(&dir), ExtensionKeyRepair::AlreadyKeyed);
        // Keyless non-store folder: nothing to recover, no download.
        let dir2 = repair_test_dir(
            "repair-plain",
            "plain-folder",
            br#"{"manifest_version": 3, "name": "Plain", "version": "0.1"}"#,
        );
        assert_eq!(
            repair_extension_key(&dir2),
            ExtensionKeyRepair::NoKeyAvailable
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        let _ = std::fs::remove_dir_all(dir2.parent().unwrap());
    }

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
