//! The game: board and talk on the screen, moves and orders from the keyboard.

use super::efi;
use super::pieces::{Sprite, sprites};
use super::screen::{Colour, Screen};
use crate::play::{describe_score, game_over, parse_user_move, san};
use crate::position::{Position, START_FEN};
use crate::search::Limits;
use crate::types::*;
use crate::uci::{Engine, NAME, VERSION};

const BACK: Colour = 0x20242a;
const PANEL: Colour = 0x2a2f37;
const TEXT: Colour = 0xe6e2d8;
const QUIET: Colour = 0x98a0ab;
const GOLD: Colour = 0xf0c860;
/// Light and dark squares, plain and touched by the last move.
const SQUARES: [[Colour; 2]; 2] = [[0xae8964, 0xebd9b3], [0xdac44c, 0xf6ec7c]];

/// How a level thinks.
enum Mind {
    /// Looks this many positions deep into every move and misjudges each by
    /// up to so many hundredths of a pawn.
    Careless(u64, i32),
    /// Milliseconds a move.
    Timed(u64),
}
use Mind::*;

const LEVELS: [(&str, Mind); 9] = [
    ("beginner", Careless(20, 350)),
    ("casual", Careless(60, 160)),
    ("club player", Careless(250, 70)),
    ("a blink", Timed(100)),
    ("1 second", Timed(1_000)),
    ("3 seconds", Timed(3_000)),
    ("10 seconds", Timed(10_000)),
    ("30 seconds", Timed(30_000)),
    ("1 minute", Timed(60_000)),
];

const HELP: &str = "\
Type a move: e4, Nf3, exd5, O-O or e2e4, then Enter. Or walk over the board with the arrow keys and take and drop a piece with Enter.
Words work too: hint, undo, new, side, flip, level 1 to level 9, bench, demo (it plays itself), fen, off, restart, quit (to the firmware).";

const KEYS: [(&str, &str); 8] = [
    ("F1", "help"),
    ("F2", "hint"),
    ("F3", "undo"),
    ("F4", "new game"),
    ("F5", "other side"),
    ("F6", "turn board"),
    ("F7 F8", "level"),
    ("F10", "switch off"),
];

/// Where a game stands on the screen, in pixels.
struct Layout {
    square: usize,
    left: usize,
    top: usize,
    panel: usize,
    /// Size of the letters' dots.
    dot: usize,
    pieces: Vec<Sprite>,
}

struct Game {
    engine: Engine,
    start: String,
    played: Vec<Move>,
    /// The moves in chess notation.
    names: Vec<String>,
    human: usize,
    level: usize,
    flipped: bool,
    /// The square under the arrow keys, once they were used, and the one a
    /// piece was taken from.
    cursor: Option<usize>,
    taken: Option<usize>,
    said: String,
    thought: String,
    input: String,
    chance: u64,
    screen: Option<(Screen, Layout)>,
}

pub fn run() {
    let screen = Screen::new().map(|s| {
        let layout = Layout::new(&s);
        (s, layout)
    });
    let out = efi::table().output;
    // SAFETY: the firmware's own object, used from its one thread.
    unsafe {
        ((*out).clear)(out);
        ((*out).show_cursor)(out, screen.is_none());
    }
    // A quarter of the largest free piece of memory, as the hash table is one piece.
    let hash = (efi::largest_free() >> 22).clamp(16, 1024);
    #[cfg(target_arch = "x86_64")]
    let cores = super::cores::count();
    #[cfg(not(target_arch = "x86_64"))]
    let cores = 1;
    let mut game = Game {
        engine: Engine::new(hash, cores),
        start: START_FEN.into(),
        played: Vec::new(),
        names: Vec::new(),
        human: WHITE,
        level: 5,
        flipped: false,
        cursor: None,
        taken: None,
        said: format!("Good day! This computer runs nothing but {NAME}. You play White: type a move such as e4 and press Enter. F1 is help."),
        thought: String::new(),
        input: String::new(),
        chance: super::nanos() | 1,
        screen,
    };
    game.play();
}

impl Layout {
    fn new(screen: &Screen) -> Layout {
        let square = ((screen.height * 9 / 10) / 8).min(screen.width * 6 / 10 / 8);
        let margin = (screen.height - 8 * square) / 2;
        let left = margin.max(square / 3);
        let panel = left + 8 * square + square / 3;
        // At least 36 letters fit beside the board, and 32 lines.
        let dot = ((screen.width - panel) / (36 * 6)).min(screen.height / (36 * 11)).max(1);
        Layout { square, left, top: margin, panel, dot, pieces: sprites(square) }
    }
}

/// `text` in lines of at most `wide` letters.
fn wrap(text: &str, wide: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for part in text.lines() {
        let mut line = String::new();
        for word in part.split(' ') {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > wide {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    lines
}

impl Game {
    fn play(&mut self) {
        loop {
            let over = game_over(&self.engine);
            if over.is_none() && self.engine.pos.stm != self.human {
                self.draw(Some("thinking..."));
                self.answer();
                // What was typed meanwhile stays in the firmware's queue.
                continue;
            }
            self.draw(None);
            if !self.key(efi::key()) {
                return;
            }
        }
    }

    // ----- Orders -----

    /// Acts on a key; false leaves the program.
    fn key(&mut self, key: efi::Key) -> bool {
        match (key.scan, key.char) {
            (1..=4, _) => {
                let at = self.cursor.map_or(self.view(28), |sq| self.view(sq));
                let (row, col) = (at / 8, at % 8);
                let to = match key.scan {
                    _ if self.cursor.is_none() => at,
                    1 => (row + 1).min(7) * 8 + col,
                    2 => row.saturating_sub(1) * 8 + col,
                    3 => row * 8 + (col + 1).min(7),
                    _ => row * 8 + col.saturating_sub(1),
                };
                self.cursor = Some(self.view(to));
            }
            (0x0b, _) => self.said = HELP.into(),
            (0x0c, _) => return self.order("hint"),
            (0x0d, _) => return self.order("undo"),
            (0x0e, _) => return self.order("new"),
            (0x0f, _) => return self.order("side"),
            (0x10, _) => return self.order("flip"),
            (0x11, _) => self.set_level(self.level.saturating_sub(1)),
            (0x12, _) => self.set_level(self.level + 1),
            (0x14, _) => {
                self.input = "off".into();
                self.said = "Press Enter to switch the computer off, Esc to go on.".into();
            }
            (0x17, _) => {
                self.input.clear();
                self.taken = None;
                self.cursor = None;
            }
            (_, 8) => _ = self.input.pop(),
            (_, 13 | 10) if self.input.is_empty() => self.touch(),
            (_, 13 | 10) => {
                let input = std::mem::take(&mut self.input);
                return self.order(input.trim());
            }
            (_, c) => {
                if let Some(c) = char::from_u32(c as u32).filter(|c| (' '..='~').contains(c)) {
                    if self.input.len() < 100 {
                        self.input.push(c);
                    }
                }
            }
        }
        true
    }

    /// Enter on a square: takes or drops a piece.
    fn touch(&mut self) {
        let Some(at) = self.cursor else { return };
        if game_over(&self.engine).is_some() {
            return;
        }
        let pos = &self.engine.pos;
        let own = |sq: usize| pos.piece_on(sq) != NO_PIECE as usize && pos.piece_on(sq) / 6 == pos.stm;
        match self.taken {
            Some(from) if from != at && !own(at) => {
                let mv = pos.legal_moves().as_slice().iter().copied().find(|m| {
                    m.from() == from && m.to() == at && (!m.is_promo() || m.promo_type() == QUEEN)
                });
                self.taken = None;
                match mv {
                    Some(mv) => self.make(mv),
                    None => self.said = "The piece cannot go there.".into(),
                }
            }
            Some(from) if from == at => self.taken = None,
            _ if own(at) => self.taken = Some(at),
            _ => {}
        }
    }

    /// Acts on a line of input; false leaves the program.
    fn order(&mut self, line: &str) -> bool {
        self.taken = None;
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word.to_ascii_lowercase().as_str() {
            "" => {}
            "help" | "?" => self.said = HELP.into(),
            "quit" | "exit" => return false,
            "off" => efi::switch_off(),
            "restart" => efi::restart(),
            "flip" => self.flipped = !self.flipped,
            "level" => match rest.trim().parse() {
                Ok(n) => self.set_level(n),
                Err(_) => self.said = "Say level 1 to level 9.".into(),
            },
            "side" => {
                self.human ^= 1;
                self.flipped = self.human == BLACK;
                self.said = format!("You play {} now.", if self.human == WHITE { "White" } else { "Black" });
            }
            "new" => self.begin(START_FEN.into()),
            "fen" if rest.is_empty() => self.said = self.engine.pos.fen(),
            "fen" => self.begin(rest.into()),
            "undo" => self.undo(),
            "hint" => self.hint(),
            "bench" => self.bench(),
            "demo" => self.demo(),
            _ if game_over(&self.engine).is_some() => self.said = "The game is over. F4 begins a new one.".into(),
            _ => match parse_user_move(&self.engine.pos, line) {
                Ok(mv) => self.make(mv),
                Err(e) => self.said = format!("{e}. F1 is help."),
            },
        }
        true
    }

    fn begin(&mut self, fen: String) {
        match Position::from_fen(&fen) {
            Ok(_) => {
                self.start = fen;
                self.engine.new_game();
                self.played.clear();
                self.said = "A new game. Good luck!".into();
                self.thought.clear();
                self.replay();
            }
            Err(e) => self.said = format!("No such position: {e}"),
        }
    }

    /// Sets the board up from the moves played.
    fn replay(&mut self) {
        let moves: Vec<String> = self.played.iter().map(|m| m.to_uci()).collect();
        let moves: Vec<&str> = moves.iter().map(String::as_str).collect();
        if let Err(e) = self.engine.set_position(&self.start, &moves) {
            self.said = e;
        }
        self.names.truncate(self.played.len());
    }

    fn undo(&mut self) {
        // Back to the player's last turn, if there was one.
        let first = self.engine.pos.stm ^ (self.played.len() & 1);
        let turns = (0..self.played.len()).rev().find(|n| first ^ (n & 1) == self.human);
        match turns {
            Some(n) => {
                self.played.truncate(n);
                self.replay();
                self.said = "Taken back.".into();
            }
            None => self.said = "There is nothing to take back.".into(),
        }
    }

    fn set_level(&mut self, level: usize) {
        self.level = level.clamp(1, LEVELS.len());
        self.said = format!("Level {}: {}.", self.level, LEVELS[self.level - 1].0);
    }

    fn make(&mut self, mv: Move) {
        self.names.push(san(&self.engine.pos, mv));
        self.played.push(mv);
        self.engine.push_move(mv);
        self.said.clear();
        self.taken = None;
    }

    // ----- The engine's part -----

    fn think(&mut self, ms: u64) -> Move {
        let start = super::nanos();
        let result = self.engine.go_sync(Limits { movetime: Some(ms), silent: true, ..Limits::default() });
        let spent = (super::nanos() - start).max(1);
        self.thought = format!(
            "depth {}  score {}  {:.2}M nodes  {} kn/s",
            result.depth,
            describe_score(result.score, self.engine.pos.stm),
            result.nodes as f64 / 1e6,
            result.nodes as u128 * 1_000_000 / spent as u128
        );
        result.best
    }

    /// The engine's move at the chosen level.
    fn answer(&mut self) {
        let mv = match LEVELS[self.level - 1].1 {
            Timed(ms) => self.think(ms),
            Careless(nodes, slip) => self.careless(nodes, slip),
        };
        let name = san(&self.engine.pos, mv);
        self.make(mv);
        self.said = format!("I play {name}.");
    }

    /// Judges every move by a tiny search and a throw of the dice.
    fn careless(&mut self, nodes: u64, slip: i32) -> Move {
        let (pos, moves) = (self.engine.pos, self.engine.pos.legal_moves());
        let mut best = (i32::MIN, Move::NONE);
        for &mv in moves.as_slice() {
            self.engine.push_move(mv);
            let score = if self.engine.pos.legal_moves().len == 0 {
                if self.engine.pos.in_check() { MATE } else { 0 }
            } else {
                -self.engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() }).score
            };
            self.engine.pos = pos;
            self.engine.history.pop();
            // xorshift
            self.chance ^= self.chance << 13;
            self.chance ^= self.chance >> 7;
            self.chance ^= self.chance << 17;
            let score = score + (self.chance % (2 * slip as u64 + 1)) as i32 - slip;
            if score > best.0 {
                best = (score, mv);
            }
        }
        self.thought = "a quick look".into();
        best.1
    }

    fn hint(&mut self) {
        if game_over(&self.engine).is_none() {
            self.draw(Some("thinking about a hint..."));
            let mv = self.think(1_000);
            self.said = format!("I would play {}.", san(&self.engine.pos, mv));
        }
    }

    /// The engine against itself until the game or the watcher's patience ends.
    fn demo(&mut self) {
        while game_over(&self.engine).is_none() {
            self.draw(Some("playing myself. Any key stops me."));
            let mv = match LEVELS[self.level - 1].1 {
                Timed(ms) => self.think(ms),
                Careless(nodes, slip) => self.careless(nodes, slip),
            };
            self.make(mv);
            if efi::hit() {
                break;
            }
        }
        // Not to answer at once for the side that has just moved.
        self.human = self.engine.pos.stm;
        self.said = "Your turn, if you like.".into();
    }

    /// The fingerprint of the search, as `bench` elsewhere, with a look at
    /// the positions.
    fn bench(&mut self) {
        let level = std::mem::replace(&mut self.engine, Engine::new(16, 1));
        let (count, start) = (crate::bench::POSITIONS.len(), super::nanos());
        let mut nodes = 0;
        for (i, fen) in crate::bench::POSITIONS.iter().enumerate() {
            self.engine.new_game();
            self.engine.set_position(fen, &[]).expect("a bench position");
            self.draw(Some(&format!("bench: position {} of {count}, {nodes} nodes so far", i + 1)));
            let limits = Limits { depth: Some(crate::bench::DEFAULT_DEPTH), silent: true, ..Limits::default() };
            nodes += self.engine.go_sync(limits).nodes;
        }
        let ms = ((super::nanos() - start) / 1_000_000).max(1);
        self.engine = level;
        self.said = format!("bench: {nodes} nodes in {ms} ms, {} nodes a second. The same count as on any other computer proves that the search is right.", nodes * 1000 / ms);
    }

    // ----- The picture -----

    /// Square to place on the screen (0 below left) and back.
    fn view(&self, sq: usize) -> usize {
        if self.flipped { 63 - sq } else { sq }
    }

    fn status(&self, busy: Option<&str>) -> String {
        match busy {
            Some(what) => format!("{NAME} is {what}").replace("is bench", "at bench"),
            None => game_over(&self.engine)
                .unwrap_or_else(|| format!("Your move, {}.", if self.human == WHITE { "White" } else { "Black" })),
        }
    }

    /// The last moves, numbered, in rows.
    fn score_sheet(&self, rows: usize) -> Vec<String> {
        let start = Position::from_fen(&self.start).map_or(WHITE, |p| p.stm);
        let mut lines = Vec::new();
        let mut line = String::new();
        for (i, name) in self.names.iter().enumerate() {
            let ply = i + start;
            if ply % 2 == 0 || i == 0 {
                line = format!("{:>3}. {:<9}", ply / 2 + 1, if ply % 2 == 0 { name } else { "..." });
                if ply % 2 == 0 {
                    lines.push(line.clone());
                    continue;
                }
                lines.push(String::new());
            }
            line.push_str(name);
            *lines.last_mut().unwrap() = std::mem::take(&mut line);
        }
        lines.split_off(lines.len().saturating_sub(rows))
    }

    fn draw(&mut self, busy: Option<&str>) {
        if let Some((mut screen, layout)) = self.screen.take() {
            self.paint(&mut screen, &layout, busy);
            screen.show();
            self.screen = Some((screen, layout));
        } else {
            self.write(busy);
        }
    }

    fn paint(&self, s: &mut Screen, l: &Layout, busy: Option<&str>) {
        let pos = &self.engine.pos;
        let size = l.square;
        s.fill(0, 0, s.width, s.height, BACK);
        s.fill(l.left - 3, l.top - 3, 8 * size + 6, 8 * size + 6, 0x100f0d);
        let goals: Vec<usize> = match self.taken {
            Some(from) => pos.legal_moves().as_slice().iter().filter(|m| m.from() == from).map(|m| m.to()).collect(),
            None => Vec::new(),
        };
        let last = self.played.last().filter(|_| busy.is_none_or(|b| !b.starts_with("bench")));
        for place in 0..64 {
            let sq = self.view(place);
            let (x, y) = (l.left + place % 8 * size, l.top + (7 - place / 8) * size);
            let light = (sq / 8 + sq % 8) % 2;
            let touched = last.is_some_and(|m| m.from() == sq || m.to() == sq);
            s.fill(x, y, size, size, SQUARES[touched as usize][light]);
            let mark = SQUARES[touched as usize][light ^ 1];
            if place / 8 == 0 {
                let letter = ((b'a' + (sq % 8) as u8) as char).to_string();
                s.text(x + size - 6 * l.dot, y + size - 9 * l.dot, l.dot, mark, &letter);
            }
            if place % 8 == 0 {
                s.text(x + l.dot, y + l.dot, l.dot, mark, &(sq / 8 + 1).to_string());
            }
            if self.taken == Some(sq) {
                s.disc(x + size / 2, y + size / 2, size / 2, 0x4c9a50, 9);
            }
            let piece = pos.piece_on(sq);
            if piece != NO_PIECE as usize {
                let (fill, edge) = if piece / 6 == WHITE { (0xfbf8f0, 0x26221e) } else { (0x45403c, 0x0c0b0a) };
                s.sprite(x, y, size, &l.pieces[piece % 6], fill, edge);
            }
            if goals.contains(&sq) {
                s.disc(x + size / 2, y + size / 2, size / 7, 0x2f7d36, 13);
            }
            if self.cursor == Some(sq) {
                let w = (size / 18).max(2);
                for (x, y, wide, high) in [(x, y, size, w), (x, y + size - w, size, w), (x, y, w, size), (x + size - w, y, w, size)] {
                    s.fill(x, y, wide, high, 0x2f6fd0);
                }
            }
        }

        let (dot, x) = (l.dot, l.panel);
        let line = 11 * dot;
        let letters = (s.width - x) / (6 * dot) - 2;
        let mut y = l.top;
        s.text(x, y, 2 * dot, GOLD, NAME);
        y += 2 * line;
        s.text(x, y, dot, QUIET, &format!("{VERSION}, {}, {} MB for its table", match self.engine.threads { 1 => "1 core".into(), n => format!("{n} cores") }, self.engine.hash_mb));
        y += line + line / 2;
        s.text(x, y, dot, TEXT, &format!("Level {} ({})", self.level, LEVELS[self.level - 1].0));
        y += line + line / 2;

        // From below: keys, what is typed, what was said; the moves between.
        let bottom = l.top + 8 * size;
        let keys_at = bottom - KEYS.len().div_ceil(2) * line;
        for (i, (key, does)) in KEYS.iter().enumerate() {
            let (x, y) = (x + i % 2 * letters / 2 * 6 * dot, keys_at + i / 2 * line);
            s.text(x, y, dot, GOLD, key);
            s.text(x + 6 * 6 * dot, y, dot, QUIET, does);
        }
        let input_at = keys_at - 5 * line / 2;
        s.fill(x - 2 * dot, input_at - 3 * dot, (letters + 1) * 6 * dot, line + 4 * dot, PANEL);
        let after = s.text(x + dot, input_at, dot, GOLD, "> ");
        let tail: String = {
            let skip = (self.input.len() + 4).saturating_sub(letters);
            self.input.chars().skip(skip).collect()
        };
        let after = s.text(after, input_at, dot, TEXT, &tail);
        if busy.is_none() {
            s.fill(after, input_at - dot, dot * 5, 9 * dot, QUIET);
        }
        let said = wrap(&self.said, letters);
        let said_at = input_at - (said.len() + 1) * line;
        for (i, text) in said.iter().enumerate() {
            s.text(x, said_at + i * line, dot, TEXT, text);
        }
        let status = wrap(&self.status(busy), letters);
        let thought = wrap(&self.thought, letters);
        let mut at = said_at - (status.len() + thought.len()) * line - line / 2;
        for text in &thought {
            s.text(x, at, dot, QUIET, text);
            at += line;
        }
        for text in &status {
            s.text(x, at, dot, GOLD, text);
            at += line;
        }
        let end = said_at - (status.len() + thought.len() + 1) * line;
        for (i, text) in self.score_sheet(end.saturating_sub(y) / line).iter().enumerate() {
            s.text(x, y + i * line, dot, TEXT, text);
        }
    }

    /// The same with the firmware's letters, for a computer without a
    /// picture, such as one that is watched over a serial line.
    fn write(&self, busy: Option<&str>) {
        let out = efi::table().output;
        // SAFETY: the firmware's own object, used from its one thread.
        let colour = |c: usize| _ = unsafe { ((*out).colour)(out, c) };
        // SAFETY: as above.
        unsafe { ((*out).clear)(out) };
        colour(0x0e);
        efi::print(&format!("{NAME} {VERSION}   level {} ({})\n\n", self.level, LEVELS[self.level - 1].0));
        let sheet = self.score_sheet(8);
        for row in 0..8 {
            colour(0x07);
            efi::print(&format!(" {} ", self.view((7 - row) * 8) / 8 + 1));
            for col in 0..8 {
                let sq = self.view((7 - row) * 8 + col);
                let piece = self.engine.pos.piece_on(sq);
                let ground = if (sq / 8 + sq % 8) % 2 == 1 { 0x60 } else { 0x20 };
                colour(ground | if piece / 6 == WHITE { 0x0f } else { 0x00 });
                let letter = if piece == NO_PIECE as usize { ' ' } else { b"PNBRQKpnbrqk"[piece] as char };
                efi::print(&format!(" {letter} "));
            }
            colour(0x07);
            efi::print(&format!("   {}\n", sheet.get(row).map_or("", String::as_str)));
        }
        let files: String = (0..8).map(|col| format!(" {} ", (b'a' + (self.view(col) % 8) as u8) as char)).collect();
        efi::print(&format!("   {files}\n\n{}\n", self.thought));
        for text in wrap(&self.said, 78) {
            efi::print(&format!("{text}\n"));
        }
        colour(0x0e);
        efi::print(&format!("{}\n", self.status(busy)));
        colour(0x0f);
        efi::print(&format!("> {}", self.input));
    }
}
