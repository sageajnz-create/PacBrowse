//! Pure helpers for recovering a Chrome extension's real identity from
//! its `.crx` package: the signing public key in the CRX header, and the
//! extension ID Chromium derives from that key.
//!
//! Why this exists: WebView2 (like Chromium) derives an unpacked
//! extension's ID from the `key` field of its manifest. A `.crx`
//! downloaded from the Web Store carries that key only in the CRX
//! header — the extracted `manifest.json` has no `key` — so extensions
//! installed from the extracted folder were registered under a fresh,
//! self-assigned ID instead of their store ID. Servers that allowlist
//! extension IDs (muse.ai's `frame-ancestors` CSP and its pairing
//! endpoint both do) then refuse the extension point-blank. Stamping
//! the recovered key back into the manifest before registration fixes
//! the identity.
//!
//! Everything here is dependency-free byte work so the module can be
//! unit-tested standalone (`rustc --test src/extension_id.rs`).

/// SHA-256 (FIPS 180-4), compact implementation for the small inputs
/// this module hashes (public keys, a few hundred bytes).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Standard-alphabet base64 with padding (the encoding Chrome uses for
/// the manifest `key` field).
pub fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Maps 16 raw ID bytes to the 32-character `a`..`p` extension ID form
/// (each nibble becomes one letter).
pub fn id_string_from_bytes(id_bytes: &[u8]) -> String {
    let mut out = String::with_capacity(id_bytes.len() * 2);
    for byte in id_bytes {
        out.push((b'a' + (byte >> 4)) as char);
        out.push((b'a' + (byte & 0x0f)) as char);
    }
    out
}

/// The extension ID Chromium derives from a DER-encoded public key:
/// SHA-256 of the key, first 16 bytes, nibbles mapped to `a`..`p`.
pub fn extension_id_for_public_key(public_key_der: &[u8]) -> String {
    let digest = sha256(public_key_der);
    id_string_from_bytes(&digest[..16])
}

// ---------------------------------------------------------------------
// Minimal protobuf reader (just enough for the CRX3 header).
// ---------------------------------------------------------------------

enum ProtoValue<'a> {
    /// Skipped over (header fields we do not read); value unused.
    #[allow(dead_code)]
    Varint(u64),
    Bytes(&'a [u8]),
}

struct ProtoReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ProtoReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_varint(&mut self) -> Option<u64> {
        let mut value: u64 = 0;
        let mut shift = 0u32;
        loop {
            let byte = *self.data.get(self.pos)?;
            self.pos += 1;
            value |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
            if shift >= 64 {
                return None;
            }
        }
    }

    fn next_field(&mut self) -> Option<(u32, ProtoValue<'a>)> {
        if self.pos >= self.data.len() {
            return None;
        }
        let tag = self.read_varint()?;
        let field = (tag >> 3) as u32;
        match tag & 0x07 {
            0 => Some((field, ProtoValue::Varint(self.read_varint()?))),
            1 => {
                let end = self.pos.checked_add(8)?;
                let slice = self.data.get(self.pos..end)?;
                self.pos = end;
                Some((field, ProtoValue::Bytes(slice)))
            }
            2 => {
                let len = usize::try_from(self.read_varint()?).ok()?;
                let end = self.pos.checked_add(len)?;
                let slice = self.data.get(self.pos..end)?;
                self.pos = end;
                Some((field, ProtoValue::Bytes(slice)))
            }
            5 => {
                let end = self.pos.checked_add(4)?;
                let slice = self.data.get(self.pos..end)?;
                self.pos = end;
                Some((field, ProtoValue::Bytes(slice)))
            }
            _ => None,
        }
    }
}

/// Extracts the public key (DER bytes) from an `AsymmetricKeyProof`
/// message: field 1 is the key, field 2 the signature.
fn proof_public_key(proof: &[u8]) -> Option<Vec<u8>> {
    let mut reader = ProtoReader::new(proof);
    while let Some((field, value)) = reader.next_field() {
        if field == 1
            && let ProtoValue::Bytes(bytes) = value
        {
            return Some(bytes.to_vec());
        }
    }
    None
}

/// The pieces of a CRX3 header this module cares about: every signing
/// proof's public key, grouped by algorithm in header order, and the
/// package's declared ID from `signed_header_data`.
struct Crx3Header {
    rsa_keys: Vec<Vec<u8>>,
    ecdsa_keys: Vec<Vec<u8>>,
    declared_id: Option<String>,
}

/// Slices the `CrxFileHeader` protobuf out of a CRX3 buffer.
fn crx3_header_bytes(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.len() < 12 || &bytes[0..4] != b"Cr24" {
        return None;
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != 3 {
        return None;
    }
    let hdr_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let hdr_end = 12usize.checked_add(hdr_len)?;
    bytes.get(12..hdr_end)
}

/// Parses a `SignedHeaderData` message: field 1 is the `crx_id`
/// (16 raw bytes), rendered here in extension-ID string form.
fn signed_header_data_id(signed_data: &[u8]) -> Option<String> {
    let mut inner = ProtoReader::new(signed_data);
    while let Some((inner_field, inner_value)) = inner.next_field() {
        if inner_field == 1
            && let ProtoValue::Bytes(crx_id) = inner_value
            && crx_id.len() == 16
        {
            return Some(id_string_from_bytes(crx_id));
        }
    }
    None
}

/// Fully parses a CRX3 header: field 2 is a repeated `sha256_with_rsa`
/// `AsymmetricKeyProof`, field 3 the repeated `sha256_with_ecdsa`
/// equivalent, field 4 the `signed_header_data` declaring the
/// package's real extension ID.
fn parse_crx3_header(bytes: &[u8]) -> Option<Crx3Header> {
    let header = crx3_header_bytes(bytes)?;
    let mut parsed = Crx3Header {
        rsa_keys: Vec::new(),
        ecdsa_keys: Vec::new(),
        declared_id: None,
    };
    let mut reader = ProtoReader::new(header);
    while let Some((field, value)) = reader.next_field() {
        let ProtoValue::Bytes(payload) = value else {
            continue;
        };
        match field {
            2 => {
                if let Some(key) = proof_public_key(payload) {
                    parsed.rsa_keys.push(key);
                }
            }
            3 => {
                if let Some(key) = proof_public_key(payload) {
                    parsed.ecdsa_keys.push(key);
                }
            }
            4 => {
                if parsed.declared_id.is_none() {
                    parsed.declared_id = signed_header_data_id(payload);
                }
            }
            _ => {}
        }
    }
    Some(parsed)
}

/// Every proof key in a CRX3 package, in selection-preference order
/// (RSA proofs first, then ECDSA, each in header order). Empty for
/// CRX2 packages and non-CRX buffers.
fn crx3_proof_keys(parsed: &Crx3Header) -> Vec<&[u8]> {
    parsed
        .rsa_keys
        .iter()
        .chain(parsed.ecdsa_keys.iter())
        .map(|k| k.as_slice())
        .collect()
}

/// The extension IDs a CRX3 package's signing proofs derive, in
/// selection-preference order — every identity the package *could*
/// claim, for diagnostics. The one in `signed_header_data` (see
/// [`crx_embedded_id`]) is the identity it *does* claim.
pub fn crx_proof_ids(bytes: &[u8]) -> Vec<String> {
    let Some(parsed) = parse_crx3_header(bytes) else {
        return Vec::new();
    };
    crx3_proof_keys(&parsed)
        .iter()
        .map(|key| extension_id_for_public_key(key))
        .collect()
}

/// Extracts the signing public key from a `.crx` package buffer.
///
/// CRX3 packages routinely carry MULTIPLE proofs (e.g. the Web Store
/// re-signs developer packages, adding its own proof), and only one
/// proof's key derives the package's real store ID — the ID declared
/// in the header's `signed_header_data`. Taking the first proof
/// blindly can therefore stamp a key that registers the extension
/// under a stranger's ID (this is exactly what happened to the Muse
/// extension: first RSA proof → `lfoeajg…`, real ID `jnakhhjm…`). So:
/// derive every proof's ID and select the key whose ID equals the
/// declared `crx_id`. When there is no usable declaration, or no
/// proof matches it, fall back to the first RSA proof (else the first
/// ECDSA proof) so odd packages behave as they always have.
///
/// CRX2 carries the raw key directly after its length fields. Returns
/// `None` for raw ZIPs and anything malformed.
pub fn crx_public_key(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 12 || &bytes[0..4] != b"Cr24" {
        return None;
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    match version {
        2 => {
            if bytes.len() < 16 {
                return None;
            }
            let pub_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            let end = 16usize.checked_add(pub_len)?;
            bytes.get(16..end).map(|s| s.to_vec())
        }
        3 => {
            let parsed = parse_crx3_header(bytes)?;
            if let Some(declared) = &parsed.declared_id
                && let Some(key) = crx3_proof_keys(&parsed)
                    .into_iter()
                    .find(|key| extension_id_for_public_key(key) == *declared)
            {
                return Some(key.to_vec());
            }
            parsed
                .rsa_keys
                .first()
                .or_else(|| parsed.ecdsa_keys.first())
                .cloned()
        }
        _ => None,
    }
}

/// The extension ID embedded in a CRX3 package's `signed_header_data`
/// (`CrxFileHeader` field 4 → `SignedData` field 1, 16 raw bytes).
/// This is the ID the package declares for itself — the authoritative
/// identity [`crx_public_key`] selects a proof to match.
pub fn crx_embedded_id(bytes: &[u8]) -> Option<String> {
    parse_crx3_header(bytes).and_then(|parsed| parsed.declared_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 200-byte fixture key (multi-byte protobuf length varints).
    fn fixture_key() -> Vec<u8> {
        (0..200).map(|i| ((i * 37 + 11) % 256) as u8).collect()
    }

    // Expected values below were computed independently with Python
    // hashlib/base64 for the same byte strings.
    const FIXTURE_ID: &str = "foeingeidjkilppfocehbfahkpgkejpj";

    fn varint(mut v: u64) -> Vec<u8> {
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

    fn len_field(field: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = varint(((field as u64) << 3) | 2);
        out.extend(varint(payload.len() as u64));
        out.extend_from_slice(payload);
        out
    }

    /// Builds a synthetic CRX3 around `key`, with a valid
    /// signed_header_data carrying the key's derived ID bytes.
    fn synthetic_crx3(key: &[u8]) -> Vec<u8> {
        synthetic_crx3_multi(&[(2, key)], Some(key))
    }

    /// A second fixture key (180 bytes), with its Python-computed ID.
    fn fixture_key_b() -> Vec<u8> {
        (0..180).map(|i| ((i * 91 + 7) % 256) as u8).collect()
    }
    const FIXTURE_ID_B: &str = "biljgohhhadplbppkoehcgmcbcagpbcb";

    /// A third, shorter fixture key (91 bytes), with its
    /// Python-computed ID.
    fn fixture_key_c() -> Vec<u8> {
        (0..91).map(|i| ((i * 53 + 3) % 256) as u8).collect()
    }
    const FIXTURE_ID_C: &str = "mibbmmbjejgoicpjcmpopdnmohgefmpd";

    /// Builds a synthetic CRX3 with several proofs — `(field, key)`
    /// pairs, field 2 for RSA and 3 for ECDSA, in the given header
    /// order — plus, when `declared_for` is given, a
    /// signed_header_data whose crx_id is that key's derived ID
    /// bytes. Mirrors the real CRX3 layout: proofs first,
    /// signed_header_data last.
    fn synthetic_crx3_multi(proofs: &[(u32, &[u8])], declared_for: Option<&[u8]>) -> Vec<u8> {
        let mut header = Vec::new();
        for (field, key) in proofs {
            let mut proof = len_field(1, key);
            proof.extend(len_field(2, b"fake-signature"));
            header.extend(len_field(*field, &proof));
        }
        if let Some(key) = declared_for {
            let digest = sha256(key);
            header.extend(len_field(4, &len_field(1, &digest[..16])));
        }
        let mut crx = Vec::new();
        crx.extend_from_slice(b"Cr24");
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&(header.len() as u32).to_le_bytes());
        crx.extend_from_slice(&header);
        crx.extend_from_slice(b"PK\x03\x04fake-zip");
        crx
    }

    #[test]
    fn sha256_known_vectors() {
        let hex = |d: [u8; 32]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(
            hex(sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // 56-byte input: exercises the two-block padding edge.
        assert_eq!(
            hex(sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn derives_fixture_extension_id() {
        assert_eq!(extension_id_for_public_key(&fixture_key()), FIXTURE_ID);
    }

    #[test]
    fn derives_ec_key_extension_id() {
        // A realistic EC SPKI-shaped DER blob; expected ID and base64
        // computed independently with Python.
        let mut key = b"\x30\x59\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08\x2a\x86\x48\xce\x3d\x03\x01\x07\x03\x42\x00\x04".to_vec();
        key.extend(0u8..64);
        assert_eq!(
            extension_id_for_public_key(&key),
            "abdbnnkjgfepopignfhibcljjgapcgaf"
        );
        assert_eq!(
            base64_encode(&key),
            "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4vMDEyMzQ1Njc4OTo7PD0+Pw=="
        );
    }

    #[test]
    fn base64_padding_variants() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
    }

    #[test]
    fn extracts_key_and_id_from_synthetic_crx3() {
        let key = fixture_key();
        let crx = synthetic_crx3(&key);
        assert_eq!(crx_public_key(&crx), Some(key.clone()));
        assert_eq!(crx_embedded_id(&crx), Some(FIXTURE_ID.to_string()));
        // And the extracted key derives the embedded ID.
        let extracted = crx_public_key(&crx).unwrap();
        assert_eq!(extension_id_for_public_key(&extracted), FIXTURE_ID);
    }

    #[test]
    fn crx_id_bytes_convert_to_id_string() {
        // Fixed vector cross-checked with Python: bytes 0x00..=0x0f,
        // each nibble mapped to a..p.
        let raw: Vec<u8> = (0u8..16).collect();
        assert_eq!(
            id_string_from_bytes(&raw),
            "aaabacadaeafagahaiajakalamanaoap"
        );
    }

    #[test]
    fn selects_second_rsa_proof_matching_declared_id() {
        // The Muse failure shape: two RSA proofs, the package's real
        // ID belongs to the SECOND one. Position must not decide.
        let (a, b) = (fixture_key(), fixture_key_b());
        let crx = synthetic_crx3_multi(&[(2, &a), (2, &b)], Some(&b));
        assert_eq!(crx_embedded_id(&crx), Some(FIXTURE_ID_B.to_string()));
        assert_eq!(crx_public_key(&crx), Some(b));
        assert_eq!(
            crx_proof_ids(&crx),
            vec![FIXTURE_ID.to_string(), FIXTURE_ID_B.to_string()]
        );
    }

    #[test]
    fn selects_first_proof_when_it_is_the_match() {
        // Same two proofs, opposite order, first one is the match.
        let (a, b) = (fixture_key(), fixture_key_b());
        let crx = synthetic_crx3_multi(&[(2, &b), (2, &a)], Some(&b));
        assert_eq!(crx_public_key(&crx), Some(b));
    }

    #[test]
    fn selects_ecdsa_proof_matching_declared_id() {
        // RSA proof present but not the identity; the ECDSA proof is.
        let (a, c) = (fixture_key(), fixture_key_c());
        let crx = synthetic_crx3_multi(&[(2, &a), (3, &c)], Some(&c));
        assert_eq!(crx_embedded_id(&crx), Some(FIXTURE_ID_C.to_string()));
        assert_eq!(crx_public_key(&crx), Some(c));
    }

    #[test]
    fn falls_back_to_first_rsa_without_signed_header_data() {
        let (a, b) = (fixture_key(), fixture_key_b());
        let crx = synthetic_crx3_multi(&[(2, &a), (2, &b)], None);
        assert_eq!(crx_embedded_id(&crx), None);
        assert_eq!(crx_public_key(&crx), Some(a));
    }

    #[test]
    fn falls_back_to_first_rsa_when_no_proof_matches_declared_id() {
        // Declared ID belongs to a key the header does not carry:
        // selection cannot honour it, so first-RSA behaviour is kept.
        let (a, b, c) = (fixture_key(), fixture_key_b(), fixture_key_c());
        let crx = synthetic_crx3_multi(&[(2, &a), (2, &b)], Some(&c));
        assert_eq!(crx_embedded_id(&crx), Some(FIXTURE_ID_C.to_string()));
        assert_eq!(crx_public_key(&crx), Some(a));
    }

    #[test]
    fn extracts_key_from_crx2() {
        let key = fixture_key();
        let mut crx = Vec::new();
        crx.extend_from_slice(b"Cr24");
        crx.extend_from_slice(&2u32.to_le_bytes());
        crx.extend_from_slice(&(key.len() as u32).to_le_bytes());
        crx.extend_from_slice(&16u32.to_le_bytes()); // signature length
        crx.extend_from_slice(&key);
        crx.extend_from_slice(b"0123456789abcdef");
        crx.extend_from_slice(b"PK\x03\x04fake-zip");
        assert_eq!(crx_public_key(&crx), Some(key));
    }

    #[test]
    fn rejects_non_crx_and_truncated_buffers() {
        assert_eq!(crx_public_key(b"PK\x03\x04plain zip"), None);
        assert_eq!(crx_public_key(b""), None);
        assert_eq!(crx_public_key(b"Cr24"), None);
        // CRX3 with a header length far beyond the buffer.
        let mut bad = Vec::new();
        bad.extend_from_slice(b"Cr24");
        bad.extend_from_slice(&3u32.to_le_bytes());
        bad.extend_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(crx_public_key(&bad), None);
        // Truncated varint inside the header protobuf.
        let mut bad2 = Vec::new();
        let hdr = [0x12, 0x84]; // field 2, length varint cut off
        bad2.extend_from_slice(b"Cr24");
        bad2.extend_from_slice(&3u32.to_le_bytes());
        bad2.extend_from_slice(&(hdr.len() as u32).to_le_bytes());
        bad2.extend_from_slice(&hdr);
        assert_eq!(crx_public_key(&bad2), None);
        assert_eq!(crx_embedded_id(&bad2), None);
    }
}
