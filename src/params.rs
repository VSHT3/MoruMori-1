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
    // Two units: depth counts 1/1024 of a ply, odds count 1/1024 of a natural
    // logarithm. Search.rs says what the terms mean.

    // ----- The root -----
    // Half of the first window, and by how much of itself (1/128) it grows
    // after a miss; wider by the square of the score over asp_score.
    asp_delta = 9, 2, 40, 3.0;
    asp_grow = 80, 16, 256, 25.0;
    asp_score = 16000, 3000, 100000;
    // What a draw costs the side that is better at the root: this share
    // (1/128) of the root score, up to a limit.
    draw_share = 14, 0, 128;
    draw_most = 14, 0, 60;

    // ----- The estimate -----
    corr_pawn = 192, 0, 600;
    corr_nonpawn = 275, 0, 600;
    corr_minor = 86, 0, 400;
    corr_moves = 190, 0, 400;
    corr_moves4 = 94, 0, 400;
    corr_sum_gain = 46, 8, 160;
    corr_sum_rate = 64, 8, 128;
    corr_limit = 48, 12, 127;
    corr_clip = 114, 32, 512;
    corr_bits = 16, 12, 16;
    men_share = 143, 0, 512;
    worth_seventh = 885, 400, 1300;
    fade = 513, 0, 2048;

    // ----- The odds of a move -----
    // Weight of each table in the odds of a quiet move, 128 for as it stands.
    odds_main = 128, 0, 512, 30.0;
    odds_pawn = 128, 0, 512, 30.0;
    odds_one = 128, 0, 512, 30.0;
    odds_two = 110, 0, 512, 30.0;
    odds_four = 95, 0, 512, 30.0;
    odds_capt = 128, 0, 512, 35.0;
    // Facts about it: a check; an attack on something dearer; a piece worth a
    // rook taken out of reach of something cheaper, or put into it.
    odds_check = 1350, 0, 3000, 300.0;
    odds_attack = 750, -300, 2500, 300.0;
    odds_stake = 560, 0, 4000, 300.0;
    // What a capture takes, for a rook.
    odds_victim = 800, 0, 5000, 350.0;
    // The threat that earlier moves have shown: a quiet move that takes the man away,
    // one that does something else about it, and one that does nothing.
    odds_goes = 400, -500, 4000, 250.0;
    odds_cures = 270, -500, 4000, 200.0;
    odds_ignores = 170, -500, 3000, 150.0;
    // Taking back what has just taken something.
    odds_retake = 800, -500, 3000, 350.0;
    // A loss in the exchange speaks against a move.
    odds_loss = 1100, -500, 4000, 350.0;
    odds_loss_much = 1300, 0, 5000, 600.0;
    odds_loss_noisy = 900, -2000, 6000, 450.0;
    // Leaving something of ours hanging; and going straight back.
    odds_hanging = 2000, -300, 6000, 400.0;
    odds_back = 1100, -500, 4000, 250.0;
    // For each unit of odds a capture may lose so much and still go before the quiets.
    order_loss = 60, -60, 300, 25.0;
    // The evaluation after it against alpha, for each pawn.
    odds_after = 950, 0, 3000, 220.0;
    // What the table knows of the position after it.
    odds_kid_good = 1000, 0, 4000, 500.0;
    odds_kid_bad = 1100, 0, 4000, 300.0;

    // ----- What a result teaches -----
    // The part of a surprise that one ply of depth teaches each table (1/4096),
    // and the most. The odds that a move cuts before the tables speak, where a
    // cut is expected and where not.
    learn_ply = 185, 10, 600, 35.0;
    learn_most = 1700, 200, 6000, 330.0;
    // Louder by this (1/128) for each pawn that the move won above beta.
    learn_gain = 65, -64, 1024, 40.0;
    learn_cut = -1000, -6000, 2000, 450.0;
    learn_all = -2600, -8000, 2000, 700.0;

    // ----- The law: odds into depth -----
    // Plies for each unit.
    law_slope = 950, 100, 2500, 70.0;
    // How loud the odds of a quiet move are here (128: as they are), and the logarithm
    // of its place: where a cut is expected, and where not.
    loud_cut = 95, -32, 300, 18.0;
    loud_all = 150, -32, 300, 22.0;
    place_cut = 150, -60, 400, 24.0;
    place_all = 80, -60, 400, 24.0;
    // What a check may win beyond its odds.
    worth_check = 800, -500, 6000, 300.0;
    // What the node adds to each of its late moves.
    node_base = 300, -2000, 4000, 300.0;
    // ... for each logarithm of its depth ...
    node_deep = 420, -500, 3000, 120.0;
    node_cut = 2000, 0, 5000, 420.0;
    node_worse = 500, -1000, 3000, 320.0;
    node_mark = 700, -1000, 5000, 420.0;
    node_pv = 1500, -1000, 6000, 500.0;
    // If the parent looks deeper should this node not cut; if this is that look.
    node_first = -100, -3000, 3000, 350.0;
    node_second = 100, -3000, 3000, 350.0;
    node_doubt = 400, -500, 2000, 200.0;
    node_check = 500, -1000, 3000, 450.0;
    // Without a move from the table.
    node_blind = -200, -1000, 3000, 250.0;
    node_noisy = -700, -4000, 3000, 400.0;
    node_tt_noisy = 700, -1000, 3000, 350.0;
    // The first move where a cut is expected is spared this for each pawn that the
    // evaluation stands above beta.
    first_lead = 0, -500, 1500, 100.0;
    // The most depth the law may add.
    law_more = 300, 0, 3000, 250.0;
    // A second look: a ply more where the first was better by so much, a ply
    // less where it was hardly better.
    again_more = 45, 5, 200, 13.0;
    again_less = 12, -20, 80, 6.0;

    // ----- The price: which moves are not looked at -----
    // The odds against a move that are too many at the last ply, and for each
    // ply more.
    out_base = 780, -1000, 5000, 280.0;
    out_ply = 470, 50, 1500, 75.0;
    // How much the evaluation below alpha speaks against it, for each pawn.
    out_behind = 1200, 0, 4000, 220.0;
    // ... and above it for the move.
    out_ahead = 800, 0, 3000, 250.0;
    out_worse = 750, -500, 3000, 220.0;
    out_doubt = 300, -800, 2000, 180.0;
    // On the main line, and for captures, this much more is allowed.
    out_pv = 300, -1000, 8000, 400.0;
    out_noisy = 600, -2000, 8000, 500.0;

    // ----- A node given up early -----
    // The lead over beta that ends it: for each ply and its square (1/16).
    lead_ply = 30, 5, 150, 7.0;
    lead_square = 34, 0, 120, 7.0;
    lead_better = 80, -60, 200, 18.0;
    lead_doubt = 80, -150, 500, 45.0;
    lead_keep = 52, 0, 100, 17.0;
    // A pass: plies taken off, by the depth and by the lead.
    pass_base = 5000, 2048, 9000, 450.0;
    pass_depth = 385, 100, 700, 45.0;
    pass_lead = 190, 60, 800, 40.0;
    pass_most = 3000, 0, 8192, 600.0;
    pass_near = 100, -100, 500, 40.0;
    pass_near_ply = 28, -20, 90, 6.0;
    nmp_few = 12, 0, 30;
    nmp_look = 75, 20, 100;
    // No move from the table where one is expected.
    blind_from = 4, 2, 12, 0.9;
    blind_less = 1024, 0, 3000, 300.0;

    // ----- The table's move against the others -----
    lone_depth = 7, 3, 12, 0.9;
    lone_known = 4, 1, 8, 0.9;
    lone_share = 45, 25, 75, 6.0;
    lone_margin = 10, 1, 60, 2.5;
    lone_mark = 8, -15, 60, 5.0;
    lone_two = 18, 0, 150, 11.0;
    lone_three = 130, 0, 600, 32.0;
    lone_pv = 110, 0, 400, 36.0;
    lone_most = 10, 2, 40, 4.0;
    lone_not = 1650, 0, 4096, 430.0;
    lone_not_low = 1000, 0, 4096, 380.0;
    lone_many = 50, 0, 100, 18.0;

    // ----- Scores -----
    // One above beta is drawn towards it, with this weight (1/128) against one a ply.
    beta_weight = 139, 0, 1024, 40.0;
    // A score that only quiescence stands behind moves the estimate so far (1/128).
    eval_shallow = 62, -64, 192, 22.0;

    // ----- Quiescence -----
    qs_spare = 185, 30, 450, 32.0;
    qs_loss = 48, -100, 150, 26.0;
    // One quiet check on the path, once the captures are used up.
    qs_check = 0, 0, 1;
    qs_moves = 3, 1, 12, 1.2;
    qs_keep = 58, 0, 100, 17.0;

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
