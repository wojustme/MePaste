use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::platform::{ClipboardBackend, DirectPasteBackend, WindowIdentity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectPasteCancelReason {
    SupersededOrCancelled,
    Unauthorized,
    InvalidTarget,
    PanelReopened,
    ClipboardChanged,
    FocusSwitchedToOtherApp,
    TimedOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectPasteStep {
    WaitRetry,
    ExecutePaste,
    Cancel(DirectPasteCancelReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectPasteSession {
    pub session_id: u64,
    pub target: WindowIdentity,
    pub own_window_handle: u64,
    pub own_process_id: u32,
    pub expected_clipboard_seq: u32,
    pub max_attempts: u32,
    attempts: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectPasteSnapshot {
    pub active_window: Option<WindowIdentity>,
    pub modifiers_released: bool,
    pub current_clipboard_seq: u32,
    pub is_authorized: bool,
    pub panel_is_visible: bool,
}

/// Deterministic direct-paste safety state machine matching macOS `DirectPasteService.swift`.
///
/// Guarantees:
/// - Never pastes into an invalid window handle (`0`), MePaste's own window, or MePaste's own PID.
/// - Waits for focus restoration AND modifier-key release (`Ctrl`/`Shift`/`Alt`/`Win`).
/// - Cancels immediately if the user switches to an unrelated app, clipboard changes, panel reopens,
///   permission is revoked, a newer paste starts, or `cancel()` is called.
/// - Falls back safely to clipboard-only on timeout.
#[derive(Debug, Default)]
pub struct DirectPasteGuard {
    active_session_id: AtomicU64,
    next_session_id: AtomicU64,
}

impl DirectPasteGuard {
    pub const DEFAULT_MAX_ATTEMPTS: u32 = 40;
    pub const DEFAULT_RETRY_DELAY: Duration = Duration::from_millis(25);

    pub fn new() -> Self {
        Self {
            active_session_id: AtomicU64::new(0),
            next_session_id: AtomicU64::new(1),
        }
    }

    /// Cancels any currently pending direct paste session.
    pub fn cancel(&self) {
        self.active_session_id.store(0, Ordering::SeqCst);
    }

    /// Starts a new direct paste session, invalidating any prior pending session.
    /// Returns `None` if `target` is invalid or belongs to MePaste itself.
    pub fn begin_session(
        &self,
        target: WindowIdentity,
        own_window_handle: u64,
        own_process_id: u32,
        expected_clipboard_seq: u32,
        max_attempts: u32,
    ) -> Option<DirectPasteSession> {
        self.cancel();

        if !target.is_valid()
            || (own_window_handle != 0 && target.window_handle == own_window_handle)
            || (own_process_id != 0 && target.process_id == own_process_id)
        {
            return None;
        }

        let session_id = self.next_session_id.fetch_add(1, Ordering::SeqCst);
        self.active_session_id.store(session_id, Ordering::SeqCst);

        Some(DirectPasteSession {
            session_id,
            target,
            own_window_handle,
            own_process_id,
            expected_clipboard_seq,
            max_attempts: max_attempts.max(1),
            attempts: 0,
        })
    }

    /// Evaluates one poll step for `session` against current OS state.
    pub fn evaluate_step(
        &self,
        session: &mut DirectPasteSession,
        snapshot: DirectPasteSnapshot,
    ) -> DirectPasteStep {
        if self.active_session_id.load(Ordering::SeqCst) != session.session_id {
            return DirectPasteStep::Cancel(DirectPasteCancelReason::SupersededOrCancelled);
        }
        if !snapshot.is_authorized {
            self.clear_if_active(session.session_id);
            return DirectPasteStep::Cancel(DirectPasteCancelReason::Unauthorized);
        }
        if snapshot.panel_is_visible {
            self.clear_if_active(session.session_id);
            return DirectPasteStep::Cancel(DirectPasteCancelReason::PanelReopened);
        }
        if snapshot.current_clipboard_seq != session.expected_clipboard_seq {
            self.clear_if_active(session.session_id);
            return DirectPasteStep::Cancel(DirectPasteCancelReason::ClipboardChanged);
        }

        session.attempts += 1;

        let is_target_focused = snapshot.active_window.is_some_and(|w| {
            w.window_handle == session.target.window_handle
                || (session.target.process_id != 0
                    && w.process_id == session.target.process_id
                    && w.window_handle != 0)
        });
        let is_own_focused = snapshot.active_window.is_some_and(|w| {
            (session.own_window_handle != 0 && w.window_handle == session.own_window_handle)
                || (session.own_process_id != 0 && w.process_id == session.own_process_id)
        });

        // Focus restoration is asynchronous. If the user switched to an unrelated app,
        // abort immediately instead of pasting into the wrong window.
        if let Some(active) = snapshot.active_window {
            if active.is_valid() && !is_target_focused && !is_own_focused {
                self.clear_if_active(session.session_id);
                return DirectPasteStep::Cancel(DirectPasteCancelReason::FocusSwitchedToOtherApp);
            }
        }

        if is_target_focused && snapshot.modifiers_released {
            // Atomically claim execution so a single session can execute at most once.
            if self
                .active_session_id
                .compare_exchange(
                    session.session_id,
                    0,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                )
                .is_ok()
            {
                return DirectPasteStep::ExecutePaste;
            }
            return DirectPasteStep::Cancel(DirectPasteCancelReason::SupersededOrCancelled);
        }

        if session.attempts >= session.max_attempts {
            self.clear_if_active(session.session_id);
            return DirectPasteStep::Cancel(DirectPasteCancelReason::TimedOut);
        }

        DirectPasteStep::WaitRetry
    }

    fn clear_if_active(&self, session_id: u64) {
        let _ =
            self.active_session_id
                .compare_exchange(session_id, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectPasteOutcome {
    Pasted,
    Cancelled(DirectPasteCancelReason),
}

/// Runs the direct-paste retry loop against `DirectPasteBackend` and `ClipboardBackend`.
pub fn execute_direct_paste_loop(
    guard: &DirectPasteGuard,
    mut session: DirectPasteSession,
    paste_backend: &dyn DirectPasteBackend,
    clipboard_backend: &dyn ClipboardBackend,
    panel_is_visible: &Arc<AtomicBool>,
    retry_delay: Duration,
) -> DirectPasteOutcome {
    if !paste_backend.is_authorized() {
        guard.cancel();
        return DirectPasteOutcome::Cancelled(DirectPasteCancelReason::Unauthorized);
    }

    let _ = paste_backend.restore_focus(session.target);

    loop {
        if !retry_delay.is_zero() {
            std::thread::sleep(retry_delay);
        }

        let snapshot = DirectPasteSnapshot {
            active_window: paste_backend.foreground_window(),
            modifiers_released: paste_backend.are_modifiers_released(),
            current_clipboard_seq: clipboard_backend.sequence_number(),
            is_authorized: paste_backend.is_authorized(),
            panel_is_visible: panel_is_visible.load(Ordering::SeqCst),
        };

        match guard.evaluate_step(&mut session, snapshot) {
            DirectPasteStep::WaitRetry => continue,
            DirectPasteStep::ExecutePaste => {
                if paste_backend.send_paste_shortcut(session.target).is_ok() {
                    return DirectPasteOutcome::Pasted;
                }
                return DirectPasteOutcome::Cancelled(DirectPasteCancelReason::InvalidTarget);
            }
            DirectPasteStep::Cancel(reason) => return DirectPasteOutcome::Cancelled(reason),
        }
    }
}
