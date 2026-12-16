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

    // Candidates of the factorial screen (scripts/factorial.py), 2026-12-17.
    // Evaluation and its corrections.
    f_cont_corr = 0, 0, 1;      // correction by the last two moves
    f_corr_grav = 0, 0, 1;      // correction tables: gravity update
    f_threat_corr = 0, 0, 1;    // correction by what cheaper pieces attack, both sides
    // Reductions.
    f_lmr_frac = 0, 0, 1;       // table and history term in 1/1024 ply
    f_lmr_ext = 0, 0, 1;        // a negative reduction extends by one ply
    f_lmr_nott = 0, 0, 1;       // a ply more at cut nodes without a hash move
    f_lmr_eval = 0, 0, 1;       // more the further the evaluation is below alpha
    f_lmr_ttval = 0, 0, 1;      // less at former PV nodes whose hash score beats alpha
    f_threat_lmr = 0, 0, 1;     // the ordering's threat score in reductions and history pruning
    // Pruning before the moves.
    f_rfp_worse = 0, 0, 1;      // reverse futility: smaller margin when the opponent got worse
    f_rfp_deep = 0, 0, 1;       // reverse futility up to depth 12, margin growing faster
    f_rfp_fork = 0, 0, 1;       // reverse futility: a ply more margin with two pieces attacked
    f_nmp_hang = 0, 0, 1;       // no null move when the attacked piece is worth the lead
    f_iir_tt = 0, 0, 1;         // reduce too when the hash entry is far shallower
    f_probcut_imp = 0, 0, 1;    // ProbCut: smaller margin when improving
    f_small_probcut = 0, 0, 1;  // a nearly deep enough hash bound far above beta cuts
    // Pruning of moves.
    f_fut_best = 0, 0, 1;       // futility raises the best score to its estimate
    f_fut_check = 0, 0, 1;      // futility spares direct checks
    f_lmrd_hist = 0, 0, 1;      // pruning depth of quiets moves with their history
    f_see_hist = 0, 0, 1;       // exchange pruning of captures moves with their history
    // Extensions.
    f_se_ttpv = 0, 0, 1;        // singular: wider margin at former PV nodes
    f_se_pv = 0, 0, 1;          // singular: double extension at PV nodes, larger margin
    f_ldse = 0, 0, 1;           // shallow extension of the hash move when behind alpha
    // Histories.
    f_hist_margin = 0, 0, 1;    // bonus of one depth more when beta was beaten clearly
    f_hist_malus = 0, 0, 1;     // later quiets lose less than the first
    f_low_ply = 0, 0, 1;        // a table of its own for the first four plies
    f_evalhist_once = 0, 0, 1;  // evaluation-swing history on the first visit only
    f_hist_age = 0, 0, 1;       // butterfly history shrinks by a quarter between moves
    // Hash table.
    f_ttpv_prop = 0, 0, 1;      // a node that fails low inherits its parent's PV flag
    f_qs_ttpv = 0, 0, 1;        // quiescence keeps the PV flag
    f_tt_cutnode = 0, 0, 1;     // shallow hash cutoffs only where the node type agrees
    // Root and time.
    f_asp_avg = 0, 0, 1;        // aspiration window around a running average
    f_tm_instab = 0, 0, 1;      // more time while the best move keeps changing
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
