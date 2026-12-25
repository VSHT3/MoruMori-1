//! The game: a board, a menu, and the engine on the other side. The rules
//! are the engine's own, and so is the text of the moves.

use crate::draw::{Canvas, Colour, Pieces};
use crate::platform::{self, Pad, rgb};
use crate::play::{describe_score, game_over, san};
use crate::position::START_FEN;
use crate::search::Limits;
use crate::types::*;
use crate::uci::{Engine, NAME, VERSION};
use crate::{bench, console};

/// Hash table in MB: a console searches a few thousand positions a move.
const HASH: usize = 1;
const SECONDS: [u64; 9] = [1, 2, 3, 5, 10, 20, 30, 60, 120];

const LIGHT: (i32, i32, i32) = (232, 214, 180);
const DARK: (i32, i32, i32) = (164, 122, 88);
const LAST: ((i32, i32, i32), (i32, i32, i32)) = ((236, 224, 120), (206, 182, 74));
const PICKED: (i32, i32, i32) = (128, 178, 104);

/// Width of the panel's column with everything but the moves.
pub const COLUMN: i32 = if platform::PANEL.3 > 300 { 160 } else { platform::PANEL.3 };

fn paint(c: (i32, i32, i32)) -> Colour {
    rgb(c.0, c.1, c.2)
}

/// What the player can press, whatever the console calls it.
pub mod button {
    pub const UP: u32 = 1;
    pub const DOWN: u32 = 2;
    pub const LEFT: u32 = 4;
    pub const RIGHT: u32 = 8;
    pub const YES: u32 = 16;
    pub const NO: u32 = 32;
    pub const MENU: u32 = 64;
    pub const BACK: u32 = 128;
}
use button::*;

/// Turns what is held into what was just pressed; the arrows repeat.
#[derive(Default)]
struct Keys {
    held: u32,
    touching: bool,
    again: u64,
}

impl Keys {
    fn news(&mut self, pad: &Pad) -> (u32, Option<(i32, i32)>) {
        let now = platform::nanos() / 1_000_000;
        let mut pressed = pad.held & !self.held;
        let arrows = pad.held & (UP | DOWN | LEFT | RIGHT);
        if pressed != 0 {
            self.again = now + 350;
        } else if arrows != 0 && now >= self.again {
            self.again = now + 110;
            pressed = arrows;
        }
        let touch = pad.touch.filter(|_| !self.touching);
        (self.held, self.touching) = (pad.held, pad.touch.is_some());
        (pressed, touch)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Close,
    NewWhite,
    NewBlack,
    Back,
    Time,
    Turn,
    Speed,
    Leave,
    Promote(Move),
}

struct Menu {
    items: Vec<Item>,
    at: usize,
}

pub struct App {
    engine: Engine,
    screens: Vec<Canvas>,
    pieces: Pieces,
    keys: Keys,
    /// The moves of the game, and how they are written.
    moves: Vec<Move>,
    names: Vec<String>,
    human: usize,
    seconds: usize,
    speed_depth: i32,
    turned: bool,
    cursor: usize,
    picked: Option<usize>,
    menu: Option<Menu>,
    /// What the engine thought about its last move.
    thoughts: Vec<String>,
}

pub fn run() {
    let mut app = App {
        engine: Engine::new(HASH, 1),
        screens: platform::SCREENS.iter().map(|&(w, h)| Canvas::new(w, h)).collect(),
        pieces: Pieces::new(platform::BOARD.3),
        keys: Keys::default(),
        moves: Vec::new(),
        names: Vec::new(),
        human: WHITE,
        seconds: 3,
        speed_depth: 6,
        turned: false,
        cursor: 12,
        picked: None,
        menu: None,
        thoughts: Vec::new(),
    };
    app.new_game(WHITE);
    app.draw();
    while platform::alive() {
        if app.engine.pos.stm != app.human && game_over(&app.engine).is_none() && app.menu.is_none() {
            app.think();
        }
        let (pressed, touch) = app.keys.news(&platform::pad());
        if pressed == 0 && touch.is_none() {
            platform::wait();
            continue;
        }
        if app.press(pressed, touch) {
            break;
        }
        app.draw();
    }
}

impl App {
    fn new_game(&mut self, human: usize) {
        self.engine.new_game();
        self.engine.set_position(START_FEN, &[]).unwrap();
        self.moves.clear();
        self.names.clear();
        self.thoughts.clear();
        self.human = human;
        self.turned = human == BLACK;
        self.picked = None;
        self.cursor = if human == WHITE { 12 } else { 52 };
        self.tell();
    }

    /// The position for whoever reads along (an emulator's log).
    fn tell(&self) {
        platform::log(&format!("cursor {} fen {}", square_name(self.cursor), self.engine.pos.fen()));
    }

    fn play(&mut self, mv: Move) {
        self.names.push(san(&self.engine.pos, mv));
        self.moves.push(mv);
        self.engine.push_move(mv);
        self.picked = None;
        self.tell();
    }

    /// Back to the player's turn before this one.
    fn take_back(&mut self) {
        let mut n = self.moves.len();
        while n > 0 {
            n -= 1;
            if n & 1 == self.human {
                break;
            }
        }
        if n & 1 != self.human {
            return;
        }
        self.moves.truncate(n);
        self.names.truncate(n);
        let moves: Vec<String> = self.moves.iter().map(|m| m.to_uci()).collect();
        let moves: Vec<&str> = moves.iter().map(String::as_str).collect();
        self.engine.set_position(START_FEN, &moves).unwrap();
        self.picked = None;
        self.thoughts.clear();
        self.tell();
    }

    fn think(&mut self) {
        self.draw();
        console::begin(&self.screens, SECONDS[self.seconds] * 1000);
        let limits = Limits { movetime: Some(SECONDS[self.seconds] * 1000), silent: true, ..Limits::default() };
        let start = platform::nanos();
        let result = self.engine.go_sync(limits);
        let ms = ((platform::nanos() - start) / 1_000_000).max(1);
        console::end();
        // What was held to stop the search is not a new press.
        self.keys.news(&platform::pad());
        self.thoughts = vec![
            format!("depth {}", result.depth),
            describe_score(result.score, self.engine.pos.stm),
            format!("{} positions", result.nodes),
            format!("{} a second", result.nodes * 1000 / ms),
        ];
        platform::log(&format!("think {} ms {}", ms, self.thoughts.join(", ")));
        self.cursor = result.best.to();
        self.play(result.best);
        self.draw();
    }

    fn open_menu(&mut self) {
        let items = vec![
            Item::Close, Item::NewWhite, Item::NewBlack, Item::Back, Item::Time, Item::Turn, Item::Speed, Item::Leave,
        ];
        self.menu = Some(Menu { items, at: 0 });
    }

    /// Does what the player asked for; true ends the program.
    fn press(&mut self, mut pressed: u32, touch: Option<(i32, i32)>) -> bool {
        if let Some((x, y)) = touch {
            if let Some(menu) = &mut self.menu {
                let (left, top, width, line, _) = menu_place(menu.items.len());
                let row = (y - top).div_euclid(line);
                if (left..left + width).contains(&x) && (0..menu.items.len() as i32).contains(&row) {
                    menu.at = row as usize;
                    // The number of an item with a number goes round.
                    pressed |= if matches!(menu.items[menu.at], Item::Time | Item::Speed) && x > left + width * 2 / 3 {
                        RIGHT
                    } else {
                        YES
                    };
                } else {
                    pressed |= NO;
                }
            } else if let Some(sq) = self.square_at(x, y) {
                self.cursor = sq;
                pressed |= YES;
            } else if let Some(&(_, b)) = platform::KEYS.iter().find(|((kx, ky, kw, kh), _)| {
                (*kx..kx + kw).contains(&x) && (*ky..ky + kh).contains(&y)
            }) {
                pressed |= b;
            }
        }
        if self.menu.is_some() {
            return self.press_menu(pressed);
        }
        if pressed & MENU != 0 {
            self.open_menu();
        } else if pressed & BACK != 0 {
            self.take_back();
        } else if pressed & NO != 0 {
            self.picked = None;
        } else if pressed & YES != 0 {
            self.choose();
        } else {
            let (mut file, mut rank) = (file_of(self.cursor) as i32, rank_of(self.cursor) as i32);
            let way = if self.turned { -1 } else { 1 };
            file += way * ((pressed & RIGHT != 0) as i32 - (pressed & LEFT != 0) as i32);
            rank += way * ((pressed & UP != 0) as i32 - (pressed & DOWN != 0) as i32);
            self.cursor = (rank.rem_euclid(8) * 8 + file.rem_euclid(8)) as usize;
        }
        false
    }

    /// The square under the cursor: a piece to move, or where it goes.
    fn choose(&mut self) {
        if self.engine.pos.stm != self.human || game_over(&self.engine).is_some() {
            return;
        }
        let legal = self.engine.pos.legal_moves();
        let to = self.cursor;
        if let Some(from) = self.picked {
            let ways: Vec<Move> = legal.as_slice().iter().copied().filter(|m| m.from() == from && m.to() == to).collect();
            match ways[..] {
                [] => {}
                [mv] => return self.play(mv),
                _ => {
                    let mut items: Vec<Item> = ways.into_iter().map(Item::Promote).collect();
                    items.sort_by_key(|i| if let Item::Promote(m) = i { 9 - m.promo_type() } else { 9 });
                    self.menu = Some(Menu { items, at: 0 });
                    return;
                }
            }
        }
        let again = self.picked == Some(to);
        self.picked = Some(to).filter(|&sq| !again && legal.as_slice().iter().any(|m| m.from() == sq));
    }

    fn press_menu(&mut self, pressed: u32) -> bool {
        let Some(menu) = &mut self.menu else { return false };
        let n = menu.items.len();
        if pressed & DOWN != 0 {
            menu.at = (menu.at + 1) % n;
        }
        if pressed & UP != 0 {
            menu.at = (menu.at + n - 1) % n;
        }
        let item = menu.items[menu.at];
        let step = (pressed & RIGHT != 0) as i32 - (pressed & LEFT != 0) as i32;
        if step != 0 {
            match item {
                Item::Time => self.seconds = (self.seconds as i32 + step).rem_euclid(SECONDS.len() as i32) as usize,
                Item::Speed => self.speed_depth = (self.speed_depth + step - 1).rem_euclid(13) + 1,
                _ => {}
            }
            return false;
        }
        if pressed & (NO | MENU) != 0 {
            self.menu = None;
            return false;
        }
        if pressed & YES == 0 {
            return false;
        }
        self.menu = None;
        match item {
            Item::Close | Item::Time => {}
            Item::NewWhite => self.new_game(WHITE),
            Item::NewBlack => self.new_game(BLACK),
            Item::Back => self.take_back(),
            Item::Turn => self.turned = !self.turned,
            Item::Speed => self.speed(),
            Item::Leave => return true,
            Item::Promote(mv) => self.play(mv),
        }
        false
    }

    /// The engine's `bench`: its number of positions is the same on every
    /// machine that computes right.
    fn speed(&mut self) {
        // As much hash as `bench` has, for which the game's own must go.
        let memory = platform::room() + (HASH << 20);
        let hash = if memory > 17 << 20 { 16 } else { HASH };
        self.engine.resize(hash, 1);
        let start = platform::nanos();
        let mut nodes = 0;
        let mut whole = true;
        for (i, fen) in bench::POSITIONS.iter().enumerate() {
            self.engine.new_game();
            self.engine.set_position(fen, &[]).unwrap();
            self.thoughts = vec![format!("bench {}", self.speed_depth), format!("{} of {}", i + 1, bench::POSITIONS.len()), format!("{nodes} positions")];
            self.draw();
            console::begin(&self.screens, 0);
            let limits = Limits { depth: Some(self.speed_depth), silent: true, ..Limits::default() };
            nodes += self.engine.go_sync(limits).nodes;
            if console::end() || !platform::alive() {
                whole = false;
                break;
            }
        }
        let ms = ((platform::nanos() - start) / 1_000_000).max(1);
        self.thoughts = vec![
            format!("bench {}{}", self.speed_depth, if whole { "" } else { " stopped" }),
            format!("hash {hash} MB"),
            format!("{nodes} positions"),
            format!("{} a second", nodes * 1000 / ms),
        ];
        platform::log(&format!("bench {ms} ms, {}", self.thoughts.join(", ")));
        self.engine.resize(HASH, 1);
        let moves: Vec<String> = self.moves.iter().map(|m| m.to_uci()).collect();
        let moves: Vec<&str> = moves.iter().map(String::as_str).collect();
        self.engine.set_position(START_FEN, &moves).unwrap();
        self.keys.news(&platform::pad());
    }

    /// Where a square is on its screen.
    fn corner(&self, sq: usize) -> (i32, i32) {
        let (_, left, top, tile) = platform::BOARD;
        let (file, rank) = (file_of(sq) as i32, rank_of(sq) as i32);
        let (col, row) = if self.turned { (7 - file, rank) } else { (file, 7 - rank) };
        (left + col * tile, top + row * tile)
    }

    fn square_at(&self, x: i32, y: i32) -> Option<usize> {
        let tile = platform::BOARD.3;
        (0..64).find(|&sq| {
            let (left, top) = self.corner(sq);
            (left..left + tile).contains(&x) && (top..top + tile).contains(&y)
        })
    }

    pub fn draw(&mut self) {
        for screen in &mut self.screens {
            screen.px.fill(rgb(38, 34, 40));
        }
        self.draw_board();
        self.draw_panel();
        let board = &mut self.screens[platform::BOARD.0];
        for &((x, y, w, h), b) in platform::KEYS {
            board.fill(x, y, w, h, rgb(74, 66, 78));
            board.frame(x, y, w, h, 1, rgb(120, 110, 126));
            let name = if b == MENU { "Menu" } else { "Undo" };
            board.text(x + (w - 48) / 2 + 1, y + h / 2 - 7, 2, name, rgb(240, 236, 228));
        }
        if self.menu.is_some() {
            self.draw_menu();
        }
        platform::show(&self.screens);
    }

    fn draw_board(&mut self) {
        let (screen, _, _, tile) = platform::BOARD;
        let pos = self.engine.pos;
        let legal = pos.legal_moves();
        let last = self.moves.last().copied();
        for sq in 0..64 {
            let (x, y) = self.corner(sq);
            let light = (file_of(sq) + rank_of(sq)) % 2 == 1;
            let ground = if self.picked == Some(sq) {
                PICKED
            } else if last.is_some_and(|m| m.from() == sq || m.to() == sq) {
                if light { LAST.0 } else { LAST.1 }
            } else if light {
                LIGHT
            } else {
                DARK
            };
            let canvas = &mut self.screens[screen];
            canvas.fill(x, y, tile, tile, paint(ground));
            let faint = rgb((ground.0 * 2 + 40) / 3, (ground.1 * 2 + 30) / 3, (ground.2 * 2 + 20) / 3);
            // The files along the bottom, the ranks along the left.
            if y == platform::BOARD.2 + 7 * tile {
                canvas.text(x + tile - 6, y + tile - 8, 1, &square_name(sq)[..1], faint);
            }
            if x == platform::BOARD.1 {
                canvas.text(x + 1, y + 1, 1, &square_name(sq)[1..], faint);
            }
            if pos.piece_on(sq) != NO_PIECE as usize {
                self.pieces.draw(canvas, pos.piece_on(sq), x, y, ground);
            }
            if pos.in_check() && sq == pos.king_sq(pos.stm) {
                canvas.frame(x, y, tile, tile, 2, rgb(206, 52, 44));
            }
            if self.picked.is_some_and(|from| legal.as_slice().iter().any(|m| m.from() == from && m.to() == sq)) {
                canvas.disc(x + tile / 2, y + tile / 2, tile / 7, rgb(70, 130, 60));
            }
            if sq == self.cursor && pos.stm == self.human {
                canvas.frame(x, y, tile, tile, 2, rgb(30, 96, 200));
            }
        }
    }

    fn draw_panel(&mut self) {
        let (screen, x, y, _, h) = platform::PANEL;
        let w = COLUMN;
        let canvas = &mut self.screens[screen];
        let (bright, soft, gold) = (rgb(240, 236, 228), rgb(178, 170, 182), rgb(236, 200, 110));
        let mut at = y;
        canvas.text(x, at, 2, NAME, gold);
        at += 18;
        canvas.text(x, at, 1, &format!("version {VERSION}, thinks {} s", SECONDS[self.seconds]), soft);
        at += 14;
        let over = game_over(&self.engine);
        let turn = if self.engine.pos.stm == self.human { "Your move" } else { "I think..." };
        let colour = if self.engine.pos.stm == WHITE { "White to move" } else { "Black to move" };
        match &over {
            // "Checkmate. White wins." on two lines
            Some(reason) => {
                let (head, tail) = reason.split_once([' ', ':']).unwrap_or((reason, ""));
                canvas.text(x, at, 2, head.trim_end_matches('.'), bright);
                canvas.text(x, at + 18, 1, tail.trim(), soft);
            }
            None => {
                canvas.text(x, at, 2, turn, bright);
                canvas.text(x, at + 18, 1, colour, soft);
            }
        }
        at += 40;
        for (i, line) in self.thoughts.iter().enumerate() {
            let big = i < 2 && line.len() as i32 * 12 <= w;
            canvas.text(x, at, if big { 2 } else { 1 }, line, if i == 1 { gold } else { soft });
            at += if big { 18 } else { 10 };
        }
        // The last moves, two to a line: beside the rest if there is room,
        // or else below it.
        let help = y + h - 10 * platform::HELP.len() as i32;
        let (left, top, line, size, rows) = if COLUMN < platform::PANEL.3 {
            (x + COLUMN + 10, y, 17, 2, h / 17)
        } else {
            let top = y + 18 + 14 + 40 + 58;
            (x, top, 10, 1, (help - 8 - top) / 10)
        };
        let rows = rows.max(0) as usize;
        let pairs = self.names.len().div_ceil(2);
        for (row, n) in (pairs.saturating_sub(rows)..pairs).enumerate() {
            let (white, black) = (&self.names[2 * n], self.names.get(2 * n + 1));
            let text = format!("{:>2}.{white:<7}{}", n + 1, black.map_or("", |s| s));
            canvas.text(left, top + line * row as i32, size, &text, bright);
        }
        for (i, line) in platform::HELP.iter().enumerate() {
            canvas.text(x, help + 10 * i as i32, 1, line, soft);
        }
    }

    fn draw_menu(&mut self) {
        let Some(menu) = &self.menu else { return };
        let (x, y, w, line, size) = menu_place(menu.items.len());
        let canvas = &mut self.screens[platform::BOARD.0];
        let h = line * menu.items.len() as i32;
        canvas.fill(x - 6, y - 6, w + 12, h + 12, rgb(50, 44, 54));
        canvas.frame(x - 6, y - 6, w + 12, h + 12, 2, rgb(236, 200, 110));
        for (i, item) in menu.items.iter().enumerate() {
            let text = match item {
                Item::Close => "Go on".to_string(),
                Item::NewWhite => "New, I am White".to_string(),
                Item::NewBlack => "New, I am Black".to_string(),
                Item::Back => "Take back".to_string(),
                Item::Time => format!("Time  < {} s >", SECONDS[self.seconds]),
                Item::Turn => "Turn board".to_string(),
                Item::Speed => format!("Bench < {} >", self.speed_depth),
                Item::Leave => "Leave".to_string(),
                Item::Promote(mv) => ["Knight", "Bishop", "Rook", "Queen"][mv.promo_type() - KNIGHT].to_string(),
            };
            let top = y + i as i32 * line;
            if i == menu.at {
                canvas.fill(x, top, w, line, rgb(96, 84, 104));
            }
            canvas.text(x + 6, top + (line - 7 * size) / 2, size, &text, rgb(240, 236, 228));
        }
    }
}

/// Left, top, width, height of a line, and size of the letters of a menu,
/// in the middle of the board.
fn menu_place(items: usize) -> (i32, i32, i32, i32, i32) {
    let (_, left, top, tile) = platform::BOARD;
    let (w, line) = (tile * 7, tile * 4 / 5);
    (left + tile / 2, top + (8 * tile - line * items as i32) / 2, w, line, if tile >= 48 { 3 } else { 2 })
}
