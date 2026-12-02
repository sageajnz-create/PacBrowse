use aes::{Aes128, Aes256};
use base64::Engine;
use cbc::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
use des::TdesEde3;
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

type Aes128CbcDec = cbc::Decryptor<Aes128>;
type Aes256CbcDec = cbc::Decryptor<Aes256>;
type Tdes3CbcDec = cbc::Decryptor<TdesEde3>;

fn read_der_tlv(data: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let &tag = data.first()?;
    let &len_byte = data.get(1)?;
    let (len, hdr_len) = if len_byte & 0x80 == 0 {
        (len_byte as usize, 2)
    } else {
        let count = (len_byte & 0x7f) as usize;
        if count == 0 || count > 4 || data.len() < 2 + count {
            return None;
        }
        let mut l = 0usize;
        for &b in &data[2..2 + count] {
            l = (l << 8) | (b as usize);
        }
        (l, 2 + count)
    };
    let end = hdr_len.checked_add(len)?;
    if data.len() < end {
        return None;
    }
    Some((tag, &data[hdr_len..end], &data[end..]))
}

fn der_seq_items(seq_body: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    let mut cur = seq_body;
    while !cur.is_empty() {
        let Some((tag, val, rest)) = read_der_tlv(cur) else {
            break;
        };
        out.push((tag, val));
        cur = rest;
    }
    out
}

fn der_uint_u32(bytes: &[u8]) -> u32 {
    let mut v = 0u32;
    for &b in bytes {
        v = (v << 8) | (b as u32);
    }
    v
}

fn nss_legacy_3des_decrypt(global_salt: &[u8], entry_salt: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
    let mut hp = Sha1::new();
    hp.update(global_salt);
    let hp_digest = hp.finalize();

    let mut pes = [0u8; 20];
    let copy_len = entry_salt.len().min(20);
    pes[..copy_len].copy_from_slice(&entry_salt[..copy_len]);

    let mut chp = Sha1::new();
    chp.update(hp_digest);
    chp.update(entry_salt);
    let chp_digest = chp.finalize();

    let mut k1_mac = <Hmac<Sha1> as Mac>::new_from_slice(&chp_digest).ok()?;
    k1_mac.update(&pes);
    k1_mac.update(entry_salt);
    let k1 = k1_mac.finalize().into_bytes();

    let mut tk_mac = <Hmac<Sha1> as Mac>::new_from_slice(&chp_digest).ok()?;
    tk_mac.update(&pes);
    let tk = tk_mac.finalize().into_bytes();

    let mut k2_mac = <Hmac<Sha1> as Mac>::new_from_slice(&chp_digest).ok()?;
    k2_mac.update(&tk);
    k2_mac.update(entry_salt);
    let k2 = k2_mac.finalize().into_bytes();

    let mut key_iv = [0u8; 40];
    key_iv[..20].copy_from_slice(&k1);
    key_iv[20..40].copy_from_slice(&k2);
    let key = &key_iv[..24];
    let iv = &key_iv[32..40];

    Tdes3CbcDec::new_from_slices(key, iv)
        .ok()?
        .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
        .ok()
}

fn decrypt_nss_pbe(global_salt: &[u8], der: &[u8]) -> Option<Vec<u8>> {
    let (tag, body, _) = read_der_tlv(der)?;
    if tag != 0x30 {
        return None;
    }
    let items = der_seq_items(body);
    let (alg_tag, alg_body) = *items.first()?;
    let (ct_tag, ciphertext) = *items.get(1)?;
    if alg_tag != 0x30 || ct_tag != 0x04 {
        return None;
    }
    let alg_items = der_seq_items(alg_body);
    let (oid_tag, oid) = *alg_items.first()?;
    if oid_tag != 0x06 {
        return None;
    }

    // PBES2 OID: 1.2.840.113549.1.5.13 -> 2a 86 48 86 f7 0d 01 05 0d
    const OID_PBES2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d];
    if oid == OID_PBES2 {
        let (_, pbes2_body) = *alg_items.get(1)?;
        let pbes2_items = der_seq_items(pbes2_body);
        let (_, kdf_body) = *pbes2_items.first()?;
        let (_, enc_body) = *pbes2_items.get(1)?;

        let kdf_items = der_seq_items(kdf_body);
        let (_, kdf_params_body) = *kdf_items.get(1)?;
        let kdf_params = der_seq_items(kdf_params_body);
        let (_, entry_salt) = *kdf_params.first()?;
        let iterations = kdf_params.get(1).map(|(_, b)| der_uint_u32(b)).unwrap_or(1);
        let key_len = kdf_params
            .get(2)
            .filter(|(t, _)| *t == 0x02)
            .map(|(_, b)| der_uint_u32(b) as usize)
            .unwrap_or(32);

        let enc_items = der_seq_items(enc_body);
        let (_, iv_raw) = *enc_items.get(1)?;
        let iv: [u8; 16] = if iv_raw.len() == 16 {
            iv_raw.try_into().ok()?
        } else if iv_raw.len() == 14 {
            let mut full = [0u8; 16];
            full[0] = 0x04;
            full[1] = 0x0e;
            full[2..].copy_from_slice(iv_raw);
            full
        } else {
            return None;
        };

        let mut hp = Sha1::new();
        hp.update(global_salt);
        let hp_digest = hp.finalize();

        let mut derived = vec![0u8; key_len];
        pbkdf2_hmac::<Sha256>(&hp_digest, entry_salt, iterations, &mut derived);
        if derived.len() != 32 {
            return None;
        }
        return Aes256CbcDec::new_from_slices(&derived, &iv)
            .ok()?
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
            .ok();
    }

    // Legacy NSS SHA1 + 3DES-CBC PBE
    let (_, params_body) = *alg_items.get(1)?;
    let params = der_seq_items(params_body);
    let (_, entry_salt) = *params.first()?;
    nss_legacy_3des_decrypt(global_salt, entry_salt, ciphertext)
}

fn decrypt_nss_item(global_key: &[u8], b64: &str) -> Option<String> {
    let raw = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    let (tag, body, _) = read_der_tlv(&raw)?;
    if tag != 0x30 {
        return None;
    }
    let items = der_seq_items(body);
    let (_, alg_body) = *items.get(1)?;
    let (_, ciphertext) = *items.get(2)?;
    let alg_items = der_seq_items(alg_body);
    let (_, iv) = *alg_items.get(1)?;

    let plain = if iv.len() == 8 && global_key.len() >= 24 {
        Tdes3CbcDec::new_from_slices(&global_key[..24], iv)
            .ok()?
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
            .ok()?
    } else if iv.len() == 16 && global_key.len() >= 32 {
        Aes256CbcDec::new_from_slices(&global_key[..32], iv)
            .ok()?
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
            .ok()?
    } else {
        return None;
    };
    String::from_utf8(plain).ok()
}

fn copy_sqlite_with_wal(src: &Path, prefix: &str) -> Option<PathBuf> {
    let tmp_dir = std::env::temp_dir();
    let stamp = format!(
        "{prefix}-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    let tmp_db = tmp_dir.join(format!("{stamp}.sqlite"));
    fs::copy(src, &tmp_db).ok()?;
    for suffix in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{}", src.display(), suffix));
        if side.is_file() {
            let _ = fs::copy(&side, format!("{}{}", tmp_db.display(), suffix));
        }
    }
    Some(tmp_db)
}

fn cleanup_sqlite_copy(tmp_db: &Path) {
    let _ = fs::remove_file(tmp_db);
    for suffix in ["-wal", "-shm"] {
        let _ = fs::remove_file(format!("{}{}", tmp_db.display(), suffix));
    }
}

pub fn import_firefox_logins(profile_dir: &Path) -> Vec<(String, String, String)> {
    let key4 = profile_dir.join("key4.db");
    let logins_json = profile_dir.join("logins.json");
    if !key4.is_file() || !logins_json.is_file() {
        return Vec::new();
    }

    let Some(tmp_db) = copy_sqlite_with_wal(&key4, "pacbrowse-key4") else {
        return Vec::new();
    };
    let mut global_key: Option<Vec<u8>> = None;
    if let Ok(conn) = rusqlite::Connection::open_with_flags(
        &tmp_db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        let meta: rusqlite::Result<(Vec<u8>, Vec<u8>)> = conn.query_row(
            "SELECT item1, item2 FROM metaData WHERE id = 'password'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        );
        if let Ok((global_salt, item2)) = meta
            && let Some(check) = decrypt_nss_pbe(&global_salt, &item2)
            && check == b"password-check"
        {
            let cka_id: &[u8] = b"\xf8\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01";
            let a11_res: rusqlite::Result<Vec<u8>> = conn.query_row(
                "SELECT a11 FROM nssPrivate WHERE a102 = ?1 AND a11 IS NOT NULL LIMIT 1",
                [cka_id],
                |r| r.get(0),
            );
            let a11_blob = a11_res.ok().or_else(|| {
                conn.query_row(
                    "SELECT a11 FROM nssPrivate WHERE a11 IS NOT NULL LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .ok()
            });
            if let Some(a11) = a11_blob {
                global_key = decrypt_nss_pbe(&global_salt, &a11);
            }
        }
    }
    cleanup_sqlite_copy(&tmp_db);

    let Some(gkey) = global_key else {
        return Vec::new();
    };
    let Ok(raw_json) = fs::read_to_string(&logins_json) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw_json) else {
        return Vec::new();
    };
    let Some(arr) = val.get("logins").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for entry in arr {
        let host_url = entry.get("hostname").and_then(|v| v.as_str()).unwrap_or("");
        let enc_u = entry.get("encryptedUsername").and_then(|v| v.as_str()).unwrap_or("");
        let enc_p = entry.get("encryptedPassword").and_then(|v| v.as_str()).unwrap_or("");
        if host_url.is_empty() || enc_u.is_empty() || enc_p.is_empty() {
            continue;
        }
        if let (Some(u), Some(p)) = (decrypt_nss_item(&gkey, enc_u), decrypt_nss_item(&gkey, enc_p)) {
            let origin = url::Url::parse(host_url)
                .ok()
                .and_then(|parsed| parsed.host_str().map(|h| h.to_ascii_lowercase()))
                .unwrap_or_else(|| host_url.to_ascii_lowercase());
            if !origin.is_empty() && !u.is_empty() && !p.is_empty() {
                out.push((origin, u, p));
            }
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn linux_chromium_keyring_secret(profile_dir: &Path) -> Option<String> {
    let lower = profile_dir.to_string_lossy().to_ascii_lowercase();
    let app = if lower.contains("brave") {
        "brave"
    } else if lower.contains("edge") {
        "edge"
    } else if lower.contains("vivaldi") {
        "vivaldi"
    } else if lower.contains("chromium") {
        "chromium"
    } else {
        "chrome"
    };
    let out = std::process::Command::new("secret-tool")
        .args(["lookup", "application", app])
        .output()
        .ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

pub fn import_chromium_logins(profile_dir: &Path) -> Vec<(String, String, String)> {
    let login_db = profile_dir.join("Login Data");
    if !login_db.is_file() {
        return Vec::new();
    }
    let Some(tmp_db) = copy_sqlite_with_wal(&login_db, "pacbrowse-chr-logins") else {
        return Vec::new();
    };
    let mut rows_raw: Vec<(String, String, Vec<u8>)> = Vec::new();
    if let Ok(conn) = rusqlite::Connection::open_with_flags(
        &tmp_db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) && let Ok(mut stmt) = conn.prepare(
        "SELECT origin_url, username_value, password_value FROM logins \
         WHERE blacklisted_by_user = 0 AND length(password_value) > 0",
    ) && let Ok(rows) = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
    {
        for r in rows.flatten() {
            rows_raw.push(r);
        }
    }
    cleanup_sqlite_copy(&tmp_db);

    if rows_raw.is_empty() {
        return Vec::new();
    }

    let mut v10_key = [0u8; 16];
    pbkdf2_hmac::<Sha1>(b"peanuts", b"saltysalt", 1, &mut v10_key);

    #[cfg(target_os = "linux")]
    let v11_key: Option<[u8; 16]> = linux_chromium_keyring_secret(profile_dir).map(|secret| {
        let mut k = [0u8; 16];
        pbkdf2_hmac::<Sha1>(secret.as_bytes(), b"saltysalt", 1, &mut k);
        k
    });

    let iv = [b' '; 16];
    let mut out = Vec::new();
    for (origin_url, username, blob) in rows_raw {
        if username.trim().is_empty() || blob.len() <= 3 {
            continue;
        }
        let dec_key = if blob.starts_with(b"v10") {
            Some(&v10_key)
        } else {
            #[cfg(target_os = "linux")]
            {
                if blob.starts_with(b"v11") {
                    v11_key.as_ref()
                } else {
                    None
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
                None
            }
        };
        let Some(key) = dec_key else {
            continue;
        };
        if let Ok(dec) = Aes128CbcDec::new_from_slices(key, &iv)
            && let Ok(plain) = dec.decrypt_padded_vec_mut::<Pkcs7>(&blob[3..])
            && let Ok(pass) = String::from_utf8(plain)
            && !pass.is_empty()
        {
            let origin = url::Url::parse(&origin_url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
                .unwrap_or_else(|| origin_url.to_ascii_lowercase());
            if !origin.is_empty() {
                out.push((origin, username, pass));
            }
        }
    }
    out
}

pub fn read_browser_logins(bookmark_path: &Path) -> Vec<(String, String, String)> {
    let Some(profile_dir) = bookmark_path.parent() else {
        return Vec::new();
    };
    if profile_dir.join("logins.json").is_file() {
        import_firefox_logins(profile_dir)
    } else if profile_dir.join("Login Data").is_file() {
        import_chromium_logins(profile_dir)
    } else {
        Vec::new()
    }
}
