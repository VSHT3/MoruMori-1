//! Research log for the online-layer study (off unless MORUMORI_ONLINE_LOG
//! names a file): one 128-byte record per finished main-search node that the
//! correction tables could learn from, in the order the nodes finish.
//!
//! 0 key u64 | 8 ask u32 (records written in this search when the node asked
//! for its evaluation) | 12 correction slots 6 x u32 | 36 raw, faded, static,
//! score i16 | 44 depth i8, bound, bucket, ply, side, flags u8 (1 the present
//! tables learn from it, 2 the hash table knew a score, 4 raw is not the
//! network's, 8 PV node), halfmove u8, 0 | 52 search u32 | 56 nodes u32 | 60 0
//! | 64 second-layer outputs 32 x u8 | 96 first-layer outputs 32 x u8
use std::fs::File;
use std::io::{BufWriter, Write};

pub struct Log {
    out: BufWriter<File>,
    fens: BufWriter<File>,
    pub count: u32,
    pub search: u32,
}

impl Log {
    pub fn open() -> Option<Log> {
        let path = std::env::var("MORUMORI_ONLINE_LOG").ok()?;
        let out = BufWriter::with_capacity(1 << 20, File::create(path).expect("online log"));
        let fens = BufWriter::new(File::create(format!("{}.fen", std::env::var("MORUMORI_ONLINE_LOG").unwrap())).expect("online log"));
        Some(Log { out, fens, count: 0, search: 0 })
    }
    pub fn new_search(&mut self) {
        self.out.flush().expect("online log");
        self.search += 1;
        self.count = 0;
    }
    pub fn write(&mut self, r: &[u8; 128], fen: impl Fn() -> String) {
        self.out.write_all(r).expect("online log");
        // One record in 256, drawn by its number, with its position, to be
        // searched on its own (`olabel`).
        let n = (self.search as u64) << 32 | self.count as u64;
        if n.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 56 == 0 {
            writeln!(self.fens, "{} {} {}", self.search, self.count, fen()).expect("online log");
        }
        self.count += 1;
    }
    pub fn flush(&mut self) {
        self.fens.flush().expect("online log");
        self.out.flush().expect("online log");
    }
}

/// `olabel IN NODES THREADS OUT`: every line of IN (search, record, FEN) with
/// the score of a search of its own of NODES nodes, all tables empty, and 1 if
/// its best move is a capture or promotion.
pub fn label(args: &[String]) {
    use crate::position::Position;
    use crate::search::{Limits, Shared, Worker};
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let text = std::fs::read_to_string(&args[0]).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let nodes: u64 = args[1].parse().unwrap();
    let next = AtomicUsize::new(0);
    let done = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..args[2].parse::<usize>().unwrap() {
            let work = || {
                let mut w = Worker::new(0, Shared::new(2, 1));
                while let Some(line) = lines.get(next.fetch_add(1, Relaxed)) {
                    let mut f = line.splitn(3, ' ');
                    let (a, b, fen) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
                    let pos = Position::from_fen(fen).unwrap();
                    w.sh.tt.clear();
                    w.clear();
                    w.keys.clear();
                    w.sh.stop.store(false, Relaxed);
                    let r = w.iterate(&pos, &Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
                    done.lock().unwrap().push(format!("{a} {b} {} {}\n", r.score, r.best.is_noisy() as u8));
                }
            };
            std::thread::Builder::new().stack_size(32 << 20).spawn_scoped(s, work).unwrap();
        }
    });
    std::fs::write(&args[3], done.into_inner().unwrap().concat()).unwrap();
}
