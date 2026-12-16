//! Pure geometry for the docked extension side panel.
//!
//! The panel is a separate child WebView docked at the right edge of
//! the window, below the chrome bar. Tab/split content shrinks by the
//! panel width plus a small divider gap. All of that math lives here
//! as pure functions over plain numbers so it is unit-testable without
//! a window, a WebView, or a platform backend.

/// Preferred panel width in logical pixels (Chrome's side panels open
/// at roughly this width).
pub const DEFAULT_WIDTH: f64 = 380.0;

/// Gap between the page content and the panel, mirroring the split
/// view divider width.
pub const GAP: f64 = 6.0;

/// The page content never shrinks below this width to make room for
/// the panel; the panel gives way first.
pub const MIN_CONTENT_WIDTH: f64 = 320.0;

/// Smallest/largest width a panel may take when there is room for it.
pub const MIN_WIDTH: f64 = 200.0;
pub const MAX_WIDTH: f64 = 560.0;

/// Effective panel width for a window `win_w` wide and a `requested`
/// width. Returns 0.0 when the window is too small to host a panel at
/// all (callers then treat the panel as closed for layout purposes).
pub fn panel_width(win_w: f64, requested: f64) -> f64 {
    if !win_w.is_finite() || win_w <= 0.0 {
        return 0.0;
    }
    // Room left for the panel once the content keeps its minimum.
    let room = win_w - MIN_CONTENT_WIDTH - GAP;
    if room <= 0.0 {
        return 0.0;
    }
    let desired = if requested.is_finite() && requested > 0.0 {
        requested
    } else {
        DEFAULT_WIDTH
    }
    .clamp(MIN_WIDTH, MAX_WIDTH);
    desired.min(room)
}

/// Width available to tab/split content. Full window width when the
/// panel is closed (or cannot fit); reduced by panel + gap when open.
pub fn content_width(win_w: f64, open: bool, requested: f64) -> f64 {
    if !open {
        return win_w.max(0.0);
    }
    let pw = panel_width(win_w, requested);
    if pw <= 0.0 {
        return win_w.max(0.0);
    }
    (win_w - pw - GAP).max(0.0)
}

/// Panel bounds as `(x, y, width, height)`: docked to the right edge,
/// starting under the chrome bar (`chrome_h`) and running to the
/// bottom of the window. `None` when the panel is closed or cannot
/// fit in the window.
pub fn panel_rect(
    win_w: f64,
    win_h: f64,
    chrome_h: f64,
    open: bool,
    requested: f64,
) -> Option<(f64, f64, f64, f64)> {
    if !open {
        return None;
    }
    let pw = panel_width(win_w, requested);
    if pw <= 0.0 {
        return None;
    }
    let h = (win_h - chrome_h).max(0.0);
    if h <= 0.0 {
        return None;
    }
    Some((win_w - pw, chrome_h, pw, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_panel_docks_right_below_chrome() {
        // 1280x840 window, 84px chrome bar (the app's default height).
        let (x, y, w, h) = panel_rect(1280.0, 840.0, 84.0, true, DEFAULT_WIDTH).unwrap();
        assert_eq!(w, 380.0);
        assert_eq!(x, 900.0);
        assert_eq!(y, 84.0);
        assert_eq!(h, 756.0);
        assert_eq!(content_width(1280.0, true, DEFAULT_WIDTH), 894.0);
    }

    #[test]
    fn closed_panel_leaves_content_full_width() {
        assert_eq!(content_width(1280.0, false, DEFAULT_WIDTH), 1280.0);
        assert_eq!(panel_rect(1280.0, 840.0, 84.0, false, DEFAULT_WIDTH), None);
    }

    #[test]
    fn panel_shrinks_before_content_on_small_windows() {
        // 640px window (the app's minimum width): content keeps its
        // 320px minimum and the panel takes what is left.
        assert_eq!(panel_width(640.0, DEFAULT_WIDTH), 314.0);
        assert_eq!(content_width(640.0, true, DEFAULT_WIDTH), 320.0);
        let (x, _, w, _) = panel_rect(640.0, 480.0, 84.0, true, DEFAULT_WIDTH).unwrap();
        assert_eq!((x, w), (326.0, 314.0));
    }

    #[test]
    fn tiny_window_cannot_host_a_panel() {
        assert_eq!(panel_width(300.0, DEFAULT_WIDTH), 0.0);
        assert_eq!(panel_rect(300.0, 480.0, 84.0, true, DEFAULT_WIDTH), None);
        // Layout falls back to full-width content instead of a
        // negative or sliver width.
        assert_eq!(content_width(300.0, true, DEFAULT_WIDTH), 300.0);
    }

    #[test]
    fn requested_width_is_clamped() {
        assert_eq!(panel_width(1920.0, 100.0), MIN_WIDTH);
        assert_eq!(panel_width(1920.0, 5000.0), MAX_WIDTH);
        assert_eq!(panel_width(1920.0, 420.0), 420.0);
        // Non-positive / non-finite requests fall back to the default.
        assert_eq!(panel_width(1920.0, 0.0), DEFAULT_WIDTH);
        assert_eq!(panel_width(1920.0, f64::NAN), DEFAULT_WIDTH);
    }

    #[test]
    fn panel_height_tracks_chrome_and_window() {
        // Find bar open: chrome grows, panel top follows it.
        let (_, y, _, h) = panel_rect(1280.0, 840.0, 120.0, true, DEFAULT_WIDTH).unwrap();
        assert_eq!((y, h), (120.0, 720.0));
        // Fullscreen: no chrome, panel runs the full height.
        let (_, y, _, h) = panel_rect(1280.0, 840.0, 0.0, true, DEFAULT_WIDTH).unwrap();
        assert_eq!((y, h), (0.0, 840.0));
    }
}
