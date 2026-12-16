//! Pure fullscreen state resolution.
//!
//! True fullscreen has three drivers that must all agree on one
//! state: the F11 key (and the chrome titlebar button), the Esc key,
//! and the page itself via the HTML5 fullscreen API (a video's
//! fullscreen button). The platform backends report page requests as
//! `UserEvent::FullscreenChanged`; the host applies the result by
//! putting the tao window into real borderless fullscreen and hiding
//! the chrome. Whether a request actually changes anything is decided
//! here, as a pure function, so duplicate events (Esc during an
//! element-fullscreen exit also produces a platform "left
//! fullscreen" event, for example) collapse into a no-op instead of
//! toggling the window back on.

/// A request to change the fullscreen state, from any driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullscreenAction {
    /// Page entered HTML5 fullscreen, or an explicit enter request.
    Enter,
    /// Page left HTML5 fullscreen, Esc, or an explicit exit request.
    Exit,
    /// F11 / titlebar button: flip whatever the current state is.
    Toggle,
}

/// The state `action` asks for, given the `current` state.
pub fn target_state(current: bool, action: FullscreenAction) -> bool {
    match action {
        FullscreenAction::Enter => true,
        FullscreenAction::Exit => false,
        FullscreenAction::Toggle => !current,
    }
}

/// Resolves a request against the current state: `Some(new_state)`
/// when the window must enter or leave fullscreen, `None` when the
/// request is a duplicate of the state already in effect and the
/// caller should do nothing (no window call, no relayout churn).
pub fn resolve(current: bool, action: FullscreenAction) -> Option<bool> {
    let target = target_state(current, action);
    if target == current {
        None
    } else {
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f11_toggles_both_ways() {
        assert_eq!(resolve(false, FullscreenAction::Toggle), Some(true));
        assert_eq!(resolve(true, FullscreenAction::Toggle), Some(false));
    }

    #[test]
    fn page_enter_and_exit_drive_the_state() {
        assert_eq!(resolve(false, FullscreenAction::Enter), Some(true));
        assert_eq!(resolve(true, FullscreenAction::Exit), Some(false));
    }

    #[test]
    fn duplicate_requests_are_noops() {
        // A video asking for fullscreen twice, or the platform
        // reporting an exit that Esc already handled, must not flip
        // the window back into the opposite state.
        assert_eq!(resolve(true, FullscreenAction::Enter), None);
        assert_eq!(resolve(false, FullscreenAction::Exit), None);
    }

    #[test]
    fn target_state_matches_resolve() {
        for current in [false, true] {
            for action in [
                FullscreenAction::Enter,
                FullscreenAction::Exit,
                FullscreenAction::Toggle,
            ] {
                match resolve(current, action) {
                    Some(t) => assert_eq!(t, target_state(current, action)),
                    None => assert_eq!(target_state(current, action), current),
                }
            }
        }
    }
}
