//! MoruMori-1 on game consoles: the engine's own sources, a board, and one
//! small file per console (`platform`) for screen, buttons, clock and disc.

#![cfg_attr(target_vendor = "sony", no_main, feature(restricted_std, asm_experimental_arch))]
#![allow(dead_code, unexpected_cfgs, unused_macros)]

#[path = "../../src/answers.rs"]
mod answers;
#[path = "../../src/attacks.rs"]
mod attacks;
#[path = "../../src/bench.rs"]
mod bench;
#[cfg(target_arch = "x86_64")]
#[path = "../../src/cpu.rs"]
mod cpu;
#[path = "../../src/eval.rs"]
mod eval;
#[path = "../../src/machine.rs"]
mod machine;
#[path = "../../src/menace.rs"]
mod menace;
#[path = "../../src/nnue.rs"]
mod nnue;
#[path = "../../src/params.rs"]
mod params;
#[path = "../../src/pawn_pairs.rs"]
mod pawn_pairs;
#[path = "../../src/play.rs"]
mod play;
#[path = "../../src/position.rs"]
mod position;
#[path = "../../src/search.rs"]
mod search;
#[path = "../../src/single.rs"]
mod single;
#[path = "../../src/story.rs"]
mod story;
#[path = "../../src/tide.rs"]
mod tide;
#[path = "../../src/threats.rs"]
mod threats;
#[path = "../../src/tt.rs"]
mod tt;
#[path = "../../src/types.rs"]
mod types;
#[path = "../../src/uci.rs"]
mod uci;

mod app;
mod console;
mod draw;
mod maths;

#[cfg_attr(target_vendor = "sony", path = "../psp/platform.rs")]
#[cfg_attr(target_os = "horizon", path = "../3ds/platform.rs")]
#[cfg_attr(not(any(target_vendor = "sony", target_os = "horizon")), path = "../desk/platform.rs")]
mod platform;

fn main() {
    platform::init();
    // A program that ends without a word helps nobody.
    std::panic::set_hook(Box::new(|what| {
        platform::log(&what.to_string());
        message(&what.to_string());
    }));
    message("Setting up the pieces...");
    attacks::init();
    position::init_cuckoo();
    search::init_tables();
    if let Err(e) = platform::network().and_then(nnue::read) {
        message(&e);
        return;
    }
    platform::log(&format!("{} bytes free", platform::room()));
    app::run();
}

/// A few words instead of the board; a mistake stays until a button is held.
fn message(text: &str) {
    let mut screens: Vec<_> = platform::SCREENS.iter().map(|&(w, h)| draw::Canvas::new(w, h)).collect();
    let (screen, ..) = platform::PANEL;
    let wide = (screens[screen].w / 6 - 4) as usize;
    let letters: Vec<char> = text.chars().filter(|c| *c != '\n').collect();
    for (i, line) in letters.chunks(wide).enumerate() {
        screens[screen].text(12, 40 + 12 * i as i32, 1, &line.iter().collect::<String>(), platform::rgb(240, 236, 228));
    }
    platform::show(&screens);
    if !text.ends_with("...") {
        while platform::alive() && platform::pad().held == 0 {
            platform::wait();
        }
    }
}
