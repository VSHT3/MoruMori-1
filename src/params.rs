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
    // Aspiration window half-width at the start of an iteration.
    asp_delta = 11, 6, 40, 1.5;

    // Reverse futility: margin per remaining ply.
    rfp_margin = 71, 30, 150, 6.0;
    // Razoring: margin per remaining ply.
    razor_margin = 261, 100, 500, 20.0;

    // Null move: reduction = base + depth / 3 + min((eval - beta) / eval_div, 3),
    // allowed when static eval >= beta - margin_depth * depth + margin_base.
    nmp_base = 5, 2, 7, 0.5;
    nmp_eval_div = 198, 80, 400, 16.0;
    nmp_margin_base = 153, 0, 400, 20.0;
    nmp_margin_depth = 22, 0, 50, 2.5;

    probcut_margin = 192, 80, 400, 16.0;

    // Futility pruning of quiet moves: base + mult * reduced depth.
    fut_base = 96, 20, 250, 12.0;
    fut_mult = 85, 40, 180, 7.0;
    // Late move pruning: quiets tried before the rest are skipped,
    // (base + depth^2) * mul / 100, half of it when not improving.
    lmp_base = 3, 0, 12, 0.7;
    lmp_mul = 100, 40, 250, 8.0;
    // History pruning threshold per ply (negated).
    hist_prune = 4179, 1500, 8000, 300.0;
    // Exchange pruning: quiets lose see_quiet * d^2, captures see_noisy * d.
    see_quiet = 24, 8, 60, 2.5;
    see_noisy = 96, 40, 200, 8.0;

    // Singular extensions: margin = depth * se_margin / 16.
    se_margin = 15, 6, 48, 2.0;
    se_double = 16, 0, 60, 3.0;
    se_triple = 109, 30, 300, 12.0;

    // Late move reductions: (base + ln(depth) * ln(moves) / div), in hundredths.
    lmr_quiet_base = 80, 0, 250, 9.0;
    lmr_quiet_div = 242, 150, 400, 12.0;
    lmr_noisy_base = 28, -60, 120, 9.0;
    lmr_noisy_div = 335, 200, 550, 16.0;
    lmr_hist_quiet = 8518, 3000, 16000, 600.0;
    lmr_hist_noisy = 6398, 2500, 14000, 550.0;
    // Weight of each reduction term, in 1/1024 ply.
    lmr_w_improving = 1024, 0, 3072, 128.0;
    lmr_w_cut = 2048, 0, 4096, 160.0;
    lmr_w_pv = 1024, 0, 3072, 128.0;
    lmr_w_ttpv = 1024, 0, 3072, 128.0;
    lmr_w_check = 1024, 0, 3072, 128.0;
    lmr_w_tt_noisy = 1024, 0, 3072, 128.0;
    lmr_w_cutoffs = 1024, 0, 3072, 128.0;
    // After a reduced search beats alpha: search deeper / shallower margins.
    lmr_deeper = 42, 10, 120, 5.0;
    lmr_shallower = 8, 0, 40, 2.0;

    // History bonus for a cutoff: min(mult * depth - sub, max).
    hist_mult = 321, 100, 900, 25.0;
    hist_sub = 239, 0, 700, 30.0;
    hist_max = 2347, 1000, 4500, 160.0;
    // Percent of it that the quiets tried before the cutoff lose.
    hist_malus = 100, 30, 250, 8.0;

    // Quiet move ordering: bonus for a direct check, and for taking a piece
    // out of reach of a cheaper attacker (malus for moving into one), as
    // piece value * order_threat / 32.
    order_check = 8192, 0, 24000, 800.0;
    order_threat = 900, 0, 2400, 90.0;

    // Quiescence: a capture must reach alpha with this much to spare.
    qs_fut = 136, 30, 450, 12.0;

    // Correction history strength, in 1/256ths, per table.
    corr_pawn = 246, 64, 600, 24.0;
    corr_nonpawn = 258, 64, 600, 24.0;

    // Time: soft limit as a percentage of the per-move budget, and how the
    // budget shrinks as the best move stays the same.
    tm_soft = 79, 30, 120, 4.0;
    tm_stability = 5, 0, 10, 0.5;
    tm_nodes = 146, 80, 220, 7.0;
    // The per-move budget is time / tm_div + tm_inc percent of the increment;
    // a move never takes more than tm_hard tenths of that budget.
    tm_div = 22, 12, 40, 1.0;
    tm_inc = 75, 30, 110, 4.0;
    tm_hard = 40, 15, 90, 3.0;
    // With a fixed number of moves to the next time control: that number
    // counts as this percentage of itself, so below 100 the early moves of a
    // period get more and the last ones less.
    tm_mtg = 100, 40, 120, 5.0;

    // Strength of the minor-piece and major-piece correction histories, in
    // 1/256ths.
    corr_piece = 200, 64, 600, 24.0;

    // Experimental switches (0 = off, 1 = on), to be settled by matches.
    f_halfmove = 0, 0, 1;
    f_threat_hist = 0, 0, 1;
    f_pawn_hist = 0, 0, 1;
    f_qs_see = 0, 0, 1;
    f_capt_fut = 0, 0, 1;
    f_piece_corr = 0, 0, 1;
    // Fail-high damping: pull scores above beta towards beta.
    f_fh_damp = 0, 0, 1;
    // Null move only at expected cut nodes.
    f_nmp_cut = 0, 0, 1;
    // No reverse futility pruning at nodes that were once on a PV.
    f_rfp_ttpv = 0, 0, 1;
    // Quiescence stores exact bounds at PV nodes.
    f_qs_exact = 0, 0, 1;
    // Time: more time when the root score falls (iteration and search).
    f_tm_fall = 0, 0, 1;
    // More than one thread: play the move the threads vote for.
    f_smp_vote = 0, 0, 1;
    // Hindsight: a node reached through a deep reduction searches one ply
    // more unless the move into it looks bad for the mover; one reached
    // through a reduction after a move that worsened the mover's position
    // searches one ply less.
    f_hindsight = 0, 0, 1;
    // A reduced search that beat alpha and was searched again teaches the
    // continuation histories whether the move held at full depth.
    f_post_lmr = 0, 0, 1;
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
