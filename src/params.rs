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

    // Second wave.
    f_optimism = 0, 0, 1;       // the side ahead at the root sees material on the board as worth more
    f_hist_exact = 0, 0, 1;     // a new best move below beta at a PV node teaches the histories too
    f_prior_capt = 0, 0, 1;     // a capture after which every reply fails low gains history
    f_no_killer = 0, 0, 1;      // order without the killer move
    f_hist_init = 0, 0, 1;      // continuation history starts below zero
    f_lmr_root = 0, 0, 1;       // a ply less reduction at the root
    f_lmr_all = 0, 0, 1;        // half a ply more at expected all-nodes
    f_qs_fut_see = 0, 0, 1;     // quiescence: below alpha only captures that win material
    f_qs_fork = 0, 0, 1;        // quiescence: standing pat with two pieces attacked is worth less
    f_rfp_ttq = 0, 0, 1;        // no reverse futility when the hash move is quiet
    f_recap_ext = 0, 0, 1;      // PV: extend a recapturing hash move
    f_root_nodes = 0, 0, 1;     // root quiets ordered by the nodes they took before
    f_corr_lmr = 0, 0, 1;       // reduce a little less where the evaluation needed correcting
    f_volatile = 0, 0, 1;       // half a ply less after a move that swung the evaluation
    f_tempo_hist = 0, 0, 1;     // evaluation-swing history measured from the usual tempo swing
    f_refute_lmr = 0, 0, 1; // after a reply that takes another piece of ours, later moves must deal with it
    f_refute_order = 0, 0, 1; // ... and moves of that piece come first
    f_null_threat = 0, 0, 1; // the null move's refutation names the threatened piece too
    f_ttcut_hist = 0, 0, 1; // a hash cutoff rewards its quiet move
    f_ttcut_prior = 0, 0, 1; // a hash cutoff blames the early quiet move that allowed it
    f_cut_prior = 0, 0, 1; // a first-move cutoff blames the early quiet move that allowed it
    f_draw_jitter = 0, 0, 1; // draws score -1, 0 or 1
    f_fut_hist = 0, 0, 1; // futility counts the history of the move
    f_fut_skip = 0, 0, 1; // futility skips the move, not all later quiets
    f_counter = 0, 0, 1; // the last refutation of the opponent's move is tried after the killer
    f_killer_keep = 0, 0, 1; // killers survive from one node to its neighbours
    f_fl_damp = 0, 0, 1; // scores far below alpha are pulled towards it
    f_rfp_verify = 0, 0, 1; // reverse futility two to five plies deeper when quiescence confirms it
    f_razor_deep = 0, 0, 1; // razoring at every depth with a margin growing with its square
    f_small_probfail = 0, 0, 1; // a stored score far below alpha from almost this depth is believed
    f_qs_ttquiet = 0, 0, 1; // quiescence tries a quiet hash move that failed high
    f_qs_checks = 0, 0, 1; // quiescence tries up to three safe quiet checks at its first ply
    f_lmp_pv = 0, 0, 1; // more quiets tried on the principal variation
    f_iir_pv2 = 0, 0, 1; // no hash move at a deep PV node: two plies less
    f_nmp_improve = 0, 0, 1; // null move reduces more when improving
    f_se_mc_ret = 0, 0, 1; // multi-cut returns a score between its bound and beta
    f_tt_failed = 0, 0, 1; // the hash move failed at an expected cut node: reduce the rest less
    f_capt_victim = 0, 0, 1; // captures of valuable pieces are reduced less
    f_check_ext = 0, 0, 1; // safe checks are extended near the horizon
    f_pawn7_ext = 0, 0, 1; // safe pawn moves to the seventh rank are extended
    f_corr_margin = 0, 0, 1; // margins grow with the size of the correction
    f_improving_tt = 0, 0, 1; // improving is judged by the hash-sharpened evaluation
    f_malus_first = 0, 0, 1; // a failed hash move is penalised twice
    f_one_reply = 0, 0, 1; // the only legal evasion is extended
    f_tm_early = 0, 0, 1; // more time in the first forty plies, less later
    f_tm_complex = 0, 0, 1; // more time when the search disagrees with the evaluation
    f_corr_raw = 0, 0, 1; // corrections learn the error of the raw evaluation
    f_lmr_one_more = 0, 0, 1; // the second move is never reduced
    f_hist_stat = 0, 0, 1; // histories are rewarded with the surprise, not the depth alone
    f_rfp_fit = 0, 0, 1; // reverse futility with the margins the probes ask for, the same at every depth
    f_quiet_gate = 0, 0, 1; // one fitted rule instead of the four that prune quiets
    f_fit_loses = 0, 0, 1; // quiets that lose material are reduced a ply more than the rest
    f_fit_hit = 0, 0, 1; // with a piece attacked: saving it is reduced less, anything else more
    f_fit_back = 0, 0, 1; // moves straight back and into pawn attacks more, recaptures less
    f_fit_sib = 0, 0, 1; // more once a move has landed far from the static evaluation
    rfp_fit_base = 100, 0, 300;
    gate_shift = 0, -4096, 4096;
    gate_tilt = 0, -1000, 1000;
    gate_deep = 0, 0, 200; // percent of the way back to as many nodes as the old rules, mostly from depth 6 up
    gate_num = 100, 0, 300;
    gate_gap_pct = 100, 0, 300;
    gate_hist = 437, 0, 2000;
    gate_hist_neg = 139, -500, 2000;
    gate_see = 2927, 0, 20000;
    gate_pv = 0, -4000, 4000;
    gate_cut = 0, -4000, 4000;
    gate_imp = 0, -4000, 4000;
    gate_check = -80, -4000, 4000;
    f_gate_hit = 0, 0, 1; // the gate knows which pieces stand attacked
    rfp_floor = 0, 0, 200;
    qs_see_thr = 0, -200, 200;
    qs_caps = 64, 1, 64;
    lmr_min_depth = 2, 1, 6;
    tt_keep = 4, 0, 20;
    rfp_ret = 50, 0, 100;
    danger_pct = 100, 0, 300;
    cut_hm = 90, 20, 100;

    // Literals of search.rs, now in reach of a tuner.
    rfp_depth = 8, 4, 14;
    razor_depth = 3, 1, 8;
    nmp_slope = 340, 150, 600;          // depth * nmp_slope / 1020 (a third)
    nmp_eval_cap = 3, 0, 8;
    nmp_verify = 14, 8, 30;
    probcut_depth = 5, 3, 9;
    probcut_red = 4, 2, 6;
    iir_depth = 4, 2, 9;
    lmp_base = 3, 0, 12;
    lmp_mul = 100, 40, 250;
    hist_prune_depth = 4, 1, 10;
    fut_depth = 8, 3, 14;
    see_quiet_depth = 8, 3, 14;
    see_noisy_depth = 8, 3, 14;
    se_depth = 8, 5, 12;
    se_tt_depth = 3, 1, 6;
    se_frac = 512, 300, 800;            // (depth - 1) * se_frac / 1024
    se_neg_beta = 2, 0, 4;
    se_neg_cut = 2, 0, 4;
    cutoffs_min = 3, 0, 8;
    evhist_mul = 8, 0, 20;
    evhist_max = 1200, 200, 4000;
    asp_div = 16000, 4000, 60000;
    asp_red = 3, 0, 6;
    corr_rate = 16, 4, 64;
    corr_cap = 32, 4, 120;
    corr_clip = 128, 8, 1000; // the largest error one result may teach
    prior_depth = 6, 2, 14;
    prior_moves = 10, 2, 30;
    prior_pct = 100, 0, 300;
    qs_evasions = 2, 1, 6;
    malus_pct = 100, 30, 250;
    capt_bonus_pct = 100, 30, 250;
    capt_malus_pct = 100, 30, 250;
    hist_w_main = 16, 0, 48;
    hist_w_one = 16, 0, 48;
    hist_w_two = 16, 0, 48;
    hist_w_four = 16, 0, 48;
    mvv_mul = 16, 4, 48;
    good_see_div = 64, 16, 250;
    tm_div = 22, 12, 40;
    tm_inc = 75, 30, 110;
    tm_hard = 40, 15, 90;               // tenths of the budget
    tm_cap = 60, 20, 80;
    // Scale of the evaluation by pieces left (2-5, 6-9, ... 30-32), in 1/1024.
    ev_scale0 = 1024, 500, 2000;
    ev_scale1 = 1024, 500, 2000;
    ev_scale2 = 1024, 500, 2000;
    ev_scale3 = 1024, 500, 2000;
    ev_scale4 = 1024, 500, 2000;
    ev_scale5 = 1024, 500, 2000;
    ev_scale6 = 1024, 500, 2000;
    ev_scale7 = 1024, 500, 2000;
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
