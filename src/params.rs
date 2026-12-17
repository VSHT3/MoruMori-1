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
    asp_delta = 9, 6, 40, 1.5;

    // Reverse futility: margin per remaining ply.
    rfp_margin = 67, 30, 150, 6.0;
    // Razoring: margin per remaining ply.
    razor_margin = 275, 100, 500, 20.0;

    // Null move: reduction = base + depth / 3 + min((eval - beta) / eval_div, 3),
    // allowed when static eval >= beta - margin_depth * depth + margin_base.
    nmp_base = 5, 2, 7, 0.5;
    nmp_eval_div = 196, 80, 400, 16.0;
    nmp_margin_base = 146, 0, 400, 20.0;
    nmp_margin_depth = 23, 0, 50, 2.5;

    probcut_margin = 189, 80, 400, 16.0;

    // Futility pruning of quiet moves: base + mult * reduced depth.
    fut_base = 94, 20, 250, 12.0;
    fut_mult = 81, 40, 180, 7.0;
    // History pruning threshold per ply (negated).
    hist_prune = 4165, 1500, 8000, 300.0;
    // Exchange pruning: quiets lose see_quiet * d^2, captures see_noisy * d.
    see_quiet = 22, 8, 60, 2.5;
    see_noisy = 93, 40, 200, 8.0;

    // Singular extensions: margin = depth * se_margin / 16.
    se_margin = 13, 6, 48, 2.0;
    se_double = 14, 0, 60, 3.0;
    se_triple = 110, 30, 300, 12.0;

    // Late move reductions: (base + ln(depth) * ln(moves) / div), in hundredths.
    lmr_quiet_base = 75, 0, 250, 9.0;
    lmr_quiet_div = 252, 150, 400, 12.0;
    lmr_noisy_base = 31, -60, 120, 9.0;
    lmr_noisy_div = 336, 200, 550, 16.0;
    lmr_hist_quiet = 8501, 3000, 16000, 600.0;
    lmr_hist_noisy = 6471, 2500, 14000, 550.0;
    // Weight of each reduction term, in 1/1024 ply.
    lmr_w_improving = 1085, 0, 3072, 128.0;
    lmr_w_cut = 1989, 0, 4096, 160.0;
    lmr_w_pv = 1061, 0, 3072, 128.0;
    lmr_w_ttpv = 1010, 0, 3072, 128.0;
    lmr_w_check = 1023, 0, 3072, 128.0;
    lmr_w_tt_noisy = 963, 0, 3072, 128.0;
    lmr_w_cutoffs = 1016, 0, 3072, 128.0;
    // After a reduced search beats alpha: search deeper / shallower margins.
    lmr_deeper = 41, 10, 120, 5.0;
    lmr_shallower = 8, 0, 40, 2.0;

    // History bonus for a cutoff: min(mult * depth - sub, max).
    hist_mult = 340, 100, 900, 25.0;
    hist_sub = 229, 0, 700, 30.0;
    hist_max = 2421, 1000, 4500, 160.0;

    // Quiet move ordering: bonus for a direct check, and for taking a piece
    // out of reach of a cheaper attacker (malus for moving into one), as
    // piece value * order_threat / 32.
    order_check = 8542, 0, 24000, 800.0;
    order_threat = 942, 0, 2400, 90.0;

    // Quiescence: a capture must reach alpha with this much to spare.
    qs_fut = 146, 30, 450, 12.0;

    // Correction history strength, in 1/256ths, per table.
    corr_pawn = 253, 64, 600, 24.0;
    corr_nonpawn = 266, 64, 600, 24.0;

    // Time: soft limit as a percentage of the per-move budget, and how the
    // budget shrinks as the best move stays the same.
    tm_soft = 82, 30, 120, 4.0;
    tm_stability = 5, 0, 10, 0.5;
    tm_nodes = 148, 80, 220, 7.0;
    // Time: the per-move budget is clock / tm_div + tm_inc percent of the
    // increment; the hard stop is tm_hard tenths of that budget, at most
    // tm_cap percent of the clock; tm_stab_base is the stability factor (in
    // percent) before the best move has repeated.
    tm_div = 22, 12, 40, 1.5;
    tm_inc = 75, 30, 100, 5.0;
    tm_hard = 40, 20, 120, 6.0;
    tm_cap = 60, 30, 85, 4.0;
    tm_stab_base = 130, 100, 260, 8.0;
    // Time by phase and by lead: percent of the budget with 26 or more
    // pieces, with 10 or fewer, and after a score beyond 400.
    tm_full = 100, 60, 220, 8.0;
    tm_few = 100, 40, 180, 8.0;
    tm_decided = 100, 30, 140, 7.0;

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

    // The network's evaluation, in percent, by the number of pieces on the
    // board (the network's own output groups: 2-5, 6-9, ..., 30-32). The
    // margins of the search are in centipawns, and what a centipawn is worth
    // in results differs by phase and from one network to the next, so these
    // are for the tuner to set by playing games. 100 leaves it unchanged.
    eval_mul_0 = 100, 50, 200, 5.0;
    eval_mul_1 = 100, 50, 200, 5.0;
    eval_mul_2 = 100, 50, 200, 5.0;
    eval_mul_3 = 100, 50, 200, 5.0;
    eval_mul_4 = 100, 50, 200, 5.0;
    eval_mul_5 = 100, 50, 200, 5.0;
    eval_mul_6 = 100, 50, 200, 5.0;
    eval_mul_7 = 100, 50, 200, 5.0;

    // The search's centipawn margins (reverse futility, razoring, null
    // move, ProbCut, futility, singular, aspiration), in percent, by the
    // same piece-count groups. 100 leaves them unchanged.
    margin_mul_0 = 100, 50, 200, 5.0;
    margin_mul_1 = 100, 50, 200, 5.0;
    margin_mul_2 = 100, 50, 200, 5.0;
    margin_mul_3 = 100, 50, 200, 5.0;
    margin_mul_4 = 100, 50, 200, 5.0;
    margin_mul_5 = 100, 50, 200, 5.0;
    margin_mul_6 = 100, 50, 200, 5.0;
    margin_mul_7 = 100, 50, 200, 5.0;
}

#[cfg(feature = "tune")]
pub fn set(name: &str, value: i32) -> bool {
    match LIST.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
        Some(p) => {
            p.value.store(value.clamp(p.min, p.max), Relaxed);
            true
        }
        #[cfg(sparse_net)]
        None => crate::nnue::sparse::tune::set(name, value),
        #[cfg(not(sparse_net))]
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
    // A format-3 network's last layer, for the same tuner.
    #[cfg(sparse_net)]
    crate::nnue::sparse::tune::print_uci_options();
}
