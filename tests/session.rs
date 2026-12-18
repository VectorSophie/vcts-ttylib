use std::cell::RefCell;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use vcts_ttylib::session::{install_panic_hook, Backend, Session, SessionOptions};

/// Fake terminal: records calls and tracks resulting modes.
#[derive(Default)]
struct FakeTerm {
    log: Vec<String>,
    raw: bool,
    alt: bool,
    cursor_hidden: bool,
    mouse: bool,
    fail_on: Option<&'static str>,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<FakeTerm>>);

impl Fake {
    fn call(&self, name: &str, on: bool, apply: impl FnOnce(&mut FakeTerm)) -> io::Result<()> {
        let mut t = self.0.borrow_mut();
        let entry = format!("{name}({on})");
        if t.fail_on == Some(name) {
            t.fail_on = None;
            t.log.push(format!("{entry}!fail"));
            return Err(io::Error::new(io::ErrorKind::Other, "boom"));
        }
        t.log.push(entry);
        apply(&mut t);
        Ok(())
    }
}

impl Backend for Fake {
    fn set_raw_mode(&mut self, on: bool) -> io::Result<()> {
        self.call("raw", on, |t| t.raw = on)
    }
    fn set_alternate_screen(&mut self, on: bool) -> io::Result<()> {
        self.call("alt", on, |t| t.alt = on)
    }
    fn set_cursor_visible(&mut self, v: bool) -> io::Result<()> {
        self.call("cursor_visible", v, |t| t.cursor_hidden = !v)
    }
    fn set_mouse_capture(&mut self, on: bool) -> io::Result<()> {
        self.call("mouse", on, |t| t.mouse = on)
    }
    fn clear(&mut self) -> io::Result<()> {
        self.call("clear", true, |_| {})
    }
    fn reset_style(&mut self) -> io::Result<()> {
        self.call("reset_style", true, |_| {})
    }
    fn size(&self) -> io::Result<(u16, u16)> {
        Ok((80, 24))
    }
}

/// Serializes the tests that panic, because the panic hook is process-wide.
static PANIC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn restored(t: &FakeTerm) -> bool {
    !t.raw && !t.alt && !t.cursor_hidden && !t.mouse
}

#[test]
fn enter_and_drop_restores_in_reverse_order() {
    let fake = Fake::default();
    {
        let s = Session::enter(fake.clone(), SessionOptions::fullscreen().with_mouse(true)).unwrap();
        assert!(s.is_active());
        let t = fake.0.borrow();
        assert!(t.raw && t.alt && t.cursor_hidden && t.mouse);
    }
    let t = fake.0.borrow();
    assert!(restored(&t));
    assert_eq!(
        t.log,
        [
            "raw(true)",
            "alt(true)",
            "cursor_visible(false)",
            "mouse(true)",
            "clear(true)",
            "cursor_visible(true)",
            "mouse(false)",
            "reset_style(true)",
            "alt(false)",
            "raw(false)"
        ]
    );
}

#[test]
fn explicit_restore_is_idempotent() {
    let fake = Fake::default();
    let mut s = Session::enter(fake.clone(), SessionOptions::fullscreen()).unwrap();
    s.restore().unwrap();
    let n = fake.0.borrow().log.len();
    s.restore().unwrap();
    drop(s);
    assert_eq!(fake.0.borrow().log.len(), n);
    assert!(restored(&fake.0.borrow()));
}

#[test]
fn none_options_touch_nothing() {
    let fake = Fake::default();
    drop(Session::enter(fake.clone(), SessionOptions::none()).unwrap());
    assert!(fake.0.borrow().log.is_empty());
}

#[test]
fn failure_during_enter_rolls_back() {
    let fake = Fake::default();
    fake.0.borrow_mut().fail_on = Some("cursor_visible");
    let r = Session::enter(fake.clone(), SessionOptions::fullscreen());
    assert!(r.is_err());
    let t = fake.0.borrow();
    assert!(restored(&t), "{:?}", t.log);
    assert_eq!(t.log, ["raw(true)", "alt(true)", "cursor_visible(false)!fail", "reset_style(true)", "alt(false)", "raw(false)"]);
}

#[test]
fn panic_unwinding_restores_via_drop() {
    let _g = PANIC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let fake = Fake::default();
    let f2 = fake.clone();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _s = Session::enter(f2, SessionOptions::fullscreen()).unwrap();
        panic!("render failure");
    }));
    assert!(r.is_err());
    assert!(restored(&fake.0.borrow()));
}

#[test]
fn panic_hook_runs_restore_before_previous_hook() {
    let _g = PANIC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let order = Arc::new(std::sync::Mutex::new(Vec::<&'static str>::new()));
    let o1 = order.clone();
    // The previously installed hook (stands in for the default printer).
    let o2 = order.clone();
    std::panic::set_hook(Box::new(move |_| o2.lock().unwrap().push("previous")));
    install_panic_hook(move || {
        CALLS.fetch_add(1, Ordering::SeqCst);
        o1.lock().unwrap().push("restore");
    });
    // Installing again replaces the restore fn without stacking hooks.
    let o3 = order.clone();
    install_panic_hook(move || {
        CALLS.fetch_add(1, Ordering::SeqCst);
        o3.lock().unwrap().push("restore");
    });
    let _ = std::panic::catch_unwind(|| panic!("x"));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(*order.lock().unwrap(), ["restore", "previous"]);
}
