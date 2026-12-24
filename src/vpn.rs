//! Built-in WireGuard VPN support (bring-your-own-config).
//!
//! GridCade ships no VPN servers: there is no trustworthy free endpoint to
//! bundle, and a browser vendor routing users through mystery free servers
//! would be a privacy liability. Instead the user pastes any standard
//! WireGuard `.conf` — a free-tier Proton VPN config, their own VPS, Mullvad,
//! etc. — and we bring the tunnel up with the OS WireGuard implementation
//! (Windows tunnel service / Linux `wg-quick`), which is kernel-accelerated
//! and system-wide. The private key never leaves the local profile.

/// Tunnel/interface name. Linux interface names cap at 15 chars, and the
/// config file is named `<name>.conf` so both platforms derive the same name.
pub const TUNNEL_NAME: &str = "gridcade-vpn";

/// Minimal structural validation so users get a readable error instead of a
/// raw `wg-quick` failure. This is not a full parser — the OS tunnel service
/// remains the authority on config validity.
pub fn validate_wireguard_config(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(
            "Paste a WireGuard config first (it needs [Interface] and [Peer] sections)."
                .to_string(),
        );
    }
    let mut has_interface = false;
    let mut has_peer = false;
    let mut keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    for raw in text.lines() {
        // WireGuard configs allow # and ; comments; values are base64 or
        // hostnames, neither of which contains either character.
        let line = raw.split(['#', ';']).next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower == "[interface]" {
            has_interface = true;
        } else if lower == "[peer]" {
            has_peer = true;
        } else if let Some((key, value)) = line.split_once('=') {
            if !value.trim().is_empty() {
                keys.insert(key.trim().to_ascii_lowercase());
            }
        }
    }
    if !has_interface {
        return Err("Config is missing the [Interface] section.".to_string());
    }
    if !has_peer {
        return Err("Config is missing the [Peer] section.".to_string());
    }
    for required in ["privatekey", "address", "publickey", "endpoint"] {
        if !keys.contains(required) {
            let label = match required {
                "privatekey" => "PrivateKey",
                "address" => "Address",
                "publickey" => "PublicKey",
                _ => "Endpoint",
            };
            return Err(format!("Config is missing `{label} = ...` (in [{}]).", if required == "privatekey" || required == "address" { "Interface" } else { "Peer" }));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Settings;

    const VALID: &str = "\
[Interface]\n\
PrivateKey = aGVsbG8td29ybGRoZWxsby13b3JsZC1oZWxsby13b3JsZA==\n\
Address = 10.2.0.2/32\n\
DNS = 10.2.0.1\n\
\n\
[Peer]\n\
PublicKey = aGVsbG8td29ybGRoZWxsby13b3JsZC1oZWxsby13b3JsZA==\n\
AllowedIPs = 0.0.0.0/0, ::/0\n\
Endpoint = example.com:51820\n";

    #[test]
    fn accepts_valid_config() {
        assert!(validate_wireguard_config(VALID).is_ok());
    }

    #[test]
    fn rejects_missing_pieces() {
        assert!(validate_wireguard_config("").is_err());
        assert!(validate_wireguard_config("hello").is_err());
        assert!(validate_wireguard_config("[Interface]\nPrivateKey = x\nAddress = 10.0.0.2/32\n").is_err());
        let no_key = VALID.replace("PrivateKey = aGVsbG8td29ybGRoZWxsby13b3JsZC1oZWxsby13b3JsZA==\n", "");
        assert!(validate_wireguard_config(&no_key).is_err());
        let no_endpoint = VALID.replace("Endpoint = example.com:51820\n", "");
        assert!(validate_wireguard_config(&no_endpoint).is_err());
    }

    #[test]
    fn settings_default_to_vpn_off() {
        let s = Settings::default();
        assert!(!s.vpn_enabled);
        assert!(s.vpn_wireguard_config.is_empty());
    }

    #[test]
    fn test_validate_wireguard_config_comments_and_whitespace() {
        let commented = "\n\
# Top-level comment\n\
   [Interface]   # inline comment\n\
\n\
   PrivateKey   =   aGVsbG8td29ybGRoZWxsby13b3JsZC1oZWxsby13b3JsZA==   # key comment\n\
   Address = 10.2.0.2/32  \n\
   ; Semicolon comment\n\
\n\
   [Peer]   \n\
   PublicKey = aGVsbG8td29ybGRoZWxsby13b3JsZC1oZWxsby13b3JsZA==  \n\
   Endpoint = example.com:51820   # server endpoint\n\
\n";
        assert!(validate_wireguard_config(commented).is_ok());

        // Missing or empty PrivateKey value
        let empty_priv = commented.replace(
            "aGVsbG8td29ybGRoZWxsby13b3JsZC1oZWxsby13b3JsZA==   # key comment",
            "   # commented out",
        );
        let err = validate_wireguard_config(&empty_priv).unwrap_err();
        assert!(err.contains("PrivateKey"), "unexpected error: {err}");

        // Missing or empty PublicKey value
        let empty_pub = commented.replace(
            "PublicKey = aGVsbG8td29ybGRoZWxsby13b3JsZC1oZWxsby13b3JsZA==",
            "PublicKey =   ",
        );
        let err = validate_wireguard_config(&empty_pub).unwrap_err();
        assert!(err.contains("PublicKey"), "unexpected error: {err}");

        // Missing or empty Endpoint value
        let empty_endpoint = commented.replace(
            "Endpoint = example.com:51820   # server endpoint",
            "Endpoint = # missing host",
        );
        let err = validate_wireguard_config(&empty_endpoint).unwrap_err();
        assert!(err.contains("Endpoint"), "unexpected error: {err}");
    }
}
