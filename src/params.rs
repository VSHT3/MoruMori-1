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
    // ----- The window at the root -----
    // Aspiration half-width at the start of an iteration.
    asp_delta = 9, 3, 40, 1.2;

    // ----- What a move's history says -----
    // Weight of each table in a quiet move's history, in 1/128ths.
    hist_w_main = 111, 32, 256, 10.0;
    hist_w_pawn = 76, 0, 256, 10.0;
    hist_w_one = 130, 32, 256, 10.0;
    hist_w_two = 126, 32, 256, 10.0;
    hist_w_four = 114, 0, 256, 10.0;
    // Added to these weights where the history sets the depth of a late move,
    // and where it helps decide whether the move is searched at all.
    red_w_main = 0, -128, 128, 14.0;
    red_w_pawn = 0, -128, 128, 14.0;
    red_w_one = 0, -128, 128, 14.0;
    red_w_two = 0, -128, 128, 14.0;
    red_w_four = 0, -128, 128, 14.0;
    out_w_main = 0, -128, 128, 14.0;
    out_w_pawn = 0, -128, 128, 14.0;
    out_w_one = 0, -128, 128, 14.0;
    out_w_two = 0, -128, 128, 14.0;
    out_w_four = 0, -128, 128, 14.0;
    // The first plies of the tree have a table of their own (ordering only).
    hist_w_low = 128, 0, 512, 20.0;
    // Learning from a cutoff: min(mult * depth - sub, max), for the quiet
    // that cut, for the quiets tried before it, and for captures.
    hist_mult = 419, 100, 900, 25.0;
    hist_sub = 229, -200, 700, 30.0;
    hist_max = 2348, 1000, 5000, 160.0;
    malus_mult = 433, 100, 900, 25.0;
    malus_sub = 200, -200, 700, 30.0;
    malus_max = 2230, 800, 5000, 160.0;
    capt_mult = 342, 100, 900, 25.0;
    capt_sub = 229, -200, 700, 30.0;
    capt_max = 2421, 800, 5000, 160.0;
    // Share (1/128) of a lesson the continuation and pawn histories take.
    cont_rate = 121, 12, 128, 7.0;
    pawn_rate = 128, 12, 128, 7.0;
    // Percent of a cutoff's lesson a cut from the hash table gives the from-to
    // history, and costs the early quiet move that led into it.
    hash_main = 0, 0, 100, 5.0;
    hash_blame = 0, 0, 100, 5.0;
    // Plies of depth added to a cutoff's lesson when the evaluation stood at
    // or below alpha.
    hist_surprise = 1, 0, 4, 0.4;
    // Past the caps above each further ply of depth from the eighth adds this.
    learn_deep = 67, 0, 400, 20.0;
    // Percent of the from-to history kept from one search to the next.
    hist_keep = 91, 40, 100, 3.0;
    // A cutoff from the hash table teaches this percentage of a searched one.
    hist_hash = 40, 0, 120, 6.0;
    // The swing of the evaluation at which a quiet move earns by itself.
    hist_swing = 8, 0, 24, 1.0;

    // A quiet move that no reply answers, where one was expected to, earns
    // this much for each place it stood back in its list, from the given
    // place on and up to a limit.
    upset_step = 101, 0, 400, 15.0;
    upset_max = 1800, 0, 8000, 200.0;
    upset_from = 3, 1, 20, 1.0;

    // A lesson as large as the surprise: this share (1/128) of it follows how
    // wrong the tables together were about the move. A sum of err_mid is an
    // even chance, err_temp says how fast the chance grows with the sum, and
    // err_gain (1/128) is the size of the lesson after a complete surprise.
    err_share = 0, 0, 128, 10.0;
    err_mid = 20000, 0, 48000, 2000.0;
    err_temp = 12000, 4000, 40000, 1500.0;
    err_gain = 180, 64, 512, 16.0;
    // Quiets beside the cutoff: one that passed its reduced look and failed the
    // full one takes this share (1/64) of a penalty as praise; at a node that
    // was expected to fail and did, each one tried pays this share (1/1024).
    near_praise = 0, 0, 256, 14.0;
    vain_blame = 0, 0, 256, 8.0;

    // ----- Order of moves -----
    // Bonus for a direct check, and for taking a piece out of reach of a
    // cheaper attacker (malus for moving into one), piece value * w / 32.
    order_check = 9295, 0, 24000, 800.0;
    order_threat = 971, 0, 2400, 90.0;
    // Bonus for attacking a dearer piece from a square no cheaper one attacks.
    order_attack = 2883, 0, 16000, 600.0;
    // Captures: victim value * w / 16 beside the capture history; exchanges
    // may lose this share of the score (1/1024) and still count as good.
    order_victim = 252, 100, 600, 22.0;
    order_good = 16, 0, 60, 2.5;

    // ----- Static evaluation -----
    // Weight of each correction table, in 1/256ths.
    corr_pawn = 228, 0, 600, 24.0;
    corr_nonpawn = 262, 0, 600, 24.0;
    corr_minor = 50, 0, 400, 20.0;
    corr_moves = 170, 0, 400, 20.0;
    corr_moves4 = 80, 0, 400, 20.0;
    // One result moves a table by (depth + 1) * gain / 16, at most rate, in
    // 1/256ths of the error left. No entry passes limit centipawns, and it
    // leaks in proportion to each step.
    corr_sum_gain = 56, 8, 160, 5.0;
    // The corrections add up, so they are a loop: its gain is
    // (corr_pawn + 2 corr_nonpawn + corr_minor + corr_moves + corr_moves4)
    // * corr_sum_rate / 65536, and must stay at or below 1.25, or an update
    // overshoots the error it answers (scripts/put_params.py holds it).
    corr_sum_rate = 64, 8, 128, 5.0;
    // The tables say more the longer the search thinks: their weight grows by
    // this share (1/256) with each iteration past the sixteenth.
    corr_late = 0, -8, 8, 2.0;
    corr_limit = 49, 12, 127, 4.0;
    // Slots a side of each table, as a power of two.
    corr_bits = 16, 12, 16;
    // Fifty-move counter: the evaluation loses w / 2048 of itself by move fifty.
    fade = 513, 0, 2048, 90.0;

    // ----- Effort: how much less than a full ply-by-ply search a move gets -----
    // Everything here is in 1/1024 ply. Base: (base + ln(depth) * ln(moves) / div),
    // in hundredths.
    eff_quiet_base = 52, -120, 250, 9.0;
    eff_quiet_div = 251, 150, 400, 12.0;
    eff_noisy_base = -22, -150, 120, 9.0;
    eff_noisy_div = 336, 200, 550, 16.0;
    // Facts about the node. Positive terms take depth away.
    eff_cut = 2056, 0, 4096, 130.0;
    eff_cut_blind = 483, 0, 3072, 110.0;
    eff_all = 0, -1024, 2048, 100.0;
    eff_in_check = 426, -1000, 2048, 100.0;
    eff_pv = 994, 0, 6000, 160.0;
    eff_ttpv = 826, 0, 5000, 140.0;
    eff_ttpv_score = 376, -500, 4000, 100.0;
    eff_ttpv_depth = 327, -500, 4000, 100.0;
    eff_worse = 1202, 0, 3072, 110.0;
    // A node that fails low takes the mark of its parent once more moves than
    // this were tried.
    mark_spread = 0, 0, 8;
    // Trend of the evaluation over two plies, per 128 centipawns.
    eff_trend = 187, -300, 1500, 70.0;
    // Size of the correction, per 32 centipawns.
    eff_doubt = 235, -500, 2000, 90.0;
    // How far the evaluation lies below alpha, per 256 centipawns.
    eff_behind = 169, -500, 1500, 80.0;
    // Facts about the move: its history (divisor), a hash move that is a
    // capture, the killer, a direct check, danger and its relief.
    eff_hist_quiet = 11154, 3000, 20000, 600.0;
    // Late quiets, for each ply of depth beyond the eighth.
    eff_deep = 0, -400, 400, 25.0;
    eff_hist_noisy = 6478, 2500, 14000, 550.0;
    eff_tt_noisy = 905, 0, 3072, 110.0;
    eff_killer = 490, -500, 3072, 110.0;
    eff_check = 1020, 0, 3072, 110.0;
    // (per 64 centipawns at stake); and for a capture that it takes back.
    eff_danger = 42, -100, 400, 20.0;
    eff_attack = 267, -500, 2048, 90.0;
    eff_recapture = 600, -500, 2500, 100.0;
    // Facts seen once it is made: cutoffs below (per cutoff past the first),
    // the evaluation after it against alpha (per 128 centipawns), and what
    // the hash table knows of the position it leads to.
    eff_cutoffs = 320, 0, 900, 40.0;
    eff_after = 477, -300, 1500, 70.0;
    eff_child_good = 983, -500, 3072, 110.0;
    eff_child_bad = 781, -500, 3072, 110.0;
    // How far the others fell short when the hash move was tested alone, per
    // 128 centipawns, and moves that already raised alpha.
    eff_gap = 262, -300, 2000, 80.0;
    // Taken off for the moves beside a hash move that proved to be alone.
    eff_alone = -1, -1024, 2048, 100.0;
    eff_raised = 295, -500, 2048, 90.0;
    // Most depth a move may gain over the plain one. Nothing limits the sum
    // along a line: from 1024 a child can be searched deeper than its parent.
    eff_over = 177, 0, 512, 100.0;
    // The first move at an expected cut node off the principal variation, from
    // depth 5 on: taken off its depth, in 1/1024 ply, always; when the hash
    // result is at most two plies short; in check; and for each 128 centipawns
    // the evaluation lies above beta. (Three times as many nodes lie under
    // these moves as under all first looks at late ones, and only the test of
    // the hash move could change their depth.)
    lead_base = 0, -512, 2048, 60.0;
    lead_near = 0, -1024, 2048, 90.0;
    lead_check = 0, -1024, 2048, 120.0;
    lead_high = 0, -1024, 2048, 90.0;
    // Quiets after this many moves are spared no more for what is known of
    // themselves than the most spared before.
    eff_last = 16, 6, 255, 1.5;
    // Given back for each move past the twelfth.
    eff_many = 0, 0, 24, 2.0;
    // Every late move, for each iteration past the sixteenth.
    eff_late = 0, -200, 200, 12.0;
    // Share (1/128) of the effort spared that late moves get back at a node of
    // the principal variation, and at one that once was.
    eff_pv_share = 43, 0, 128, 8.0;
    eff_ttpv_share = 31, 0, 128, 8.0;
    // Added to the first look at a PV node after all limits: to every move,
    // and to the second to fifth once more.
    eff_pv_first = 34, 0, 512, 40.0;
    eff_pv_after = 516, 0, 1024, 60.0;
    // A move with this much to lose and no reduced search still loses a ply.
    eff_first = 3400, 1500, 6000, 200.0;
    // After a reduced search beats alpha: margins for a ply more or less, the
    // first growing by again_slope / 16 centipawns with each ply left.
    again_deeper = 42, 5, 150, 6.0;
    again_slope = 32, 0, 128, 6.0;
    again_shallower = 8, 0, 60, 3.0;
    // Effort spared from which a move that did not hurt gets a ply back, and
    // the loss of evaluation from which one loses another.
    again_back = 2880, 1024, 8000, 300.0;
    again_drop = 122, 20, 500, 25.0;

    // ----- Leaving moves out -----
    // The pruning rules act up to this many plies of effort from the leaves.
    prune_depth = 60, 5, 60, 1.0;
    // Share of the node's facts (1/1024) in the effort used for pruning.
    prune_node = 502, 0, 1200, 60.0;
    // How much the variation marks count there on top, against the move: at
    // prune_node they do not count, above it they leave more out.
    prune_mark = 444, -500, 2000, 60.0;
    // For this question only: the share (1/128) of its history that counts in
    // the effort of a quiet move, and what the move is spared beyond that.
    prune_hist = 128, 0, 512, 16.0;
    prune_quiet = 0, -2048, 2048, 100.0;
    // Percent of the late moves a marked node tries.
    lmp_mark = 100, 40, 150, 5.0;
    // Quiets whose evaluation plus base + mult per ply of effort stays below alpha.
    fut_base = 83, 0, 250, 12.0;
    fut_mult = 73, 15, 200, 6.0;
    // ... and this much more, per 16 iterations past the sixteenth.
    fut_late = 0, -120, 120, 8.0;
    fut_doubt = 40, 0, 512, 24.0;
    // Captures: the same with the victim added.
    cfut_base = 251, 0, 600, 24.0;
    cfut_mult = 200, 30, 500, 18.0;
    // Late moves: (base + depth^2) * mul / 100, less when not improving.
    lmp_base = 3, 0, 12, 0.7;
    lmp_mul = 136, 40, 250, 8.0;
    lmp_worse = 51, 25, 100, 4.0;
    // History below -(w per ply of effort + spare).
    hist_prune = 4456, 500, 10000, 350.0;
    hist_spare = 4840, -12000, 20000, 700.0;
    // Histories fill up as the search thinks: the bar falls by this much with
    // each iteration past the sixteenth.
    hist_late = 0, -500, 500, 70.0;
    // Exchanges: quiets may lose w * effort^2, captures w * depth.
    see_quiet = 19, 3, 60, 2.2;
    see_noisy = 94, 15, 220, 8.0;
    see_hist = 16, 0, 64, 3.0;

    // ----- The hash move against the others -----
    se_depth = 5, 3, 10, 0.5;
    // Depth of the test, percent of the depth left.
    se_share = 47, 30, 75, 2.5;
    se_margin = 11, 2, 48, 1.5;
    se_former = 8, 0, 48, 2.5;
    // Added to both for every 16 iterations past the sixteenth: the longer the
    // search, the seldomer the hash move proves to be alone.
    se_late = 0, -24, 48, 2.5;
    // Extension: one ply, and up to two more as the gap grows to these.
    se_second = 35, 0, 120, 5.0;
    se_third = 148, 0, 600, 12.0;
    // The gap a PV node asks before the second ply, and what doubt takes off it.
    se_pv = 110, 0, 400, 16.0;
    se_doubt = 32, 0, 256, 12.0;
    // Longer extensions allowed on one path.
    se_most = 10, 4, 40, 2.0;
    // ... and this many more for every 16 iterations past the fifteenth.
    se_path = 0, 0, 48, 3.0;
    // Taken off when the others hold as well.
    se_neg_beta = 1985, 0, 4096, 150.0;
    se_neg_cut = 2073, 0, 4096, 150.0;
    se_neg_alpha = 1048, 0, 3072, 120.0;
    // Share of the measured lead over beta several cutting moves return.
    se_multi = 54, 0, 100, 6.0;

    // ----- Leaving nodes early -----
    // Evaluation above beta by mult * depth + curve * depth^2 / 16.
    rfp_margin = 45, 8, 150, 5.0;
    rfp_curve = 13, 0, 80, 4.0;
    // Centipawns a ply added for every 16 iterations past the sixteenth.
    rfp_late = 0, -40, 80, 5.0;
    rfp_better = 59, 0, 150, 7.0;
    rfp_swing = 20, 0, 100, 5.0;
    rfp_doubt = 40, 0, 512, 24.0;
    rfp_quiet = 20, 0, 120, 6.0;
    rfp_keep = 58, 0, 100, 6.0;
    razor_margin = 231, 30, 600, 20.0;
    razor_curve = 60, 0, 300, 12.0;
    // Null move: base + depth * slope + lead / div plies, in 1/1024 ply.
    nmp_base = 5094, 2048, 8192, 250.0;
    nmp_slope = 335, 100, 700, 25.0;
    // The same for each iteration past the sixteenth.
    nmp_late = 0, -250, 250, 25.0;
    nmp_eval_div = 192, 80, 500, 16.0;
    nmp_margin_base = 136, 0, 400, 20.0;
    nmp_margin_depth = 23, 0, 60, 2.5;
    // ProbCut: a capture that beats beta by this much at reduced depth.
    probcut_depth = 4, 1, 8, 0.5;
    probcut_margin = 172, 40, 400, 14.0;
    probcut_better = 30, 0, 150, 8.0;
    // A nearly deep enough hash score this far above beta is believed.
    hash_far = 271, 60, 900, 25.0;

    // ----- The principal variation -----
    // Effort (1/1024 ply) added to the full-window search of a move there; all
    // four from our own counts of where the next iteration leaves the line
    // (EXPERIMENTS.md, "The lines that decide"). For a late move that takes
    // over below the root: from 1024 it gets back the ply that a narrow win
    // costs it, and is judged as deep as the move it replaces.
    line_taken = 0, -1024, 2048, 100.0;
    // In a position that was not on the line of the last iteration.
    line_young = 0, -1024, 1024, 60.0;
    // Taken off where the hash move stood alone and was extended.
    line_alone = 0, -1024, 1024, 60.0;
    // Taken off per 64 centipawns, four times at most, between the hash score
    // and the static evaluation.
    line_far = 0, -256, 256, 16.0;

    // ----- Quiescence -----
    // A capture must reach alpha with this much to spare.
    qs_fut = 154, 30, 450, 12.0;
    qs_victim = 100, 30, 140, 5.0;
    qs_see = 0, -150, 100, 9.0;
    // Captures tried before the rest, except recaptures, are left out.
    qs_moves = 3, 1, 12, 0.6;
    // Percent of a stand-pat lead over beta that is kept.
    qs_keep = 75, 0, 100, 6.0;

    // ----- Facts the decisions above did not ask for -----
    // At 0 each of these does nothing. They are tuned together, by games:
    // most say too little alone to be seen in a match. The facts are counted
    // from their middles (search.rs), so that a weight tilts a decision and
    // hardly moves it on the whole. A step changes 1 to 3% of most decisions.
    // Share (1/128) of its evaluation a node takes from one ply before, and
    // from two.
    path_one = 0, -64, 96, 16.0;
    path_two = 0, -64, 96, 16.0;
    // Effort spared, in 1/1024 ply: by the swing of the evaluation over the
    // last move (per 128 centipawns), by the men on the board, the plies from
    // the root and the place of the move that led here (per 8).
    eff_swing = 0, -2000, 2000, 140.0;
    eff_men = 0, -480, 640, 80.0;
    eff_ply = 0, -1000, 1000, 100.0;
    eff_place = 0, -1500, 1500, 150.0;
    // ... by how far the best move so far lies below alpha (per 128
    // centipawns), and at the root by how long the best move has stood.
    eff_short = 0, -2000, 2000, 140.0;
    eff_settled = 0, -1500, 1500, 70.0;
    // Late moves tried, by the trend of the evaluation; the futility of quiets
    // by the trend and by the men on the board.
    lmp_trend = 0, -100, 100, 6.0;
    fut_trend = 0, -300, 300, 30.0;
    fut_men = 0, -140, 200, 20.0;
    // What an exchange may lose, by how far the evaluation is below alpha.
    see_behind = 0, -128, 256, 20.0;
    // Reverse futility: trend, men on the board, place of the last move, and
    // pieces under attack by cheaper ones.
    rfp_trend = 0, -200, 200, 20.0;
    rfp_men = 0, -150, 150, 30.0;
    rfp_place = 0, -160, 160, 16.0;
    rfp_hung = 0, -150, 200, 20.0;
    // Null move: trend and doubt for trying it, men for its depth.
    nmp_trend = 0, -200, 200, 20.0;
    nmp_doubt = 0, -200, 256, 16.0;
    nmp_men = 0, -900, 900, 90.0;
    probcut_doubt = 0, -200, 256, 16.0;
    // The singular margin, in 1/16: by the depth of the hash score beyond this
    // node's, and by its lead over beta (per 32 centipawns). And what the hash
    // move loses by how far the others came above the bar.
    se_trust = 0, -100, 100, 14.0;
    se_lead = 0, -200, 200, 30.0;
    se_over = 0, -2000, 2000, 200.0;
    // Quiescence: what a capture may count on, by doubt and men on the board.
    qs_doubt = 0, -300, 400, 30.0;
    qs_men = 0, -120, 120, 10.0;

    // Time: soft limit as a percentage of the per-move budget. It is scaled by
    // tm_share percent less the best move's share of the nodes, and by the
    // root of the distance the expected score covered lately, in thousandths;
    // tm_travel / 1000 brings the average back to one.
    tm_soft = 82, 30, 120, 4.0;
    tm_share = 110, 101, 160, 3.0;
    tm_travel = 740, 150, 1500, 25.0;

    // Tests only: the first helper overlooks a stop for this many milliseconds.
    smp_late = 0, 0, 10000;
    f_killer = 1, 0, 1;
    // An expected cut node without a hash move is searched a ply shallower.
    f_blind_ply = 1, 0, 1;
    // Quiescence never drops a recapture for futility.
    f_qs_recapture = 0, 0, 1;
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
