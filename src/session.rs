//! Terminal session setup and guaranteed restoration.
//!
//! [`Session`] applies the requested modes (raw mode, alternate screen,
//! hidden cursor, mouse capture) through a [`Backend`] and undoes exactly
//! those on [`Session::restore`] or on drop — including when unwinding from
//! a panic. With [`SessionOptions::none`] it does nothing, for applications
//! that manage the terminal themselves.
//!
//! A panic hook (opt-in, [`install_panic_hook`]) restores the terminal
//! *before* the panic message is printed, so the message is readable and the
//! shell is not left in raw mode on the alternate screen.
//!
//! The crossterm backend is available with one of the `crossterm-0_27`,
//! `crossterm-0_28` (alias `crossterm`) or `crossterm-0_29` features.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Which terminal modes a session enables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SessionOptions {
    /// Raw mode (no line buffering/echo, keys delivered immediately).
    pub raw_mode: bool,
    /// Switch to the alternate screen (original contents return on exit).
    pub alternate_screen: bool,
    /// Hide the text cursor.
    pub hide_cursor: bool,
    /// Report mouse events.
    pub mouse_capture: bool,
    /// Clear the screen after entering.
    pub clear: bool,
}

impl SessionOptions {
    /// Nothing enabled: the session guard is a no-op.
    pub const fn none() -> SessionOptions {
        SessionOptions { raw_mode: false, alternate_screen: false, hide_cursor: false, mouse_capture: false, clear: false }
    }

    /// Typical full-screen renderer: raw mode, alternate screen, hidden
    /// cursor, cleared screen; no mouse.
    pub const fn fullscreen() -> SessionOptions {
        SessionOptions { raw_mode: true, alternate_screen: true, hide_cursor: true, mouse_capture: false, clear: true }
    }

    /// Builder: enable or disable mouse capture.
    pub const fn with_mouse(mut self, on: bool) -> SessionOptions {
        self.mouse_capture = on;
        self
    }
}

/// Operations a session needs from the terminal. Implemented for crossterm
/// (feature-gated) and easy to fake in tests.
pub trait Backend {
    /// Enable/disable raw mode.
    fn set_raw_mode(&mut self, on: bool) -> io::Result<()>;
    /// Enter/leave the alternate screen.
    fn set_alternate_screen(&mut self, on: bool) -> io::Result<()>;
    /// Show/hide the cursor.
    fn set_cursor_visible(&mut self, visible: bool) -> io::Result<()>;
    /// Enable/disable mouse reporting.
    fn set_mouse_capture(&mut self, on: bool) -> io::Result<()>;
    /// Clear the screen.
    fn clear(&mut self) -> io::Result<()>;
    /// Reset colours and attributes.
    fn reset_style(&mut self) -> io::Result<()>;
    /// Terminal size in cells `(columns, rows)`.
    fn size(&self) -> io::Result<(u16, u16)>;
}

/// An active terminal session. Restores on drop.
#[derive(Debug)]
pub struct Session<B: Backend> {
    backend: B,
    applied: SessionOptions,
    active: bool,
}

impl<B: Backend> Session<B> {
    /// Apply `opts` through `backend`. If any step fails, the steps already
    /// applied are undone and the error is returned.
    pub fn enter(backend: B, opts: SessionOptions) -> io::Result<Session<B>> {
        let mut s = Session { backend, applied: SessionOptions::none(), active: true };
        if let Err(e) = s.apply(opts) {
            let _ = s.restore();
            return Err(e);
        }
        Ok(s)
    }

    fn apply(&mut self, opts: SessionOptions) -> io::Result<()> {
        if opts.raw_mode {
            self.backend.set_raw_mode(true)?;
            self.applied.raw_mode = true;
        }
        if opts.alternate_screen {
            self.backend.set_alternate_screen(true)?;
            self.applied.alternate_screen = true;
        }
        if opts.hide_cursor {
            self.backend.set_cursor_visible(false)?;
            self.applied.hide_cursor = true;
        }
        if opts.mouse_capture {
            self.backend.set_mouse_capture(true)?;
            self.applied.mouse_capture = true;
        }
        if opts.clear {
            self.backend.clear()?;
        }
        Ok(())
    }

    /// The options actually applied.
    pub fn options(&self) -> SessionOptions {
        self.applied
    }

    /// The backend (e.g. to query the size).
    pub fn backend(&mut self) -> &mut B {
        &mut self.backend
    }

    /// True until [`restore`](Self::restore) has run.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Undo everything that was applied, in reverse order: show cursor,
    /// mouse off, reset style, leave alternate screen, raw mode off. Every
    /// step is attempted even if an earlier one fails; the first error is
    /// returned. Idempotent.
    pub fn restore(&mut self) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }
        self.active = false;
        let a = self.applied;
        let mut first: Option<io::Error> = None;
        let mut step = |r: io::Result<()>| {
            if let Err(e) = r {
                first.get_or_insert(e);
            }
        };
        if a.hide_cursor {
            step(self.backend.set_cursor_visible(true));
        }
        if a.mouse_capture {
            step(self.backend.set_mouse_capture(false));
        }
        if a != SessionOptions::none() {
            step(self.backend.reset_style());
        }
        if a.alternate_screen {
            step(self.backend.set_alternate_screen(false));
        }
        if a.raw_mode {
            step(self.backend.set_raw_mode(false));
        }
        match first {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

impl<B: Backend> Drop for Session<B> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

type RestoreFn = Box<dyn Fn() + Send + Sync>;

static HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
static RESTORE: Mutex<Option<Arc<RestoreFn>>> = Mutex::new(None);

/// Install (once per process) a panic hook that calls `restore` before the
/// previously installed hook prints the panic. Calling it again replaces the
/// restore function without stacking hooks.
///
/// `restore` must be safe to call when the terminal is already restored.
/// [`crossterm_backend::restore_if_active`] is such a function for sessions
/// using the crossterm backend.
pub fn install_panic_hook<F: Fn() + Send + Sync + 'static>(restore: F) {
    *RESTORE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(Box::new(restore)));
    if HOOK_INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let f = RESTORE.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(f) = f {
            f();
        }
        prev(info);
    }));
}

#[cfg(any(feature = "crossterm-0_27", feature = "crossterm-0_28", feature = "crossterm-0_29"))]
pub mod crossterm_backend {
    //! Crossterm implementation of [`Backend`](super::Backend), writing to
    //! stdout.

    #[cfg(feature = "crossterm-0_29")]
    use crossterm_029 as ct;
    #[cfg(all(feature = "crossterm-0_28", not(feature = "crossterm-0_29")))]
    use crossterm_028 as ct;
    #[cfg(all(feature = "crossterm-0_27", not(feature = "crossterm-0_28"), not(feature = "crossterm-0_29")))]
    use crossterm_027 as ct;

    use std::io::{self, stdout};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    use ct::{cursor, event, execute, style, terminal};

    use super::{Backend, SessionOptions};

    /// Options of the currently active crossterm session, for the panic hook.
    static ACTIVE: Mutex<Option<SessionOptions>> = Mutex::new(None);
    /// Set when [`restore_if_active`] already restored the terminal, so the
    /// session's own restore (during unwinding) does not emit everything a
    /// second time (a second "leave alternate screen" would restore a stale
    /// saved cursor position over the panic message on some terminals).
    static RESTORED_BY_HOOK: AtomicBool = AtomicBool::new(false);

    /// Run `f` for a mode change: "on" changes always run and re-arm the
    /// hook; "off" changes are skipped if the panic hook already restored.
    fn gate(on: bool, f: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        if on {
            RESTORED_BY_HOOK.store(false, Ordering::SeqCst);
            f()
        } else if RESTORED_BY_HOOK.load(Ordering::SeqCst) {
            Ok(())
        } else {
            f()
        }
    }

    /// Crossterm backend on stdout. Records the active session's options so
    /// [`restore_if_active`] can undo them from a panic hook.
    #[derive(Debug, Default)]
    pub struct CrosstermBackend {
        opts: SessionOptions,
    }

    impl CrosstermBackend {
        /// A new backend.
        pub fn new() -> CrosstermBackend {
            CrosstermBackend::default()
        }

        fn publish(&self) {
            if RESTORED_BY_HOOK.load(Ordering::SeqCst) {
                return;
            }
            let mut g = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
            *g = if self.opts == SessionOptions::none() { None } else { Some(self.opts) };
        }
    }

    impl Backend for CrosstermBackend {
        fn set_raw_mode(&mut self, on: bool) -> io::Result<()> {
            gate(on, || if on { terminal::enable_raw_mode() } else { terminal::disable_raw_mode() })?;
            self.opts.raw_mode = on;
            self.publish();
            Ok(())
        }
        fn set_alternate_screen(&mut self, on: bool) -> io::Result<()> {
            gate(on, || if on { execute!(stdout(), terminal::EnterAlternateScreen) } else { execute!(stdout(), terminal::LeaveAlternateScreen) })?;
            self.opts.alternate_screen = on;
            self.publish();
            Ok(())
        }
        fn set_cursor_visible(&mut self, visible: bool) -> io::Result<()> {
            gate(!visible, || if visible { execute!(stdout(), cursor::Show) } else { execute!(stdout(), cursor::Hide) })?;
            self.opts.hide_cursor = !visible;
            self.publish();
            Ok(())
        }
        fn set_mouse_capture(&mut self, on: bool) -> io::Result<()> {
            gate(on, || if on { execute!(stdout(), event::EnableMouseCapture) } else { execute!(stdout(), event::DisableMouseCapture) })?;
            self.opts.mouse_capture = on;
            self.publish();
            Ok(())
        }
        fn clear(&mut self) -> io::Result<()> {
            execute!(stdout(), terminal::Clear(terminal::ClearType::All))
        }
        fn reset_style(&mut self) -> io::Result<()> {
            gate(false, || execute!(stdout(), style::ResetColor, style::SetAttribute(style::Attribute::Reset)))
        }
        fn size(&self) -> io::Result<(u16, u16)> {
            terminal::size()
        }
    }

    /// Restore whatever the active crossterm session enabled, if any. Safe
    /// to call at any time; intended for [`install_panic_hook`](super::install_panic_hook):
    ///
    /// ```no_run
    /// use vcts_ttylib::session::{install_panic_hook, crossterm_backend::restore_if_active};
    /// install_panic_hook(restore_if_active);
    /// ```
    pub fn restore_if_active() {
        let opts = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(o) = opts {
            RESTORED_BY_HOOK.store(true, Ordering::SeqCst);
            let mut out = stdout();
            if o.hide_cursor {
                let _ = execute!(out, cursor::Show);
            }
            if o.mouse_capture {
                let _ = execute!(out, event::DisableMouseCapture);
            }
            let _ = execute!(out, style::ResetColor, style::SetAttribute(style::Attribute::Reset));
            if o.alternate_screen {
                let _ = execute!(out, terminal::LeaveAlternateScreen);
            }
            if o.raw_mode {
                let _ = terminal::disable_raw_mode();
            }
        }
    }

    /// Enter a crossterm session on stdout.
    pub fn enter(opts: SessionOptions) -> io::Result<super::Session<CrosstermBackend>> {
        super::Session::enter(CrosstermBackend::new(), opts)
    }
}
