//! No console at all: the board on a PC, for trying a change in seconds.
//! Reads one line per button from standard input (`up`, `yes`, `touch 40 50`,
//! ...), and `shot NAME` writes the screens to NAME-0.ppm, NAME-1.ppm.

use crate::app::button::*;
use crate::draw::Canvas;
use std::io::{BufRead, Read, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub const SCREENS: [(i32, i32); 1] = [(480, 272)];
pub const BOARD: (usize, i32, i32, i32) = (0, 4, 4, 33);
pub const PANEL: (usize, i32, i32, i32, i32) = (0, 278, 6, 196, 262);
pub const KEYS: &[((i32, i32, i32, i32), u32)] = &[];
pub const HELP: [&str; 2] = ["yes: choose   no: let go", "menu, back: take back"];

#[derive(Default)]
pub struct Pad {
    pub held: u32,
    pub touch: Option<(i32, i32)>,
}

static OPEN: AtomicBool = AtomicBool::new(true);
static UP_AGAIN: AtomicBool = AtomicBool::new(false);
static SHOWN: Mutex<Vec<(i32, i32, Vec<u16>)>> = Mutex::new(Vec::new());

pub fn init() {}

pub fn rgb(r: i32, g: i32, b: i32) -> u16 {
    ((r >> 3) << 11 | (g >> 2) << 5 | b >> 3) as u16
}

pub fn nanos() -> u64 {
    static FIRST: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    FIRST.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}

/// The next line of input as one press; nothing while the engine thinks.
pub fn pad() -> Pad {
    // The search asks too, and its look must not eat the next line.
    if crate::console::LOOK.try_lock().is_err() {
        return Pad::default();
    }
    if UP_AGAIN.swap(false, Relaxed) {
        return Pad::default();
    }
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).unwrap_or(0) == 0 {
        OPEN.store(false, Relaxed);
        return Pad::default();
    }
    UP_AGAIN.store(true, Relaxed);
    let words: Vec<&str> = line.split_whitespace().collect();
    let held = match words.first().copied().unwrap_or("") {
        "up" => UP,
        "down" => DOWN,
        "left" => LEFT,
        "right" => RIGHT,
        "yes" => YES,
        "no" => NO,
        "menu" => MENU,
        "back" => BACK,
        "shot" => {
            for (i, (w, h, px)) in SHOWN.lock().unwrap().iter().enumerate() {
                let mut file = std::fs::File::create(format!("{}-{i}.ppm", words[1])).unwrap();
                write!(file, "P6 {w} {h} 255\n").unwrap();
                let bytes: Vec<u8> = px.iter().flat_map(|&p| [(p >> 11 << 3) as u8, (p >> 5 << 2) as u8, (p << 3) as u8]).collect();
                file.write_all(&bytes).unwrap();
            }
            0
        }
        "touch" => return Pad { held: 0, touch: Some((words[1].parse().unwrap(), words[2].parse().unwrap())) },
        _ => 0,
    };
    Pad { held, touch: None }
}

pub fn show(screens: &[Canvas]) {
    *SHOWN.lock().unwrap() = screens.iter().map(|s| (s.w, s.h, s.px.clone())).collect();
}

pub fn wait() {}

pub fn alive() -> bool {
    OPEN.load(Relaxed)
}

pub fn room() -> usize {
    1 << 30
}

pub fn log(line: &str) {
    println!("{line}");
}

pub fn network() -> Result<impl Read, String> {
    std::fs::File::open(env!("MORUMORI_BUNDLED_NET")).map_err(|e| e.to_string())
}
