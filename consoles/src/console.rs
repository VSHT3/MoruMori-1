//! What the engine asks of a console while it thinks: the time, and whether
//! the player wants the move now (src/single.rs calls `news` every few
//! positions). The bar that shows the thinking time is drawn from here too,
//! because the search has the only thread.

use crate::app::COLUMN;
use crate::app::button::{MENU, NO};
use crate::draw::Canvas;
use crate::platform::{self, rgb};
use crate::single::News;
use std::sync::Mutex;

pub use crate::platform::nanos;

pub struct Look {
    /// The panel's screen as it was when the search began, and all others.
    screens: Vec<Canvas>,
    start: u64,
    /// The time given to the search, 0 for none.
    ms: u64,
    next: u64,
    /// Buttons held since before the search do not end it.
    held: u32,
    stopped: bool,
}

pub static LOOK: Mutex<Option<Look>> = Mutex::new(None);

pub fn begin(screens: &[Canvas], ms: u64) {
    let screens = screens.iter().map(|s| Canvas { w: s.w, h: s.h, px: s.px.clone() }).collect();
    let now = nanos() / 1_000_000;
    *LOOK.lock().unwrap() = Some(Look { screens, start: now, ms, next: now, held: !0, stopped: false });
}

/// Ends what `begin` began: did the player stop the search?
pub fn end() -> bool {
    LOOK.lock().unwrap().take().is_some_and(|l| l.stopped)
}

/// `single::listen`: the player has a say in what `begin` began.
pub fn listen(_silent: bool) -> bool {
    LOOK.lock().unwrap().is_some()
}

pub fn news() -> News {
    if look() { News::Stop } else { News::Nothing }
}

/// Should the search end now?
fn look() -> bool {
    let mut guard = LOOK.lock().unwrap();
    let Some(look) = guard.as_mut() else { return false };
    let now = nanos() / 1_000_000;
    if now < look.next {
        return look.stopped;
    }
    look.next = now + 50;
    let held = platform::pad().held;
    look.stopped |= held & !look.held & (NO | MENU) != 0 || !platform::alive();
    look.held &= held;
    let (screen, x, y, _, h) = platform::PANEL;
    let w = COLUMN;
    let (top, spent) = (y + h - 10 * platform::HELP.len() as i32 - 7, (now - look.start) as i64);
    let canvas = &mut look.screens[screen];
    canvas.fill(x, top, w, 3, rgb(74, 66, 78));
    let gold = rgb(236, 200, 110);
    if look.ms > 0 {
        canvas.fill(x, top, (w as i64 * spent / look.ms as i64).min(w as i64) as i32, 3, gold);
    } else {
        // No end in sight: a mark that walks.
        canvas.fill(x + (spent / 20 % (w as i64 - 20)) as i32, top, 20, 3, gold);
    }
    platform::show(&look.screens);
    look.stopped
}
