//! Asking the search itself what its shortcuts cost (`probe` command, tune
//! build only).
//!
//! On a random sample of the places where the search reduces or prunes, it
//! also does the work it would have saved, and one record is kept: what was
//! known when the decision was made, whether the shortcut would have given
//! the wrong answer, and how many nodes either way took. A fit over a few
//! hundred thousand such records (train/probe/) says how much each fact
//! should change the decision. No game is played and nothing is learned
//! from outside: the positions are our own.

#[cfg(feature = "tune")]
use {
    crate::position::Position,
    crate::search::{Limits, Shared, Worker},
    std::io::Write,
};

/// Late move reduction: searched reduced (with a random change) and in full.
pub const LMR: u8 = 1;
/// Reverse futility: the node searched as if the rule did not exist.
pub const RFP: u8 = 2;
/// A quiet move at the pruning rules, searched whatever they say.
pub const QUIET: u8 = 3;
/// A capture in quiescence, searched whatever the rules say. `facts` holds
/// its own bits here (see `qsearch`), `spare` the victim's value, the plies
/// since the main search ended and the number of pieces.
pub const QS: u8 = 4;

/// 48 bytes, little endian.
#[derive(Clone, Copy, Default)]
pub struct Record {
    pub kind: u8,
    pub depth: u8,
    pub tried: u8,
    /// Bit 0: the shortcut's answer beats the bound; bit 1: the full answer
    /// does; bits 2 to 5: rules that would prune the move (count, futility,
    /// history, exchange).
    pub flags: u8,
    /// Depth of the reduced search, and of the full one.
    pub short: u8,
    pub full: u8,
    pub margin: i16,
    pub facts: u64,
    pub hist: i32,
    pub nodes_short: u32,
    pub nodes_full: u32,
    pub extra: i32,
    pub spare: [i32; 3],
}

impl Record {
    #[cfg(feature = "tune")]
    fn write(&self, out: &mut Vec<u8>) {
        out.extend([self.kind, self.depth, self.tried, self.flags, self.short, self.full]);
        out.extend(self.margin.to_le_bytes());
        out.extend(self.facts.to_le_bytes());
        out.extend(self.hist.to_le_bytes());
        out.extend(self.nodes_short.to_le_bytes());
        out.extend(self.nodes_full.to_le_bytes());
        out.extend(self.extra.to_le_bytes());
        self.spare.iter().for_each(|v| out.extend(v.to_le_bytes()));
    }
}

/// `probe ROOTS.fen NODES OUT KINDS [part parts]`
#[cfg(feature = "tune")]
pub fn run(args: &[String]) {
    let text = std::fs::read_to_string(&args[0]).expect("roots");
    let nodes: u64 = args[1].parse().expect("nodes");
    let kinds: u32 = args[3].split(',').map(|k| 1 << k.parse::<u32>().expect("kind")).sum();
    let number = |i: usize, default| args.get(i).map_or(default, |s| s.parse::<usize>().expect("number"));
    let (part, parts) = (number(4, 0), number(5, 1));
    crate::bank::force();
    let mut out = std::fs::File::create(&args[2]).expect("output");
    let sh = Shared::new(32, 1);
    let mut worker = Worker::new(0, sh.clone());
    for fen in text.lines().skip(part).step_by(parts) {
        let Ok(pos) = Position::from_fen(fen) else { continue };
        sh.tt.clear();
        worker.clear();
        worker.keys.clear();
        worker.probe_kinds = kinds;
        sh.stop.store(false, std::sync::atomic::Ordering::Relaxed);
        worker.iterate(&pos, &Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
        let mut bytes = Vec::with_capacity(worker.probes.len() * 44);
        worker.probes.drain(..).for_each(|r| r.write(&mut bytes));
        out.write_all(&bytes).expect("write");
    }
}
