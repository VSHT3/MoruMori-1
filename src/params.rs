//! Search constants.
//!
//! In a normal build each is a compile-time constant. Built with
//! `--features tune` they become UCI options, so that an automatic tuner
//! (scripts/spsa.py) can vary them between games.
//!
//! Each entry is `name = default, min, max[, step];`. The optional step is
//! the tuner's final perturbation (SPSA's c_end): a change that should be
//! worth a few Elo, about a twentieth of the sensible range. Ranges are wide
//! on purpose: the tuner clips at them. Entries without a step, like the
//! `f_*` switches, are not tuned.

#[cfg(feature = "tune")]
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

#[cfg(feature = "tune")]
pub struct Param {
    pub name: &'static str,
    pub value: &'static AtomicI32,
    pub default: i32,
    pub min: i32,
    pub max: i32,
    pub step: f64,
}

macro_rules! params {
    ($($name:ident = $default:expr, $min:expr, $max:expr $(, $step:expr)?;)*) => {
        $(
            #[cfg(not(feature = "tune"))]
            #[inline(always)]
            pub fn $name() -> i32 {
                $default
            }
            #[cfg(feature = "tune")]
            #[inline(always)]
            pub fn $name() -> i32 {
                store::$name.load(Relaxed)
            }
        )*

        #[cfg(feature = "tune")]
        #[allow(non_upper_case_globals)]
        mod store {
            use std::sync::atomic::AtomicI32;
            $(pub static $name: AtomicI32 = AtomicI32::new($default);)*
        }

        #[cfg(feature = "tune")]
        pub static LIST: &[Param] = &[
            $(Param { name: stringify!($name), value: &store::$name, default: $default, min: $min, max: $max, step: 0.0 $(+ $step)? },)*
        ];
    };
}

params! {
    // Units: a depth is counted in 1/1024 ply, odds in 1/1024 bit, and a distance
    // between scores in 1/1024 of the node's doubt ("doubts"), unless centipawns
    // are named.

    // ----- The window at the root -----
    // Aspiration half-width at the start of an iteration, in centipawns.
    asp_delta = 6, 3, 40, 1.2;
    // Wider by the square of the score over this, and by this share (1/128) of
    // itself after every miss.
    asp_score = 16000, 3000, 100000, 1500.0;
    asp_grow = 74, 16, 256, 7.0;
    // What a draw costs the side that is better at the root, and gives the
    // other: this share (1/128) of the root score, up to a limit.
    draw_share = 14, 0, 128, 3.0;
    draw_most = 14, 0, 60, 2.5;

    // ----- The belief: a value -----
    // What the network's score is worth by the men on the board (search.rs), and
    // with a pawn of either side a step from promotion, in 1/1024.
    men_share = 143, 0, 512, 16.0;
    worth_seventh = 885, 400, 1300, 20.0;
    // Fifty-move counter: the evaluation loses w / 2048 of itself by move fifty.
    fade = 513, 0, 2048, 90.0;
    // Weight of the mean error in each correction table, in 1/256.
    corr_pawn = 200, 0, 600, 24.0;
    corr_pieces = 280, 0, 600, 24.0;
    corr_moves = 200, 0, 400, 20.0;
    corr_moves4 = 110, 0, 400, 20.0;
    // One result moves a mean by (depth + 1) * gain / 16, at most rate, in 1/256
    // of the error left. The means add up, so they are a loop: its gain is
    // (corr_pawn + 2 corr_pieces + corr_moves + corr_moves4) * corr_rate / 65536
    // and must stay at or below 1.25, or an update overshoots its error.
    corr_gain = 46, 8, 160, 5.0;
    corr_rate = 64, 8, 128, 5.0;
    // No mean passes this many centipawns, and an error counts up to so many.
    corr_limit = 48, 12, 127, 4.0;
    corr_clip = 114, 32, 512, 10.0;
    // Half of the way from the evaluation to a hash score is gone where that
    // was searched so deep less one ply (1/16 ply).
    trust_half = 14, 0, 128, 2.0;

    // ----- The belief: a doubt -----
    // Centipawns of doubt where the errors are as large as usual, and the least
    // anywhere; share (1/128) of what the mean spread of the correction tables
    // is above the usual one, and of the size of the correction, on top.
    doubt_base = 46, 10, 150, 3.0;
    doubt_least = 14, 4, 60, 1.5;
    doubt_spread = 128, 0, 512, 12.0;
    doubt_shift = 32, 0, 256, 6.0;
    // Share (1/128) that a hash score of endless depth would take off it.
    doubt_known = 40, 0, 120, 8.0;
    // A spread moves by this share (1/128) of the rate of the mean; an error
    // counts for it up to so many centipawns; and a bound this near to the
    // evaluation that did not contradict it counts as no error.
    spread_usual = 26, 5, 100;
    spread_rate = 64, 8, 256, 8.0;
    spread_clip = 400, 100, 900, 30.0;
    spread_near = 60, 0, 250, 8.0;

    // ----- The odds of a move -----
    // Weight (1/128) of each memory of quiet moves: from-to with the squares
    // under attack, by pawns, after one move, after two.
    say_board = 96, 16, 256, 9.0;
    say_pawns = 76, 0, 256, 9.0;
    say_one = 146, 16, 256, 9.0;
    say_two = 140, 16, 256, 9.0;
    // Points of memory that make one bit, for quiets and for captures.
    odds_quiet = 10400, 3000, 30000, 600.0;
    odds_noisy = 11400, 3000, 40000, 900.0;
    // For the order of the quiets only (they say nothing about the odds): points for a direct check, for taking a piece out of reach of a cheaper
    // attacker (less for moving into one; value of the piece * w / 32), and
    // for attacking a dearer piece from a square no cheaper one attacks.
    odds_check = 12000, 0, 30000, 900.0;
    odds_relief = 992, 0, 3000, 90.0;
    odds_attack = 5000, 0, 20000, 600.0;
    // Captures: value of the victim * w / 16 for the order; an exchange may lose
    // this share (1/1024) of the points and still count as good.
    order_victim = 252, 100, 600, 22.0;
    order_good = 22, 0, 60, 2.5;
    // Captures: bits of the odds for each pawn (100) of the victim.
    odds_victim = 200, 0, 800, 30.0;

    // ----- What moves teach (the delta rule) -----
    // Share (1/1024) of the surprise that a result moves each memory by: so much
    // for every ply, less this, up to a limit; apart for captures.
    teach_ply = 12, 2, 60, 1.0;
    teach_less = 6, -40, 60, 2.0;
    teach_most = 90, 20, 300, 6.0;
    teach_noisy_ply = 21, 4, 90, 1.7;
    teach_noisy_less = 11, -60, 90, 3.0;
    teach_noisy_most = 150, 30, 500, 10.0;
    // The outcome of a move that fell just short of beta, in 1/128 of a full
    // failure, and the doubts at which it is a full one.
    teach_near = 80, 0, 128, 7.0;
    teach_far = 2048, 256, 10000, 200.0;
    // Share (1/128) of a lesson for the opponent's quiet move that no reply
    // refutes though one was expected to, and for a hash move that proved to
    // stand alone.
    teach_held = 64, 0, 256, 9.0;
    teach_alone = 48, 0, 256, 9.0;
    // Percent of the from-to memory kept from one search to the next.
    hist_keep = 86, 40, 100, 3.0;

    // ----- The law: bits against a late move -----
    // (The starts are a logistic fit to 3.9 million late moves of our own searches,
    // each looked at to the full depth whatever the rules said.)
    // Bits against any quiet move and any capture, and for each doubling of the
    // number in the list.
    law_quiet = 2700, 0, 8000, 160.0;
    law_noisy = 1850, -2000, 8000, 160.0;
    late_quiet = 360, 0, 1500, 35.0;
    late_noisy = 500, 0, 1800, 45.0;
    // When all moves at this ply were refuted lately, against none; how fast
    // that is forgotten (1/1024 for every move).
    law_refuted = 1520, 0, 6000, 130.0;
    refuted_rate = 128, 16, 512, 12.0;
    // Beside a hash move that takes; for each doubt by which the hash move beat all
    // others alone, up to a limit.
    law_taking = 1150, -500, 4000, 100.0;
    law_alone = 700, -500, 3000, 80.0;
    alone_most = 7168, 1024, 16000, 400.0;
    // Off for a check. On for a quiet that loses something in the exchange, and more if
    // that is so many centipawns; on for a capture that loses.
    law_gives = 1480, 0, 5000, 130.0;
    law_loses = 1370, 0, 5000, 130.0;
    law_loses_more = 3200, 0, 9000, 220.0;
    loses_more = 100, 20, 400, 9.0;
    law_loses_noisy = 2700, 0, 8000, 200.0;
    // The word of the evaluation: for each doubt that it lies below alpha, less by
    // half at a look so deep. After the move that of the child speaks, before it this
    // share (1/128) of that of the node; of either this share for captures. It is heard
    // up to so many doubts, before the move above alpha up to fewer.
    law_word = 2830, 0, 9000, 170.0;
    word_half = 4096, 512, 32000, 400.0;
    word_before = 91, 0, 256, 6.0;
    word_noisy = 40, 0, 256, 5.0;
    word_most = 8192, 1024, 20000, 450.0;
    word_above = 4096, 0, 12000, 300.0;
    // What the hash table says of the position after the move: good for us, or bad,
    // both by the trust in its depth.
    law_good = 5000, 0, 12000, 300.0;
    law_bad = 1500, 0, 7000, 150.0;

    // ----- What a mistake costs, in bits -----
    // Bits that a late move has free. On for each bit that this node was expected to
    // fail high, up to a limit; off for the principal variation and a node once on it.
    price_free = 4000, -2000, 9000, 170.0;
    price_expect = 512, 0, 1536, 30.0;
    price_pv = 2000, 0, 9000, 220.0;
    price_mark = 1900, 0, 6000, 150.0;
    expect_most = 5120, 1024, 12000, 300.0;
    expect_least = 2560, 0, 12000, 300.0;
    // Plies spared for a bit: this much, and this much more for every doubling
    // of the depth.
    rate_base = 360, 0, 1200, 24.0;
    rate_log = 105, 0, 400, 9.0;
    // Bits needed to leave a move out: at no depth, and more for each ply that it
    // would get.
    need_none = 3800, 2000, 20000, 250.0;
    need_ply = 900, -500, 3000, 50.0;
    // More for each doubt that the best move so far falls short of what the evaluation
    // promised, up to a limit: a node that ends far below its value deceives by much.
    need_lapse = 2500, 0, 9000, 170.0;
    lapse_most = 8192, 1024, 20000, 500.0;
    // The most depth that good odds give a late move beyond the plain one, and
    // the least that its first look has.
    law_over = 300, 0, 1024, 60.0;
    look_least = 1024, 512, 2048, 50.0;
    // A position with less depth left than this is quiescence's.
    leaf_from = 512, 256, 1024, 30.0;
    // The first move of an expected cut node: depth off for each doubt that the
    // value lies above beta, up to a limit, from this depth on.
    lead_less = 138, 0, 600, 18.0;
    lead_most = 7168, 1024, 16000, 400.0;
    lead_from = 4608, 2048, 12000, 500.0;
    // Bits by which a child is expected to fail high after a first look beat
    // alpha: a coin that leans a little.
    expect_again = 1024, -4096, 5120, 250.0;

    // ----- Leaving nodes -----
    // Bits that a node off the main line fails high, by what is known before its first
    // move (a logistic fit to 1.1 million nodes of our own searches that no rule
    // left early): any node; share (1/128) of the word of the evaluation for each doubt
    // that the value lies above beta; share (1/1024) of what the node above expected;
    // where the network alone reaches beta or the hash table lifts the value; when all
    // moves at this ply were refuted lately; and the hash table's word above beta, or
    // below it, by the trust in its depth.
    node_base = 1950, -2000, 6000, 130.0;
    node_word = 48, 0, 200, 3.5;
    node_prior = 530, 0, 1200, 30.0;
    node_net = 820, 0, 3000, 80.0;
    node_refuted = 1880, 0, 6000, 130.0;
    node_high = 1500, 0, 6000, 120.0;
    node_low = 3300, 0, 9000, 180.0;
    f_slack = 512, -1024, 1024;
    f_whole = 0, 0, 1;
    f_sharp = 0, 0, 1;
    f_near = 0, 0, 1;
    f_leaf = 0, 0, 400;
    f_swing = 0, 0, 200;
    f_swing_far = 2048, 256, 10000;
    f_swing_board = 0, 0, 1;
    f_solo = 0, 0, 1;
    f_first = 0, 0, 2048;
    f_stake = 0, 0, 200;
    f_attack = 0, 0, 6000;
    f_deeper = 0, 0, 1;
    f_hind = 0, 0, 1;
    f_rivals = 0, 0, 20;
    // Bits at which it is left at once: at no depth, and more for each ply.
    need_leave = 3000, 2000, 14000, 170.0;
    need_leave_ply = 600, -400, 1000, 25.0;
    // Null move: depth taken off, for each ply of it, for the first doubt of
    // lead, for each doubt, at most so much for these.
    null_less = 5000, 2048, 8192, 250.0;
    null_ply = 375, 100, 700, 25.0;
    null_sure = 700, 0, 2048, 90.0;
    null_lead = 260, 0, 1500, 30.0;
    null_most = 3072, 512, 8192, 250.0;
    // Tried from this depth on, where the evaluation lies at most this much for
    // each ply below beta, but for this much.
    null_from = 2560, 1024, 6000, 200.0;
    null_ease = 580, 0, 2000, 50.0;
    null_ask = 0, -2000, 8000, 300.0;
    // Share (1/128) of the way from the depth of the test to the node's own at
    // which the hash table hears of a cut by the null move.
    null_told = 64, 0, 128, 7.0;
    // Not trusted by itself where the side has one piece beside its pawns and
    // at most this many moves that lose nothing: then a move must beat beta
    // too, at this percentage of the depth.
    null_few = 12, 0, 30, 1.0;
    null_look = 75, 20, 100, 5.0;
    // ProbCut: a capture that beats beta by so many doubts in a look so much
    // shallower than the node, from this depth on.
    probcut_from = 4608, 2048, 9000, 400.0;
    probcut_less = 6144, 2048, 9000, 350.0;
    probcut_far = 2600, 700, 8000, 220.0;
    // Without a hash move a node that matters is searched so much shallower,
    // from this depth on.
    blind_less = 1024, 0, 2048, 90.0;
    blind_from = 3584, 1536, 12000, 350.0;

    // ----- What a cut returns -----
    // The share of the lead over beta that is kept: (depth + a) / (depth + a + b).
    keep_ply = 1400, 0, 8000, 180.0;
    keep_half = 1100, 0, 8000, 130.0;

    // ----- The hash move against the others -----
    se_from = 6656, 3000, 11000, 450.0;
    // How many plies less than the node the hash score may have been searched.
    se_known = 4, 1, 8, 0.4;
    // Depth of the test, percent of the depth left.
    se_share = 46, 30, 75, 2.5;
    // Centipawns below the hash score for every 16 plies, more at a node once on
    // a principal variation.
    se_margin = 9, 2, 48, 1.5;
    se_former = 8, 0, 48, 2.5;
    // Extension where the move stands alone: this, and up to so much more, half
    // of it where the others fell short by so many centipawns; on a principal
    // variation the shortfall counts from here on.
    se_alone = 1024, 0, 2048, 80.0;
    se_more = 2150, 0, 4096, 140.0;
    se_half = 24, 2, 300, 4.0;
    se_pv = 100, 0, 400, 14.0;
    // Plies that these extensions may add up to on one path beyond one a move.
    se_most = 10240, 2048, 40000, 1500.0;
    // Taken off when the others hold as well: where the hash score or the
    // expectation says cut, and elsewhere.
    se_others = 2000, 0, 4096, 140.0;
    se_others_low = 1048, 0, 3072, 120.0;

    // ----- Quiescence -----
    // A capture must reach alpha with so many doubts to spare, at this percentage
    // of the victim's value.
    qs_far = 3400, 500, 12000, 250.0;
    qs_victim = 96, 30, 140, 5.0;
    qs_see = -36, -150, 100, 9.0;
    // Captures tried before the rest, except recaptures, are left out.
    qs_moves = 3, 1, 12, 0.6;
    // Evasions tried before the quiet ones are left out, off the main line, and
    // not where the best falls this far (centipawns) below what stood before.
    qs_evasions = 1, 1, 6, 0.3;
    qs_lapse = 46, 0, 400, 6.0;

    // Time: soft limit as a percentage of the per-move budget. It is scaled by
    // tm_share percent less the best move's share of the nodes, and by the
    // root of the distance the expected score covered lately, in thousandths;
    // tm_travel / 1000 brings the average back to one.
    tm_soft = 82, 30, 120, 4.0;
    tm_share = 110, 101, 160, 3.0;
    tm_travel = 740, 150, 1500, 25.0;
    // The clock is planned over the moves that will probably come (`planned` and
    // `portion` in search.rs). These numbers are counts from our own games.
    // A search takes (men + tm_taken_men) / tm_taken_div of its target.
    tm_taken_men = 14, 0, 40, 2.0;
    tm_taken_div = 41, 28, 80, 2.0;
    // Of a thousand men so many are left after a move; and with fewer than
    // tm_end_men it is the last with a chance of 1 / tm_end_div for each missing.
    tm_men_kept = 975, 950, 995, 2.5;
    tm_end_men = 24, 8, 32, 1.5;
    tm_end_div = 440, 150, 2000, 40.0;
    // The plan may ask for so many percent of the usual target: at least, at
    // most, and at most where there is no increment of tm_plan_inc milliseconds.
    tm_plan_least = 70, 40, 100, 3.0;
    tm_plan_most = 150, 100, 250, 6.0;
    tm_plan_bare = 110, 100, 130, 2.0;
    tm_plan_inc = 50, 0, 1000;
    // It looks at most so many moves ahead.
    tm_horizon = 200, 40, 400;
    // With moves to go: percent of what the later moves will leave of their
    // targets that this one may ask for.
    tm_ahead = 50, 0, 100, 5.0;

    // Tests only: the first helper overlooks a stop for this many milliseconds.
    smp_late = 0, 0, 10000;
}

#[cfg(feature = "tune")]
pub fn set(name: &str, value: i32) -> bool {
    match LIST.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
        Some(p) => {
            p.value.store(value.clamp(p.min, p.max), Relaxed);
            true
        }
        None => false,
    }
}

#[cfg(feature = "tune")]
pub fn print_uci_options() {
    for p in LIST {
        println!("option name {} type spin default {} min {} max {}", p.name, p.default, p.min, p.max);
    }
    // For scripts/spsa.py: each tunable constant's final perturbation.
    for p in LIST.iter().filter(|p| p.step > 0.0) {
        println!("info string spsa {} step {}", p.name, p.step);
    }
}
