//! Pure construction of the extra WebView2 browser arguments used
//! by the Muse-pairing diagnostics.
//!
//! The Muse extension pairs fine in Chrome, Edge and Opera GX but
//! its pairing POST (`https://muse.ai/api/hatch/extension-pairing`)
//! is instantly refused with a bare HTTP 403 inside GridCade, and
//! neither the response body nor the extension service worker's
//! console is visible from outside the browser. Two host-side levers
//! exist, both applied through the `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`
//! environment variable, which the WebView2 runtime reads once when
//! the environment is created:
//!
//! * `--remote-debugging-port` exposes every target in the profile —
//!   pages AND extension service workers — on
//!   `http://localhost:9229/json/list`, so the failing request and
//!   the worker console can be inspected live.
//! * `--user-agent` makes the whole browser present as plain Chrome,
//!   A/B-testing the "server refuses the WebView2 fingerprint"
//!   theory with one restart.
//!
//! Both are behind default-off settings toggles and are applied in
//! `main()` after the profile is loaded but before the `WebContext`
//! (and therefore the WebView2 environment) is created. This module
//! is the pure merge logic so it can be unit-tested without a
//! WebView2 runtime: given the variable's current value and the two
//! toggles, it returns the value to set, or `None` when neither
//! toggle is on and the caller must not touch the environment at all
//! (default startup stays byte-for-byte unchanged).

/// Environment variable the WebView2 runtime reads at environment
/// creation for extra Chromium command-line arguments.
pub const ENV_VAR: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";

/// Localhost port the remote-debugging server listens on when the
/// diagnostics toggle is on. The chrome menu's "Debugging targets"
/// entry and the settings copy both point at this port.
pub const REMOTE_DEBUGGING_PORT: u16 = 9229;

/// The exact `--remote-debugging-port` argument for
/// [`REMOTE_DEBUGGING_PORT`].
pub const REMOTE_DEBUGGING_ARG: &str = "--remote-debugging-port=9229";

/// The Chrome user-agent string the A/B toggle presents. Kept in
/// sync with the minimum Chrome version the Muse extension targets
/// so the fingerprint is a plausible current Chrome on Windows.
pub const CHROME_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
    AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

fn user_agent_arg() -> String {
    // The value contains spaces, so it is quoted: the runtime parses
    // the variable as one command line and an unquoted value would
    // be truncated to "Mozilla/5.0".
    format!("--user-agent=\"{CHROME_USER_AGENT}\"")
}

fn push_arg(out: &mut String, arg: &str) {
    if !out.is_empty() {
        out.push(' ');
    }
    out.push_str(arg);
}

/// Merges the requested diagnostic arguments into the variable's
/// current value.
///
/// Returns `None` when both toggles are off — the caller must leave
/// the process environment exactly as it found it. Otherwise returns
/// the full value to set: any pre-existing arguments are preserved
/// (trimmed), and each requested flag is appended only when no form
/// of it is already present, so a user-supplied
/// `--remote-debugging-port` or `--user-agent` is respected and
/// re-running the merge never duplicates a flag.
pub fn build_browser_args(
    existing: Option<&str>,
    remote_debugging: bool,
    chrome_user_agent: bool,
) -> Option<String> {
    if !remote_debugging && !chrome_user_agent {
        return None;
    }
    let mut out = existing.map(str::trim).unwrap_or("").to_string();
    if remote_debugging && !out.contains("--remote-debugging-port") {
        push_arg(&mut out, REMOTE_DEBUGGING_ARG);
    }
    if chrome_user_agent && !out.contains("--user-agent") {
        push_arg(&mut out, &user_agent_arg());
    }
    if out.is_empty() { None } else { Some(out) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_off_never_touches_the_environment() {
        assert_eq!(build_browser_args(None, false, false), None);
        assert_eq!(
            build_browser_args(Some("--disable-gpu"), false, false),
            None
        );
    }

    #[test]
    fn remote_debugging_only() {
        assert_eq!(
            build_browser_args(None, true, false),
            Some("--remote-debugging-port=9229".to_string())
        );
        assert_eq!(
            build_browser_args(Some(""), true, false),
            Some("--remote-debugging-port=9229".to_string())
        );
    }

    #[test]
    fn chrome_user_agent_only_is_quoted() {
        assert_eq!(
            build_browser_args(None, false, true),
            Some(
                "--user-agent=\"Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
                 AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36\""
                    .to_string()
            )
        );
    }

    #[test]
    fn both_on_compose_in_order() {
        let out = build_browser_args(None, true, true).unwrap();
        assert!(out.starts_with("--remote-debugging-port=9229 --user-agent=\""));
        assert!(out.ends_with("Safari/537.36\""));
    }

    #[test]
    fn preexisting_arguments_are_preserved() {
        assert_eq!(
            build_browser_args(Some("  --disable-gpu --mute-audio  "), true, false),
            Some("--disable-gpu --mute-audio --remote-debugging-port=9229".to_string())
        );
    }

    #[test]
    fn existing_flags_are_not_duplicated() {
        // A user-supplied debugging port wins over ours.
        assert_eq!(
            build_browser_args(Some("--remote-debugging-port=1234"), true, false),
            Some("--remote-debugging-port=1234".to_string())
        );
        // A user-supplied user agent wins over ours.
        let out = build_browser_args(Some("--user-agent=\"Custom/1.0\""), false, true).unwrap();
        assert_eq!(out, "--user-agent=\"Custom/1.0\"");
        assert_eq!(out.matches("--user-agent").count(), 1);
    }

    #[test]
    fn merging_is_idempotent() {
        let once = build_browser_args(Some("--disable-gpu"), true, true).unwrap();
        let twice = build_browser_args(Some(&once), true, true).unwrap();
        assert_eq!(once, twice);
    }
}
