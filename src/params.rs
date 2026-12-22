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
    // ... and per square of the depth, in 1/16: a wrong cut costs more the
    // deeper the search it replaces. Never less than `rfp_least`.
    rfp_square = 0, -8, 200, 8.0;
    rfp_least = 0, 0, 60, 4.0;
    // The margin stops growing here: a lead this large holds at any depth.
    rfp_flat = 2000, 120, 2000, 20.0;
    // Reverse futility also at nodes that once were on a principal variation.
    rfp_pv = 1, 0, 1;
    // Reverse futility also when the hash move is quiet.
    rfp_quiet = 0, 0, 1;
    rfp_max = 16, 4, 30, 0.8;
    // More margin for a doubtful evaluation (per 64 cp of correction), and per
    // ply when a piece of ours hangs; percent of the lead that is returned.
    rfp_doubt = 32, 0, 192, 12.0;
    rfp_hang = 20, 0, 100, 5.0;
    rfp_keep = 50, 0, 100, 6.0;
    // Razoring: margin per remaining ply.
    razor_margin = 275, 100, 500, 20.0;

    // Null move: reduction = base + depth / 3 + min((eval - beta) / eval_div, 3),
    // allowed when static eval >= beta - margin_depth * depth + margin_base.
    nmp_base = 5, 2, 7, 0.5;
    nmp_eval_div = 196, 80, 400, 16.0;
    nmp_margin_base = 146, 0, 400, 20.0;
    nmp_margin_depth = 23, 0, 50, 2.5;

    // Null move also at expected all-nodes (0: only at expected cut nodes).
    nmp_all = 1, 0, 1;
    probcut_margin = 189, 80, 400, 16.0;
    probcut_improving = 40, 0, 150, 8.0;
    // Every so many centipawns quiescence lies above the bound, the search
    // that confirms it is a ply shallower.
    probcut_step = 200, 60, 600, 25.0;
    probcut_keep = 60, 0, 100, 7.0;
    // A hash score this far above beta from almost this depth cuts.
    tt_probcut = 300, 120, 2000, 25.0;
    // Hash cutoffs: a fail high needs a search one ply deeper than this one.
    tt_strict = 0, 0, 1;
    // An expected cut node whose hash entry, from almost this depth, says the
    // score stays below beta is treated as an all-node (0: never).
    tt_recast = 0, 0, 8;
    // A PV node stores each new best move at once.
    tt_raise = 0, 0, 1;
    // Hash moves from searches this much shallower do not count at cut nodes.
    iir_gap = 4, 2, 99, 0.6;
    // A node reached by a reduced move that hurt the mover by more than this
    // is searched a ply shallower (0: no adjustment in either direction).
    hindsight = 120, 0, 400, 14.0;

    // Futility pruning of quiet moves: base + mult * reduced depth.
    fut_base = 94, 20, 250, 12.0;
    fut_mult = 81, 40, 180, 7.0;
    fut_max = 30, 4, 30, 0.8;
    // The margin stops growing here.
    fut_flat = 2000, 150, 2000, 20.0;
    // A node whose quiet moves are skipped scores at least their estimate.
    fut_best = 0, 0, 1;
    fut_doubt = 32, 0, 192, 12.0;
    // Futility pruning of captures, on top of the captured piece.
    capt_fut_base = 200, 50, 500, 20.0;
    capt_fut_mult = 150, 50, 400, 14.0;
    // Late move pruning: quiets tried before the rest are skipped,
    // (base + depth^2) * mul / 100, half of it when not improving.
    lmp_base = 3, 0, 12, 0.7;
    lmp_mul = 100, 40, 250, 8.0;
    // ... and never more than this many, however deep.
    lmp_top = 400, 20, 400, 6.0;
    // History pruning threshold per ply (negated).
    hist_prune = 4165, 1500, 8000, 300.0;
    // How strongly history moves the depth the pruning rules see, in 1/1024 ply
    // per 1024 of history.
    prune_hist = 60, 0, 200, 9.0;
    // Exchange pruning: quiets lose see_quiet * d^2, captures see_noisy * d.
    see_quiet = 22, 8, 60, 2.5;
    see_deep = 3000, 60, 3000, 15.0;
    see_noisy = 93, 40, 200, 8.0;
    see_noisy_hist = 8, 0, 48, 2.5;

    // Singular extensions: margin = depth * se_margin / 16.
    se_margin = 13, 6, 48, 2.0;
    se_double = 14, -20, 60, 3.0;
    se_triple = 110, 0, 300, 12.0;
    se_depth = 7, 4, 10, 0.5;
    // Captures too are extended by three plies at PV nodes.
    se_pv_noisy = 0, 0, 1;
    // Double extensions allowed on one path, and plies taken off a hash move
    // that proved to be one of several good ones.
    se_cap = 8, 2, 30, 1.5;
    se_back = 2, 0, 4, 0.4;
    // How much shallower than the node its hash move's search may be.
    se_tt_gap = 3, 1, 6, 0.4;
    // Wider at nodes that once were on a principal variation; how much further
    // short the others must fall for a double extension at a PV node; how much
    // less where the evaluation is doubtful.
    se_ttpv = 8, 0, 32, 2.0;
    se_pv = 110, 0, 300, 15.0;
    se_doubt = 24, 0, 128, 8.0;
    // At shallow cut nodes the hash move is extended when the evaluation is
    // this far below alpha (2000: never).
    lone_margin = 2000, 0, 2000;
    // Multi-cut on the singular search's score: percent of its lead over beta
    // that is returned.
    mc_keep = 50, 0, 100, 7.0;
    // How far the other moves fell short in the singular search reduces them:
    // one ply per `gap_ply` centipawns past `gap_free`, `gap_max`/1024 at most.
    gap_free = 20, 0, 100, 6.0;
    gap_ply = 160, 40, 400, 20.0;
    gap_max = 1024, 0, 3072, 128.0;

    // Late move reductions: (base + ln(depth) * ln(moves) / div), in hundredths.
    lmr_quiet_base = 75, 0, 400, 9.0;
    lmr_quiet_div = 252, 150, 900, 12.0;
    lmr_noisy_base = 31, -60, 300, 9.0;
    lmr_noisy_div = 336, 200, 1100, 16.0;
    lmr_hist_quiet = 8501, 3000, 16000, 600.0;
    lmr_hist_noisy = 6471, 2500, 14000, 550.0;
    // Taken off every reduction: keeps the tree's size while terms are added.
    lmr_shift = 900, -400, 2500, 70.0;
    // Weight of each reduction term, in 1/1024 ply. `trend`, `doubt` and
    // `behind` are in 1/16 per centipawn.
    lmr_w_improving = 1085, 0, 3072, 128.0;
    lmr_w_cut = 1989, 0, 4096, 160.0;
    lmr_w_pv = 1061, 0, 3072, 128.0;
    lmr_w_ttpv = 1010, 0, 3072, 128.0;
    lmr_w_check = 1023, 0, 3072, 128.0;
    lmr_w_tt_noisy = 963, 0, 3072, 128.0;
    lmr_w_cutoffs = 1016, 0, 3072, 128.0;
    lmr_w_trend = 32, 0, 160, 9.0;
    lmr_w_cut_nott = 400, 0, 2048, 100.0;
    lmr_w_all = 200, -512, 1024, 70.0;
    lmr_w_ttpv_high = 300, 0, 1536, 80.0;
    lmr_w_ttpv_deep = 300, 0, 1536, 80.0;
    lmr_w_doubt = 128, 0, 640, 32.0;
    lmr_w_stray = 100, 0, 512, 32.0;
    lmr_w_raised = 200, 0, 1024, 60.0;
    lmr_w_behind = 32, 0, 160, 9.0;
    // From this depth the first move of a cut node without a hash move is
    // searched a ply shallower.
    first_guess = 99, 4, 99;
    // Plies a reduction below zero may add, and plies every reduced search at a
    // PV node gets back.
    lmr_extend = 0, 0, 2, 0.4;
    lmr_pv_deeper = 0, 0, 2, 0.4;
    // After a reduced search beats alpha: search deeper / shallower margins.
    lmr_deeper = 41, 10, 120, 5.0;
    lmr_shallower = 8, 0, 40, 2.0;

    // History bonus for a cutoff: min(mult * depth - sub, max).
    hist_mult = 340, 100, 900, 25.0;
    hist_sub = 229, 0, 700, 30.0;
    hist_max = 2421, 1000, 4500, 160.0;
    // Percent of it that the quiets tried before the cutoff lose.
    hist_malus = 100, 30, 250, 8.0;
    // The later a quiet was tried before the cutoff, the less it loses.
    malus_fade = 4, 0, 24, 1.5;
    // History from the evaluation swing over a quiet move: per centipawn, cap.
    swing_mult = 8, 0, 32, 1.5;
    swing_max = 1200, 200, 4000, 120.0;
    // Share of the bonus, in 1/128: for the pawn-structure and continuation
    // tables, for the move six plies back, for a hash cutoff, and for a move
    // searched again after its reduced search beat alpha.
    pawn_update = 128, 32, 256, 12.0;
    cont_update = 128, 32, 256, 12.0;
    six_update = 64, 0, 192, 12.0;
    tt_cut_credit = 48, 0, 192, 12.0;
    post_lmr = 64, 0, 192, 12.0;
    // The move before a fail low earns more when the score fell this short.
    prior_short = 100, 20, 300, 14.0;
    // Butterfly history kept from one search to the next, in 1/128.
    hist_keep = 96, 0, 128, 7.0;
    // Weights of the tables in a quiet move's history, in 1/128.
    hw_main = 128, 32, 320, 12.0;
    hw_pawn = 80, 0, 256, 12.0;
    hw_one = 128, 32, 320, 12.0;
    hw_two = 128, 32, 320, 12.0;
    hw_four = 96, 0, 256, 12.0;
    hw_six = 48, 0, 256, 12.0;
    // The first plies' own history, ordering only, at the root; less below.
    low_weight = 256, 0, 1024, 40.0;

    // Quiet move ordering: bonus for a direct check, and for taking a piece
    // out of reach of a cheaper attacker (malus for moving into one), as
    // piece value * order_threat / 32.
    order_check = 8542, 0, 24000, 800.0;
    order_threat = 942, 0, 2400, 90.0;

    // Quiescence: a capture must reach alpha with this much to spare, counting
    // `qs_victim` percent of the captured piece; it may lose `qs_see`; after
    // `qs_moves` captures only those that take back; and percent of the lead
    // over beta that a stand pat and a capture return.
    qs_fut = 146, 30, 450, 12.0;
    qs_victim = 85, 0, 130, 6.0;
    qs_see = 20, -50, 200, 9.0;
    qs_moves = 3, 1, 8, 0.5;
    qs_stop = 0, 0, 1;
    qs_stand_keep = 60, 0, 100, 7.0;
    qs_high_keep = 60, 0, 100, 7.0;

    // Correction history strength, in 1/256ths, per table. They share the
    // work, so together they should stay near 3 * 256.
    corr_pawn = 200, 0, 600, 20.0;
    corr_nonpawn = 200, 0, 600, 20.0;
    corr_minor = 110, 0, 600, 20.0;
    corr_cont = 110, 0, 600, 20.0;
    // How fast each table moves to the error just seen: 1/4096 of the way per
    // ply of depth, at most `corr_rate_max`/256. With all tables reading the
    // same error, five times that share is corrected at once, so it should
    // stay well below a fifth. An error counts up to `corr_clip` centipawns,
    // a table holds up to `corr_cap`.
    corr_rate = 16, 4, 160, 6.0;
    corr_rate_max = 16, 4, 90, 4.0;
    corr_clip = 128, 40, 400, 16.0;
    corr_cap = 32, 12, 120, 5.0;
    // How much the evaluation grows with each pawn's worth of material above
    // 40 and shrinks below, in 1/4096.
    material_scale = 0, 0, 60, 4.0;
    // The evaluation would fade to nothing after this many half-moves without
    // progress.
    fade_plies = 240, 120, 1000, 30.0;

    // Time: soft limit as a percentage of the per-move budget, and how the
    // budget shrinks as the best move stays the same.
    tm_soft = 82, 30, 120, 4.0;
    tm_stability = 5, 0, 10, 0.5;
    tm_nodes = 148, 80, 220, 7.0;

    // Experimental switch (0 = off, 1 = on), to be settled by matches.
    // More than one thread: play the move the threads vote for.
    f_smp_vote = 0, 0, 1;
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
