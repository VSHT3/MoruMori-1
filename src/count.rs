//! Measurement only, never to be merged. (Copies of the process as in `exp/deep-look-count`.)
use super::*;
use std::fmt::Write as _;

unsafe extern "C" {
    fn fork() -> i32;
    fn pipe(fds: *mut i32) -> i32;
    fn read(fd: i32, buf: *mut u8, n: usize) -> isize;
    fn write(fd: i32, buf: *const u8, n: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
}
/// What a test of the hash move looked at, last.
#[derive(Clone, Copy, Default)]
pub struct Seen {
    pub quiets: i32,
    pub noisies: i32,
    pub all_quiets: i32,
    pub all_noisies: i32,
    pub left: [i32; 7],
    pub best: i32,
    pub alpha: i32,
}
pub struct Lab {
    seed: u64,
    scale: u64,
    low: u64,
    cap: u64,
    pub test: Seen,
    text: String,
    pub events: [u64; 4],
}
static mut LAB: Option<Box<Lab>> = None;
static mut ON: bool = false;
/// Turns the table into another, empty one in a copy that judges.
pub static mut SALT: u64 = 0;
pub fn lab() -> &'static mut Lab {
    unsafe { (*(&raw mut LAB)).as_mut().unwrap() }
}
#[inline(always)]
pub fn on() -> bool {
    unsafe { ON }
}
pub fn draw(one_in: u64) -> bool {
    let l = lab();
    l.seed ^= l.seed << 13;
    l.seed ^= l.seed >> 7;
    l.seed ^= l.seed << 17;
    one_in > 0 && (l.seed >> 20) % one_in == 0
}
fn tell(fd: i32, v: &[i64]) -> ! {
    let b: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    unsafe {
        write(fd, b.as_ptr(), b.len());
        _exit(0)
    }
}
fn split() -> Result<Vec<i64>, i32> {
    let mut fds = [0i32; 2];
    unsafe {
        assert!(pipe(fds.as_mut_ptr()) == 0);
        let pid = fork();
        assert!(pid >= 0, "fork");
        if pid == 0 {
            close(fds[0]);
            ON = false;
            return Err(fds[1]);
        }
        close(fds[1]);
        let mut b = vec![0u8; 1024];
        let mut have = 0;
        loop {
            let n = read(fds[0], b.as_mut_ptr().add(have), 1024 - have);
            if n <= 0 {
                break;
            }
            have += n as usize;
        }
        close(fds[0]);
        let mut st = 0;
        waitpid(pid, &mut st, 0);
        assert!(have > 0 && have % 8 == 0, "a copy died: {st}");
        Ok(b[..have].chunks(8).map(|c| i64::from_le_bytes(c.try_into().unwrap())).collect())
    }
}
/// A copy that judges: an empty table of its own, and so many nodes.
fn judge(w: &mut Worker, cap: u64) -> u64 {
    unsafe { SALT = 0x5851_F42D_4C95_7F2D };
    w.sh.tt.new_search();
    w.node_limit = w.nodes + cap;
    w.nodes
}
pub fn far(x: i32) -> i32 {
    x.clamp(-3000, 3000)
}

impl Worker {
    /// The value of the node (without its excluded move, if it has one), step by step to `depth`, open window.
    fn worth(&mut self, pos: &Position, depth: i32, ply: usize) -> [i64; 3] {
        let from = self.nodes;
        let mut said = [-9999, 0, 0];
        for d in 1..=depth {
            let v = self.search_on(pos, -INF, INF, d, ply, false);
            if self.stopped {
                break;
            }
            said = [far(v) as i64, d as i64, (self.nodes - from) as i64];
        }
        said
    }

    /// A node that failed low, by lot, judged two plies deeper from an empty table.
    #[cold]
    #[inline(never)]
    pub(super) fn failed_low(&mut self, pos: &Position, ply: usize, depth: i32, seen: &Seen, testing: bool, facts: &[i32]) {
        let l = lab();
        l.events[testing as usize] += 1;
        let one_in = if testing {
            [0, 12, 20, 20, 15, 10, 6, 4, 3, 2][depth.min(9) as usize]
        } else {
            [0, 1500, 900, 600, 300, 200, 90, 60, 40, 25][depth.min(9) as usize]
        } * l.low;
        if !draw(one_in) {
            return;
        }
        let cap = l.cap;
        let v = match split() {
            Err(fd) => {
                judge(self, cap);
                let v = self.worth(pos, depth + 2, ply);
                tell(fd, &v)
            }
            Ok(v) => v,
        };
        let mut t = format!("L {one_in} {} {} {} {} {} {} {}", testing as i32, depth, seen.best - seen.alpha, seen.quiets, seen.noisies, seen.all_quiets, seen.all_noisies);
        for x in seen.left.iter().chain(facts) {
            let _ = write!(t, " {x}");
        }
        let _ = writeln!(t, " | {} {} {}", v[0] - seen.alpha as i64, v[1], v[2]);
        lab().text += &t;
    }

    /// The hash move has just been tested, by lot: the true gap, and what each ply more would say.
    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tested(&mut self, pos: &Position, mv: Move, beta: i32, depth: i32, ply: usize, cut_node: bool, pv: bool, short: i32, score: i32, plies: i32, facts: &[i32]) {
        let l = lab();
        l.events[2] += 1;
        l.events[3] += (short > 0) as u64;
        let mut one_in = [0, 0, 0, 0, 0, 0, 0, 100, 80, 60, 40, 25, 15][depth.min(12) as usize] * l.scale;
        if short <= 0 {
            one_in *= 8;
        } else if !pv && facts[0] <= 5 {
            one_in /= 4;
        }
        one_in = one_in.max(1);
        if !draw(one_in) {
            return;
        }
        let test = l.test;
        let cap = l.cap;
        let s = ply + SS;
        let go = |w: &mut Worker, a: i32, b: i32, d: i32, cut: bool| -> i32 {
            let mut next = *pos;
            w.stack[s].number = 1;
            w.play(pos, &mut next, mv, ply);
            w.keys.push(pos.hash);
            let v = -w.search(&next, -b, -a, d, ply + 1, cut);
            w.keys.pop();
            v
        };
        let mine = match split() {
            Err(fd) => {
                let from = judge(self, 4 * cap);
                let mut said = [-9999, 0, 0];
                for d in 0..=depth {
                    let v = go(self, -INF, INF, d, false);
                    if self.stopped {
                        break;
                    }
                    said = [far(v) as i64, d as i64, (self.nodes - from) as i64];
                }
                tell(fd, &said)
            }
            Ok(v) => v,
        };
        let others = match split() {
            Err(fd) => {
                judge(self, 4 * cap);
                self.stack[s].excluded = mv;
                let v = self.worth(pos, depth + 1, ply);
                tell(fd, &v)
            }
            Ok(v) => v,
        };
        let mut t = format!("S {one_in} {depth} {} {} {short} {} {plies}", pv as i32, cut_node as i32, score - beta);
        for x in facts {
            let _ = write!(t, " {x}");
        }
        let _ = write!(t, " {} {} {} {} {}", test.quiets, test.noisies, test.all_quiets, test.all_noisies, test.best - test.alpha);
        let _ = write!(t, " | {} {} {} {} {} {} |", mine[0] - beta as i64, mine[1], mine[2], others[0] - beta as i64, others[1], others[2]);
        if pv && short > 0 {
            // The error of the value within the window, 50 to either side, against a look six plies deeper.
            for k in 0..4 {
                let v = match split() {
                    Err(fd) => {
                        let from = self.nodes;
                        self.node_limit = from + 10 * cap;
                        let v = go(self, facts[15] + beta, beta, depth - 1 + k, false);
                        tell(fd, &[far(v - beta) as i64, (self.nodes - from) as i64, self.stopped as i64])
                    }
                    Ok(v) => v,
                };
                let _ = write!(t, " {} {}", if v[2] != 0 { -9999 } else { v[0] }, v[1]);
            }
            let v = match split() {
                Err(fd) => {
                    judge(self, 20 * cap);
                    let mut said = -9999;
                    let mut at = 0;
                    for d in 1..=depth + 5 {
                        let v = go(self, beta - 200, beta + 200, d, false);
                        if self.stopped {
                            break;
                        }
                        (said, at) = (far(v - beta) as i64, d as i64);
                    }
                    tell(fd, &[said, at])
                }
                Ok(v) => v,
            };
            let _ = write!(t, " | {} {}", v[0], v[1]);
        } else if !pv && short > 0 {
            let mut any = [false; 2];
            for k in 0..4 {
                let v = match split() {
                    Err(fd) => {
                        let from = self.nodes;
                        self.node_limit = from + 4 * cap;
                        let v = go(self, beta - 1, beta, depth - 1 + k, !cut_node);
                        tell(fd, &[far(v - beta) as i64, (self.nodes - from) as i64, self.stopped as i64])
                    }
                    Ok(v) => v,
                };
                any[(v[0] >= 0) as usize] |= v[2] == 0;
                let _ = write!(t, " {} {}", if v[2] != 0 { -9999 } else { v[0] }, v[1]);
            }
            t += " |";
            if any[0] && any[1] {
                let v = match split() {
                    Err(fd) => {
                        judge(self, 10 * cap);
                        let mut v = 0;
                        for d in (1..=depth + 5).rev().step_by(2).collect::<Vec<_>>().into_iter().rev() {
                            v = go(self, beta - 1, beta, d, !cut_node);
                            if self.stopped {
                                break;
                            }
                        }
                        tell(fd, &[if self.stopped { -9999 } else { far(v - beta) as i64 }])
                    }
                    Ok(v) => v,
                };
                let _ = write!(t, " {}", v[0]);
            }
        } else {
            t += " |";
        }
        t.push('\n');
        lab().text += &t;
    }
}

/// count FILE FROM STEP NODES SCALE CAP: a line of FILE is a fen, a tab and moves.
pub fn run(a: &[String]) {
    use crate::uci::Engine;
    let n = |i: usize| a[i].parse::<u64>().unwrap();
    let text = std::fs::read_to_string(&a[0]).unwrap();
    unsafe {
        LAB = Some(Box::new(Lab {
            seed: 0x9E37_79B9_7F4A_7C15 ^ (n(1) + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93),
            scale: n(4),
            low: n(6),
            cap: n(5),
            test: Seen::default(),
            text: String::new(),
            events: [0; 4],
        }));
    }
    let nodes = n(3);
    let mut engine = Engine::new(if nodes > 300_000 { 64 } else { 16 }, 1);
    let lines: Vec<&str> = text.lines().collect();
    // Round after round another piece of each game, so that it may be stopped at any time.
    for round in 0..1000 {
        for (g, line) in lines.iter().enumerate().skip(n(1) as usize).step_by(n(2) as usize) {
            let (fen, moves) = line.split_once('\t').unwrap();
            let moves: Vec<&str> = moves.split(' ').collect();
            let (warm, own) = (3, 5);
            let most = moves.len() as i64 - 2 * (warm + own) as i64 - 6;
            if most <= 0 {
                continue;
            }
            let _ = draw(1);
            let start = (lab().seed >> 16) as i64 as u64 as usize % most as usize;
            engine.new_game();
            for k in 0..warm + own {
                engine.set_position(fen, &moves[..start + 2 * k]).unwrap();
                unsafe { ON = k >= warm };
                lab().events = [0; 4];
                let r = engine.go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
                unsafe { ON = false };
                if k >= warm {
                    let l = lab();
                    println!("G {g} {round} {} {} {} {} {} {} {}", start + 2 * k, r.score, r.depth, l.events[0], l.events[1], l.events[2], l.events[3]);
                    print!("{}", l.text);
                    l.text.clear();
                    use std::io::Write;
                    std::io::stdout().flush().unwrap();
                }
            }
        }
    }
}
