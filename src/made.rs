//! Generated rules: a fact of the node times a fact of the move gives the first
//! look at a late move a little more depth, or a little less.
//!
//! One table holds them all, so that two hundred cost what one costs: a node
//! adds up the rows of its facts once, a move the columns of its own. Nothing
//! of this is in a normal build. In the tune build `Made` takes one sign for
//! every rule in the order of `rules()`: `+` looks deeper, `-` less deep, `0`
//! is off; `MadeDose` is the size of a step in 1/1024 ply. scripts/factorial.py
//! draws them by itself where the build has them, each rule as more against less.
//!
//! Not played: at a cost the other rules can live with, one night cannot see
//! rules this mild (EXPERIMENTS.md, "Generated rules for late moves").
#![cfg_attr(not(feature = "tune"), allow(dead_code))]

/// Facts of the node, one bit each.
pub const NODE: &[&str] = &[
    "cut", "marked", "check", "taken", "latecomer", "ahead", "behind", "nohash", "hashtakes", "hangs", "noqueens", "deep", "doubt", "rising",
];
/// Facts of the move, one bit each.
pub const MOVE: &[&str] = &[
    "pawn", "minor", "heavy", "king", "takes", "checks", "intofire", "outoffire", "back", "theirhalf", "nearking", "samemen", "liked", "disliked",
    "early", "far",
];

const ROWS: usize = NODE.len();
const COLUMNS: usize = 16;
/// What each pair of facts gives, in 1/1024 ply.
pub type Table = [[i16; COLUMNS]; ROWS];

/// Facts of a node (or of a move) as bits, in the order of the lists above.
#[inline(always)]
pub fn facts<const N: usize>(holds: [bool; N]) -> u32 {
    holds.iter().enumerate().fold(0, |bits, (i, &h)| bits | (h as u32) << i)
}

/// The rows of the facts that hold at a node, added up.
#[inline]
pub fn gather(table: &Table, node: u32) -> [i16; COLUMNS] {
    let mut sum = [0i16; COLUMNS];
    let mut left = node;
    while left != 0 {
        let row = &table[left.trailing_zeros() as usize];
        for (s, w) in sum.iter_mut().zip(row) {
            *s += w;
        }
        left &= left - 1;
    }
    sum
}

/// The depth a move with these facts gets there, in 1/1024 ply.
#[inline(always)]
pub fn worth(gathered: &[i16; COLUMNS], mv: u32) -> i32 {
    let mut sum = 0;
    let mut left = mv;
    while left != 0 {
        sum += gathered[left.trailing_zeros() as usize] as i32;
        left &= left - 1;
    }
    sum
}

/// Pairs that are no rule: too rare (under 0.3% of the late moves), or said by a switch of its own already.
const LEFT_OUT: &[(&str, &str)] = &[
    ("check", "pawn"),
    ("check", "minor"),
    ("check", "heavy"),
    ("check", "takes"),
    ("check", "checks"),
    ("check", "samemen"),
    ("check", "liked"),
    ("check", "far"),
    ("hashtakes", "checks"),
    // `f_s_many_failed`, and the relief that `eff_danger` counts.
    ("cut", "far"),
    ("hangs", "outoffire"),
];

/// The rules, as pairs of facts, in the order of the signs in `Made`.
pub fn rules() -> impl Iterator<Item = (usize, usize)> {
    (0..NODE.len()).flat_map(|n| (0..MOVE.len()).map(move |m| (n, m))).filter(|&(n, m)| !LEFT_OUT.contains(&(NODE[n], MOVE[m])))
}

#[cfg(feature = "tune")]
mod store {
    use super::Table;
    use std::sync::Mutex;
    /// The signs, the size of a step, and the table they make.
    pub static MADE: Mutex<(Vec<i16>, i16, Option<Table>)> = Mutex::new((Vec::new(), 341, None));
}

/// The table for the next search, if any rule is on.
pub fn table() -> Option<Table> {
    #[cfg(feature = "tune")]
    return store::MADE.lock().unwrap().2;
    #[cfg(not(feature = "tune"))]
    None
}

/// `Made` and `MadeDose`. False if the option is another one or the value makes no sense.
#[cfg(feature = "tune")]
pub fn set(name: &str, value: &str) -> bool {
    let mut made = store::MADE.lock().unwrap();
    match name {
        "made" => {
            let signs: Option<Vec<i16>> = value.chars().map(|c| Some(match c { '+' => 1, '-' => -1, '0' => 0, _ => return None })).collect();
            match signs {
                Some(signs) if signs.len() == rules().count() => made.0 = signs,
                _ => return false,
            }
        }
        "madedose" => match value.parse() {
            Ok(dose @ 0..=2048) => made.1 = dose,
            _ => return false,
        },
        _ => return false,
    }
    let mut table = Table::default();
    for ((n, m), sign) in rules().zip(&made.0) {
        table[n][m] = sign * made.1;
    }
    made.2 = (table != Table::default()).then_some(table);
    true
}

#[cfg(feature = "tune")]
pub fn print_uci_options() {
    println!("option name Made type string default {}", "0".repeat(rules().count()));
    println!("option name MadeDose type spin default 341 min 0 max 2048");
    // For scripts/factorial.py: the name of every sign.
    let names: Vec<String> = rules().map(|(n, m)| format!("{}.{}", NODE[n], MOVE[m])).collect();
    println!("info string made {}", names.join(" "));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_gets_the_sum_of_its_rules() {
        let mut table = Table::default();
        for (i, (n, m)) in rules().enumerate() {
            table[n][m] = if i % 3 == 0 { 341 } else { -(i as i16) };
        }
        for seed in 1..500u32 {
            let bits = seed.wrapping_mul(0x9E37_79B1);
            let (node, mv) = (bits & ((1 << NODE.len()) - 1), bits >> 16);
            let plain: i32 = rules().filter(|&(n, m)| node >> n & mv >> m & 1 != 0).map(|(n, m)| table[n][m] as i32).sum();
            assert_eq!(worth(&gather(&table, node), mv), plain);
        }
    }

    #[test]
    fn pairs_left_out_are_spelled_right() {
        assert!(LEFT_OUT.iter().all(|(n, m)| NODE.contains(n) && MOVE.contains(m)));
        assert_eq!(rules().count() + LEFT_OUT.len(), NODE.len() * MOVE.len());
    }
}
