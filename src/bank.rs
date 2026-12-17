//! Feature bank: which facts about a node or a move should change which
//! search decision, and in which direction?
//!
//! Every decision of the search that compares with a margin or takes off
//! plies gets a linear term over a set of yes/no facts. All weights are zero,
//! so nothing changes by default, and without `--features tune` the whole
//! module folds away. In the tune build each weight is a UCI option
//! (`b_<decision>_<fact>`), and scripts/factorial.py plays +w against -w for
//! all of them in the same games. What earns Elo is then written into the
//! search by hand, with a weight of its own in `params.rs`.

/// Facts about the node, bits 0 to 31.
#[cfg(feature = "tune")]
pub const NODE: &[&str] = &[
    "bias", "improving", "worse", "ttpv", "cut", "pv", "evasion", "nott", "ttnoisy", "ttdeep", "ttbeta", "ttalpha",
    "volatile", "corrbig", "corrup", "pcapt", "plate", "preduced", "pnull", "endgame", "opening", "noqueens",
    "ours_hit", "theirs_hit", "rootside", "deep", "fifty", "extended", "improving4", "losing", "winning", "above",
];
/// Facts about the move, bits 32 and up.
#[cfg(feature = "tune")]
pub const MOVE: &[&str] = &[
    "check", "pawn", "king", "queen", "advanced", "into", "escape", "recapture", "again", "back", "badcapt",
    "capture", "killer", "near", "histgood", "histbad", "early", "late",
    "sibdown", "sibup", "busy", "narrow", "loses", "fresh", "firstbig",
];
#[cfg(feature = "tune")]
pub const DECISIONS: &[&str] = &["lmr", "rfp", "nmp", "fut", "lmp", "se", "ev", "hb", "pc", "qf", "dp"];
pub const LMR: usize = 0;
pub const RFP: usize = 1;
pub const NMP: usize = 2;
pub const FUT: usize = 3;
pub const LMP: usize = 4;
pub const SE: usize = 5;
pub const EV: usize = 6;
pub const HB: usize = 7;
pub const PC: usize = 8;
pub const QF: usize = 9;
pub const DP: usize = 10;
/// Facts known before the evaluation: those `EV` may use.
pub const EARLY: u64 = 1 | 1 << 3 | 1 << 4 | 1 << 7 | 0x3FF << 15;

#[cfg(feature = "tune")]
mod store {
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64};
    pub static WEIGHT: [[AtomicI32; 64]; 11] = [const { [const { AtomicI32::new(0) }; 64] }; 11];
    pub static ON: AtomicBool = AtomicBool::new(false);
    /// How often each fact held when each decision was taken (`bank` command).
    pub static SEEN: [[AtomicU64; 64]; 11] = [const { [const { AtomicU64::new(0) }; 64] }; 11];
    pub static COUNT: AtomicBool = AtomicBool::new(false);
}

/// Are there weights to apply? Facts are only gathered then.
#[inline(always)]
pub fn on() -> bool {
    #[cfg(feature = "tune")]
    return store::ON.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "tune"))]
    false
}

/// The sum of the weights of `decision` over the facts in `bits`.
#[inline(always)]
pub fn term(decision: usize, bits: u64) -> i32 {
    #[cfg(feature = "tune")]
    {
        use std::sync::atomic::Ordering::Relaxed;
        if bits == 0 {
            return 0;
        }
        let count = store::COUNT.load(Relaxed);
        let (mut left, mut sum) = (bits, 0);
        while left != 0 {
            let k = crate::types::pop_lsb(&mut left);
            sum += store::WEIGHT[decision][k].load(Relaxed);
            if count {
                store::SEEN[decision][k].fetch_add(1, Relaxed);
            }
        }
        sum
    }
    #[cfg(not(feature = "tune"))]
    {
        let _ = (decision, bits);
        0
    }
}

#[cfg(feature = "tune")]
fn names() -> impl Iterator<Item = (usize, usize, String)> {
    DECISIONS.iter().enumerate().flat_map(|(d, decision)| {
        let node = NODE.iter().enumerate();
        let mv = MOVE.iter().enumerate().map(|(k, n)| (k + 32, n));
        node.chain(mv).map(move |(k, name)| (d, k, format!("b_{decision}_{name}")))
    })
}

#[cfg(feature = "tune")]
pub fn set(name: &str, value: i32) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    let Some((d, k, _)) = names().find(|(_, _, n)| n.eq_ignore_ascii_case(name)) else { return false };
    store::WEIGHT[d][k].store(value, Relaxed);
    let any = store::WEIGHT.iter().flatten().any(|w| w.load(Relaxed) != 0);
    store::ON.store(any, Relaxed);
    true
}

#[cfg(feature = "tune")]
pub fn print_uci_options() {
    for (_, _, name) in names() {
        println!("option name {name} type spin default 0 min -8192 max 8192");
    }
}

/// Gather the facts although every weight is zero.
#[cfg(feature = "tune")]
pub fn force() {
    store::ON.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Run `search` with counting on and print how often each fact held.
#[cfg(feature = "tune")]
pub fn count(search: impl FnOnce()) {
    use std::sync::atomic::Ordering::Relaxed;
    store::ON.store(true, Relaxed);
    store::COUNT.store(true, Relaxed);
    search();
    for (d, k, name) in names() {
        let all = store::SEEN[d][0].load(Relaxed).max(1);
        println!("fact {name} {:.5} of {all}", store::SEEN[d][k].load(Relaxed) as f64 / all as f64);
    }
}
