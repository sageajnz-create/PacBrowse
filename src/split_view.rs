//! Pure geometry for split view (two tabs side by side).
//!
//! The panes and the divider between them are laid out from a single
//! ratio: the left pane's share of the split width. All of that math
//! lives here as pure functions over plain numbers so it is
//! unit-testable without a window, a WebView, or a platform backend,
//! mirroring `crate::side_panel`.

/// Width of the divider strip between the two panes, in logical
/// pixels. The side panel reserves the same gap (`side_panel::GAP`).
pub const DIVIDER_WIDTH: f64 = 6.0;

/// Neither pane ever gets narrower than this if the window can help
/// it; the divider position is clamped to keep both sides usable.
pub const MIN_PANE_WIDTH: f64 = 220.0;

/// The divider can be dragged between these shares of the split
/// width, so neither pane can be dragged shut entirely.
pub const MIN_RATIO: f64 = 0.2;
pub const MAX_RATIO: f64 = 0.8;

/// Splits open at an even share unless the user has dragged the
/// divider before (the last ratio is persisted in Settings). The
/// value itself is defined in `state` (the setup binary includes
/// `state` without this module) and re-exported here so existing
/// `split_view::DEFAULT_RATIO` paths keep working.
pub use crate::state::DEFAULT_SPLIT_RATIO as DEFAULT_RATIO;

/// Clamps a stored/requested ratio into the draggable range.
/// Non-finite input (a hand-edited profile, a NaN from a stray
/// computation) falls back to the even split instead of poisoning
/// the layout math.
pub fn clamp_ratio(ratio: f64) -> f64 {
    if !ratio.is_finite() {
        return DEFAULT_RATIO;
    }
    ratio.clamp(MIN_RATIO, MAX_RATIO)
}

/// Pane geometry for a split occupying `avail_w` of content width at
/// divider position `ratio`: `(left_w, right_x, right_w)` — the left
/// pane's width, the right pane's x offset (left width + divider),
/// and the right pane's width. Both panes keep `MIN_PANE_WIDTH`
/// whenever the window is wide enough to allow it.
pub fn pane_geometry(avail_w: f64, ratio: f64) -> (f64, f64, f64) {
    let ratio = clamp_ratio(ratio);
    let max_left = (avail_w - MIN_PANE_WIDTH - DIVIDER_WIDTH).max(MIN_PANE_WIDTH);
    let left_w = ((avail_w - DIVIDER_WIDTH) * ratio)
        .round()
        .clamp(MIN_PANE_WIDTH, max_left);
    let right_x = left_w + DIVIDER_WIDTH;
    let right_w = (avail_w - right_x).max(MIN_PANE_WIDTH);
    (left_w, right_x, right_w)
}

/// Inverse of `pane_geometry`'s left edge: the ratio that puts the
/// divider's left edge at `target_left` within `avail_w` of content
/// width. This is what a divider drag computes on every pointer move;
/// the result is already clamped to the draggable range.
pub fn ratio_for_left(avail_w: f64, target_left: f64) -> f64 {
    let span = avail_w - DIVIDER_WIDTH;
    if !span.is_finite() || span <= 0.0 || !target_left.is_finite() {
        return DEFAULT_RATIO;
    }
    clamp_ratio(target_left / span)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_ratio_is_an_even_split() {
        // 1280px of content: panes split evenly around the divider.
        let (left_w, right_x, right_w) = pane_geometry(1280.0, DEFAULT_RATIO);
        assert_eq!(left_w, 637.0);
        assert_eq!(right_x, 643.0);
        assert_eq!(right_w, 637.0);
    }

    #[test]
    fn ratio_is_clamped_to_the_draggable_range() {
        assert_eq!(clamp_ratio(0.5), 0.5);
        assert_eq!(clamp_ratio(0.0), MIN_RATIO);
        assert_eq!(clamp_ratio(1.0), MAX_RATIO);
        assert_eq!(clamp_ratio(-3.0), MIN_RATIO);
        assert_eq!(clamp_ratio(f64::NAN), DEFAULT_RATIO);
        assert_eq!(clamp_ratio(f64::INFINITY), DEFAULT_RATIO);
    }

    #[test]
    fn panes_keep_their_minimum_width() {
        // Narrow window dragged fully right: the left pane stops at
        // the max the window allows and the right pane keeps 220px.
        let (left_w, right_x, right_w) = pane_geometry(500.0, MAX_RATIO);
        assert_eq!(left_w, 274.0);
        assert_eq!(right_x, 280.0);
        assert_eq!(right_w, 220.0);
        // Dragged fully left on a wide window: left pane is 220px,
        // the right pane takes everything else.
        let (left_w, right_x, right_w) = pane_geometry(1280.0, MIN_RATIO);
        assert_eq!(left_w, 255.0);
        assert_eq!(right_x, 261.0);
        assert_eq!(right_w, 1019.0);
    }

    #[test]
    fn drag_position_maps_back_to_ratio() {
        // Pointer at the middle of a 1280px split → even ratio.
        assert_eq!(ratio_for_left(1280.0, 637.0), 0.5);
        // Dragging past either edge clamps instead of closing a pane.
        assert_eq!(ratio_for_left(1280.0, -50.0), MIN_RATIO);
        assert_eq!(ratio_for_left(1280.0, 5000.0), MAX_RATIO);
        // Degenerate widths fall back to the even split.
        assert_eq!(ratio_for_left(0.0, 100.0), DEFAULT_RATIO);
        assert_eq!(ratio_for_left(1280.0, f64::NAN), DEFAULT_RATIO);
    }

    #[test]
    fn drag_round_trips_through_layout() {
        // ratio → geometry → ratio returns (within rounding) the
        // starting ratio, so the divider tracks the pointer without
        // drift while dragging.
        for ratio in [0.2, 0.35, 0.5, 0.65, 0.8] {
            let (left_w, _, _) = pane_geometry(1600.0, ratio);
            let back = ratio_for_left(1600.0, left_w);
            assert!((back - ratio).abs() < 0.001, "ratio {ratio} → {back}");
        }
    }

    #[test]
    fn reset_target_is_the_even_split() {
        // Double-click reset simply re-applies the default ratio.
        assert_eq!(clamp_ratio(DEFAULT_RATIO), 0.5);
        let (left_w, _, right_w) = pane_geometry(1024.0, DEFAULT_RATIO);
        assert_eq!(left_w, right_w);
    }
}
