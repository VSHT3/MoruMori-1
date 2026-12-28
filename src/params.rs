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
            #[allow(dead_code)]
            #[inline(always)]
            pub fn $name() -> i32 {
                $default
            }
            #[cfg(feature = "tune")]
            #[allow(dead_code)]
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
    asp_delta = 7, 3, 40, 1.2;
    // Wider by the square of the score over this, and by this share (1/128) of
    // itself after every miss.
    asp_score = 16000, 3000, 100000, 1500.0;
    asp_grow = 76, 16, 256, 7.0;
    // What a draw costs the side that is better at the root, and gives the
    // other: this share (1/128) of the root score, up to a limit.
    draw_share = 14, 0, 128, 3.0;
    draw_most = 14, 0, 60, 2.5;
    // The plan: how many moves of the last main line count, and the first
    // iteration that writes it.
    plan_moves = 4, 0, 16, 0.7;
    plan_from = 8, 1, 24, 1.0;

    // ----- What a move's history says -----
    // Weight of each table in a quiet move's history, in 1/128ths.
    hist_w_main = 88, 32, 256, 10.0;
    hist_w_pawn = 80, 0, 256, 10.0;
    hist_w_one = 136, 32, 256, 10.0;
    hist_w_two = 129, 32, 256, 10.0;
    hist_w_four = 99, 0, 256, 10.0;
    // The first plies of the tree have a table of their own (ordering only).
    hist_w_low = 142, 0, 512, 20.0;
    // Learning from a cutoff: min(mult * depth - sub, max), for the quiet
    // that cut, for the quiets tried before it, and for captures.
    hist_mult = 358, 100, 900, 25.0;
    hist_sub = 197, -200, 700, 30.0;
    hist_max = 2803, 1000, 5000, 160.0;
    malus_mult = 433, 100, 900, 25.0;
    malus_sub = 143, -200, 700, 30.0;
    malus_max = 2125, 800, 5000, 160.0;
    // Share (1/128) of it for a quiet that took more nodes than the move that
    // cut, and for one that took fewer.
    malus_dear = 211, 32, 512, 14.0;
    malus_cheap = 124, 0, 256, 7.0;
    capt_mult = 342, 100, 900, 25.0;
    capt_sub = 196, -200, 700, 30.0;
    capt_max = 2421, 800, 5000, 160.0;
    // Share (1/128) of a lesson the continuation and pawn histories take.
    cont_rate = 112, 12, 128, 7.0;
    pawn_rate = 128, 12, 128, 7.0;
    // Percent of a cutoff's lesson that a cut from the hash table costs the early
    // quiet move that led into it.
    hash_blame = 0, 0, 100, 5.0;
    // Plies of depth added to a cutoff's lesson when the evaluation stood at
    // or below alpha.
    hist_surprise = 2, 0, 4, 0.4;
    // Past the caps above each further ply of depth from the eighth adds this.
    learn_deep = 67, 0, 400, 20.0;
    // Percent of the from-to history kept from one search to the next.
    hist_keep = 88, 40, 100, 3.0;
    // The swing of the evaluation at which a quiet move earns by itself.
    hist_swing = 10, 0, 24, 1.0;
    swing_most = 1192, 200, 5000, 110.0;

    // A quiet move that no reply answers, where one was expected to, earns
    // this much for each place it stood back in its list, from the given
    // place on and up to a limit.
    upset_step = 101, 0, 400, 15.0;
    upset_max = 1882, 0, 8000, 200.0;
    upset_from = 4, 1, 20, 1.0;

    // ----- Order of moves -----
    // Bonus for a direct check, and for taking a piece out of reach of a
    // cheaper attacker (malus for moving into one), piece value * w / 32.
    order_check = 9004, 0, 24000, 800.0;
    order_threat = 971, 0, 2400, 90.0;
    // Bonus for attacking a dearer piece from a square no cheaper one attacks.
    order_attack = 2819, 0, 16000, 600.0;
    // Share (1/128) of that for a piece that the reply to an earlier move took.
    order_hit = 133, 0, 512, 14.0;
    // Captures: victim value * w / 16 beside the capture history; exchanges
    // may lose this share of the score (1/1024) and still count as good.
    order_victim = 252, 100, 600, 22.0;
    order_good = 21, 0, 60, 2.5;

    // ----- Static evaluation -----
    // How far (1/128) a hash score that only quiescence stands behind moves
    // the estimate.
    eval_shallow = 66, 0, 128, 7.0;
    // Weight of each correction table, in 1/256ths.
    corr_pawn = 188, 0, 600, 24.0;
    corr_nonpawn = 252, 0, 600, 24.0;
    corr_minor = 75, 0, 400, 20.0;
    corr_moves = 171, 0, 400, 20.0;
    corr_moves4 = 96, 0, 400, 20.0;
    // One result moves a table by (depth + 1) * gain / 16, at most rate, in
    // 1/256ths of the error left. No entry passes limit centipawns, and it
    // leaks in proportion to each step.
    corr_sum_gain = 46, 8, 160, 5.0;
    // The corrections add up, so they are a loop: its gain is
    // (corr_pawn + 2 corr_nonpawn + corr_minor + corr_moves + corr_moves4)
    // * corr_sum_rate / 65536, and must stay at or below 1.25, or an update
    // overshoots the error it answers (scripts/put_params.py holds it).
    corr_sum_rate = 64, 8, 128, 5.0;
    corr_limit = 44, 12, 127, 4.0;
    // An error counts up to this many centipawns.
    corr_clip = 106, 32, 512, 10.0;
    // Slots a side of each table, as a power of two.
    corr_bits = 16, 12, 16;
    // What the network's score is worth by the men on the board (search.rs), and
    // with a pawn of either side a step from promotion, in 1/1024.
    men_share = 125, 0, 512, 16.0;
    worth_seventh = 871, 400, 1300, 20.0;
    // Fifty-move counter: the evaluation loses w / 2048 of itself by move fifty.
    fade = 513, 0, 2048, 90.0;

    // ----- Effort: how much less than a full ply-by-ply search a move gets -----
    // Everything here is in 1/1024 ply. Base: (base + ln(depth) * ln(moves) / div),
    // in hundredths.
    eff_quiet_base = 31, -120, 250, 9.0;
    eff_quiet_div = 259, 150, 400, 12.0;
    eff_noisy_base = -10, -150, 120, 9.0;
    eff_noisy_div = 330, 200, 550, 16.0;
    // Facts about the node. Positive terms take depth away.
    eff_cut = 2261, 0, 4096, 130.0;
    eff_cut_blind = 483, 0, 3072, 110.0;
    eff_all = -261, -1024, 2048, 100.0;
    eff_in_check = 382, -1000, 2048, 100.0;
    eff_pv = 994, 0, 6000, 160.0;
    eff_ttpv = 833, 0, 5000, 140.0;
    eff_ttpv_score = 462, -500, 4000, 100.0;
    eff_ttpv_depth = 227, -500, 4000, 100.0;
    eff_worse = 1404, 0, 3072, 110.0;
    // A node that fails low takes the mark of its parent once more moves than
    // this were tried.
    mark_spread = 0, 0, 8;
    // Size of the correction, per 32 centipawns.
    eff_doubt = 485, -500, 2000, 90.0;
    // How far the evaluation lies below alpha, per 256 centipawns.
    eff_behind = 186, -500, 1500, 80.0;
    // Facts about the move: its history (divisor), a hash move that is a
    // capture, a direct check, danger and its relief.
    eff_hist_quiet = 10859, 3000, 20000, 600.0;
    eff_hist_noisy = 6478, 2500, 14000, 550.0;
    eff_tt_noisy = 905, 0, 3072, 110.0;
    eff_check = 1020, 0, 3072, 110.0;
    // (per 64 centipawns at stake); and for a capture that it takes back.
    eff_danger = 23, -100, 400, 20.0;
    eff_attack = 414, -500, 2048, 90.0;
    eff_recapture = 658, -500, 2500, 100.0;
    // A free road to promotion, a line without a capture or pawn move since
    // the root, and a move of the plan.
    eff_road = 845, -500, 3072, 200.0;
    eff_idle = 593, -500, 2048, 130.0;
    eff_plan = 438, -500, 2048, 90.0;
    // Facts seen once it is made: cutoffs below (per cutoff past the first),
    // the evaluation after it against alpha (per 128 centipawns), and what
    // the hash table knows of the position it leads to.
    eff_cutoffs = 364, 0, 900, 40.0;
    eff_after = 676, -300, 1500, 70.0;
    eff_child_good = 978, -500, 3072, 110.0;
    eff_child_bad = 771, -500, 3072, 110.0;
    // A quiet that does nothing about the threat a failed null move showed,
    // and what passing must have cost for the reply to be one.
    eff_threat = 512, -500, 2048, 90.0;
    threat_loss = 100, 0, 400, 14.0;
    // A quiet that never cut after either of the last two moves; the second
    // step of a plan whose first was spared at least so much; a quiet move
    // straight back.
    eff_unseen = 425, -500, 2048, 90.0;
    eff_steps = 632, -500, 2048, 110.0;
    steps_late = 1950, 0, 6000, 180.0;
    eff_back = 924, -500, 3072, 150.0;
    // Among the first replies to the move we are about to play.
    eff_refute = 1059, -500, 3072, 180.0;
    refute_moves = 8, 1, 40, 1.2;
    // How far the others fell short when the hash move was tested alone, per
    // 128 centipawns, and moves that already raised alpha.
    eff_gap = 262, -300, 2000, 80.0;
    // Taken off for the moves beside a hash move that proved to be alone.
    eff_alone = -1, -1024, 2048, 100.0;
    eff_raised = 295, -500, 2048, 90.0;
    // Most depth a move may gain over the plain one. Nothing limits the sum
    // along a line: from 1024 a child can be searched deeper than its parent.
    // Whole plies are rounded, so this is a switch: nothing below 512, a ply
    // from there on. (Above 985 it would be two on the principal variation.)
    eff_over = 434, 0, 960, 100.0;
    // Given back for each move past the twelfth.
    eff_many = 0, 0, 24, 2.0;
    // Share (1/128) of the effort spared that late moves get back at a node of
    // the principal variation, and at one that once was.
    eff_pv_share = 43, 0, 128, 8.0;
    eff_ttpv_share = 31, 0, 128, 8.0;
    // Added to the first look at a PV node after all limits: to every move,
    // and to the second to fifth once more.
    eff_pv_first = 138, 0, 512, 40.0;
    eff_pv_after = 516, 0, 1024, 60.0;
    // A move with this much to lose and no reduced search still loses a ply.
    eff_first = 3328, 1500, 6000, 200.0;
    // The first move of an expected cut node, from this depth on, loses this
    // much for each 128 centipawns the evaluation lies above beta.
    lead_depth = 5, 2, 14, 0.6;
    lead_high = 286, 0, 1024, 40.0;
    // After a reduced search beats alpha: margins for a ply more or less.
    again_deeper = 45, 5, 150, 6.0;
    again_shallower = 22, 0, 60, 3.0;
    // Also a ply less where the evaluation after the move had stood this far
    // above alpha; and quiescence is not believed about a quiet move that
    // beats alpha by no more than again_leaf.
    again_expected = 31, -100, 400, 12.0;
    again_leaf = 17, 0, 150, 3.5;
    // Effort spared from which a move that did not hurt gets a ply back, and
    // the loss of evaluation from which one loses another.
    again_back = 2901, 1024, 8000, 300.0;
    again_drop = 110, 20, 500, 25.0;

    // ----- Leaving moves out -----
    // The pruning rules act up to this many plies of effort from the leaves.
    prune_depth = 60, 5, 60, 1.0;
    // Share of the node's facts (1/1024) in the effort used for pruning.
    prune_node = 495, 0, 1200, 60.0;
    // How much the variation marks count there on top, against the move: at
    // prune_node they do not count, above it they leave more out.
    prune_mark = 444, -500, 2000, 60.0;
    // Percent of the late moves a marked node tries.
    lmp_mark = 100, 40, 150, 5.0;
    // Quiets whose evaluation plus base + mult per ply of effort stays below alpha.
    fut_base = 81, 0, 250, 12.0;
    fut_mult = 65, 15, 200, 6.0;
    fut_doubt = 99, 0, 512, 24.0;
    // Captures: the same with the victim added.
    cfut_base = 251, 0, 600, 24.0;
    cfut_mult = 200, 30, 500, 18.0;
    // Late moves: (base + depth^2) * mul / 100, less when not improving.
    lmp_base = 6, 0, 12, 0.7;
    lmp_mul = 142, 40, 250, 8.0;
    lmp_worse = 47, 25, 100, 4.0;
    // Of these again so many (1/128). It does what lmp_mul does: tune one.
    lmp_few = 96, 32, 256, 5.0;
    // Up to this multiple (1/128) of the count a quiet with a good history is
    // tried; and the first moves of a main-line node always are.
    lmp_praised = 247, 128, 1024, 20.0;
    lmp_rivals = 4, 1, 12, 0.6;
    // Where the best move so far falls short of the evaluation: as many quiets
    // again for each so many centipawns, at most so many times, and the history
    // a quiet is excused for each centipawn.
    promise_unit = 26, 5, 200, 2.5;
    promise_most = 8, 0, 40, 0.8;
    promise_spare = 243, 0, 1000, 20.0;
    // History below -(w per ply of effort + spare).
    hist_prune = 4860, 500, 10000, 350.0;
    hist_spare = 5930, 0, 20000, 700.0;
    // Exchanges: quiets may lose w * effort^2, captures w * depth.
    see_quiet = 15, 3, 60, 2.2;
    // More for a quiet move of a piece that something cheaper attacks.
    see_hung = 214, 0, 800, 25.0;
    see_noisy = 85, 15, 220, 8.0;
    see_hist = 16, 0, 64, 3.0;

    // ----- The hash move against the others -----
    se_depth = 7, 3, 10, 0.5;
    // How many plies less than the node the hash score may have been searched.
    se_known = 4, 1, 8, 0.4;
    // Depth of the test, percent of the depth left.
    se_share = 45, 30, 75, 2.5;
    se_margin = 9, 2, 48, 1.5;
    se_former = 8, 0, 48, 2.5;
    // Extension: one ply, and up to two more as the gap grows to these.
    se_second = 22, 0, 120, 5.0;
    se_third = 148, 0, 600, 12.0;
    // The gap a PV node asks before the second ply, and what doubt takes off it.
    se_pv = 110, 0, 400, 16.0;
    se_doubt = 71, 0, 256, 12.0;
    // Longer extensions allowed on one path.
    se_most = 10, 4, 40, 2.0;
    // Taken off when the others hold as well.
    se_neg_beta = 1985, 0, 4096, 150.0;
    se_neg_cut = 2073, 0, 4096, 150.0;
    se_neg_alpha = 1048, 0, 3072, 120.0;
    // Share of the measured lead over beta several cutting moves return.
    se_multi = 60, 0, 100, 6.0;

    // Without a hash move a node that matters is searched a ply shallower from
    // this depth on.
    blind_from = 4, 2, 12, 0.4;
    // A cutoff's score is drawn towards beta, with this weight (1/128) against
    // one a ply for the score.
    beta_weight = 123, 0, 1024, 14.0;

    // ----- Leaving nodes early -----
    // Evaluation above beta by mult * depth + curve * depth^2 / 16.
    rfp_margin = 42, 8, 150, 5.0;
    rfp_curve = 41, 0, 80, 4.0;
    rfp_better = 78, 0, 150, 7.0;
    rfp_swing = 31, 0, 100, 5.0;
    rfp_doubt = 74, 0, 512, 24.0;
    rfp_quiet = 26, 0, 120, 6.0;
    rfp_keep = 56, 0, 100, 6.0;
    // Null move: base + depth * slope + lead / div plies, in 1/1024 ply.
    nmp_base = 5094, 2048, 8192, 250.0;
    nmp_slope = 369, 100, 700, 25.0;
    nmp_eval_div = 183, 80, 500, 16.0;
    // Most that the lead may add.
    nmp_most = 3072, 512, 8192, 250.0;
    nmp_margin_base = 104, 0, 400, 20.0;
    nmp_margin_depth = 30, 0, 60, 2.5;
    // Share (1/128) of the way from the depth of the test to the node's own at
    // which the hash table hears of a cut by the null move.
    null_told = 64, 0, 128, 7.0;
    // A node at beta or above with nothing hanging: a ply less from this depth.
    calm_depth = 6, 2, 16, 0.5;
    calm_lead = 13, -100, 300, 4.0;
    // Not trusted by itself where the side has one piece beside its pawns and
    // at most this many moves that lose nothing: then a move must beat beta
    // too, at this percentage of the depth.
    nmp_few = 12, 0, 30, 1.0;
    nmp_look = 75, 20, 100, 5.0;
    // Off, no null-move cut is checked at all.
    f_null_check = 1, 0, 1;
    // ProbCut: a capture that beats beta by this much at reduced depth.
    probcut_depth = 5, 1, 8, 0.5;
    // Plies its search is shallower than the node.
    probcut_less = 5, 1, 8, 0.4;
    probcut_margin = 182, 40, 400, 14.0;
    probcut_better = 33, 0, 150, 8.0;

    // ----- Quiescence -----
    // A hash score of at least this depth that comes so near to beta, or to
    // alpha, is an answer.
    qs_near_depth = 3, 1, 8, 0.4;
    qs_near_beta = 10, 0, 80, 2.0;
    qs_near_alpha = 14, 0, 80, 2.0;
    // Evasions tried before the quiet ones are left out, off the main line.
    qs_evasions = 1, 1, 6, 0.3;
    // Unless the best is this far below what the evaluation before the check promised.
    promise_evade = 50, 0, 400, 6.0;
    // A capture must reach alpha with this much to spare.
    qs_fut = 156, 30, 450, 12.0;
    qs_victim = 100, 30, 140, 5.0;
    qs_see = -33, -150, 100, 9.0;
    // Captures tried before the rest, except recaptures, are left out.
    qs_moves = 3, 1, 12, 0.6;
    // Percent of a stand-pat lead over beta that is kept.
    qs_keep = 59, 0, 100, 6.0;

    // ----- Facts the decisions above did not ask for -----
    // At 0 each of these does nothing. They are tuned together, by games:
    // most say too little alone to be seen in a match. The facts are counted
    // from their middles (search.rs), so that a weight tilts a decision and
    // hardly moves it on the whole. A step changes 1 to 3% of most decisions.
    // Share (1/128) of its evaluation a node takes from one ply before, and
    // from two.
    path_one = 4, -64, 96, 16.0;
    path_two = -1, -64, 96, 16.0;
    // Effort spared, in 1/1024 ply: by the swing of the evaluation over the
    // last move (per 128 centipawns), by the men on the board, the plies from
    // the root and the place of the move that led here (per 8).
    eff_swing = 108, -2000, 2000, 140.0;
    eff_men = 41, -480, 640, 80.0;
    eff_ply = -51, -1000, 1000, 100.0;
    eff_place = 183, -1500, 1500, 150.0;
    // ... by how far the best move so far lies below alpha (per 128
    // centipawns), and at the root by how long the best move has stood.
    eff_short = -503, -2000, 2000, 140.0;
    eff_settled = 58, -1500, 1500, 70.0;
    // Late moves tried, by the trend of the evaluation; the futility of quiets
    // by the trend and by the men on the board.
    lmp_trend = -9, -100, 100, 6.0;
    fut_trend = 152, -300, 300, 30.0;
    fut_men = -16, -140, 200, 20.0;
    // What an exchange may lose, by how far the evaluation is below alpha.
    see_behind = -7, -128, 256, 20.0;
    // Reverse futility: trend, men on the board, place of the last move, and
    // pieces under attack by cheaper ones.
    rfp_trend = 7, -200, 200, 20.0;
    rfp_men = -15, -150, 150, 30.0;
    rfp_place = -5, -160, 160, 16.0;
    rfp_hung = 20, -150, 200, 20.0;
    // Null move: trend and doubt for trying it, men for its depth.
    nmp_trend = -14, -200, 200, 20.0;
    nmp_doubt = 21, -200, 256, 16.0;
    nmp_men = -11, -900, 900, 90.0;
    probcut_doubt = -10, -200, 256, 16.0;
    // The singular margin, in 1/16: by the depth of the hash score beyond this
    // node's, and by its lead over beta (per 32 centipawns). And what the hash
    // move loses by how far the others came above the bar.
    se_trust = -28, -100, 100, 14.0;
    se_lead = -6, -200, 200, 30.0;
    se_over = 191, -2000, 2000, 200.0;
    // Quiescence: what a capture may count on, by doubt and men on the board.
    qs_doubt = 35, -300, 400, 30.0;
    qs_men = 2, -120, 120, 10.0;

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
    // An expected cut node without a hash move is searched a ply shallower.
    f_blind_ply = 1, 0, 1;
    // A node with a repetition at hand never says less than the draw, also where
    // it was asked above it.
    f_y6_draw_floor = 0, 0, 1;

    // ----- The match of twelve (28 December 2026), all off -----
    // Six small rules as one question. The first five stood above zero in every night that played them,
    // together at about +2.3 +/- 1.8 Elo, for 0.65% of the speed; the sixth read +2.4 +/- 2.0
    // alone, for 0.13%.
    // - A quiet that cuts though the evaluation after it lies below beta (one in four) earns half as
    //   much history again, one after which it lies more than 25 above (one in two) a quarter
    //   less, so that the sum of the lessons stays. (Like idea: Quanticade, Stormphrax, PlentyChess.)
    // - A quiet that failed before the one that cut is blamed for the depth of the look it had, not
    //   for that of the node (2.0 against 3.7 plies on average), a quarter more in all, so that the
    //   sum of blame stays. (Like idea: Clover, PlentyChess, Obsidian.)
    // - Quiescence tries its quiet check also where a capture of the search led into it, not only
    //   after quiet moves. (Like idea: older Stockfish, Obsidian, Berserk.)
    // - Where a cut is expected all moves are spared two plies: one less for a capture that loses
    //   nothing. Reduced, they are wrong 6 and 4.6 times as often a node as others at depth 4 to
    //   7 and from 8 on. (Like idea: RubiChess, Berserk, Incipit, Caissa, Hobbes.)
    // - Half as many quiets, up to three plies from the leaves, against the first move of a node,
    //   where no cut is expected and the evaluation lies 40 or more below alpha: one such node
    //   in 80 finds a quiet that cuts. (Like idea: Quanticade.)
    // - Idle lines keep the depth of their late piece moves (`eff_idle`) with sixteen men or fewer;
    //   from twenty on nothing changes. With few men it strikes 5.8% of the late quiet moves,
    //   with more than 25 men 0.6%.
    f_six = 0, 0, 1;
    // The last of the six alone. From endings at 60,000 nodes a move +2.1 +/- 2.3 Elo (EXPERIMENTS.md).
    f_z_idle = 0, 0, 1;
    // A late quiet left out by its number ends the quiets only if its history
    // put it where it stood.
    f_y6_count_lifted = 0, 0, 1;
    // Deep expected cut nodes: the first move loses depth faster with the evaluation's
    // lead over beta.
    f_y6_lead_bold = 0, 0, 1;
    // Before the test of the hash move against the others searches them, the hash table is asked
    // about the positions they lead to: one that already reaches the bar answers it. (Counted
    // at 1,600,000 nodes a move: it acts in 31 of 100 tests, and such a node takes 0.70 of
    // its nodes. Its answer turns in 1 of 700 cases, as often rightly as wrongly.)
    f_v_replies = 0, 0, 1;
    // At an expected-all node with this many plies and more to go the first look at each late move is
    // a ply shallower; what beats alpha is searched again in full. (Not on the main line, where
    // `f_far_raise` does the like behind a raise: the two never meet at one look.)
    // Counted in our own games at a million nodes a move, such a ply at one node cost the main-line node
    // above it 0.003 centipawns (-0.005 to 0.011) and saved 37% of the nodes behind it; 35% of all
    // nodes lie there. (Whether others have a like idea we did not look up.)
    f_far_all = 0, 0, 1;
    far_all_from = 16, 8, 32;
    // Parts taken out, their cost with them. The facts whose weights stand within
    // one step of zero, all at once (`small` in search.rs).
    f_no_small_facts = 0, 0, 1;
    // What the swing of the evaluation teaches about the quiet move before.
    f_no_swing = 0, 0, 1;
    // An expected cut that the table holds from `lead_from` plies less or fewer still: the node's own
    // entry or the hash move's child says "at least" with `lead_price` centipawns to spare for each
    // missing ply and `lead_more` besides, and the evaluation stands at beta. Below such nodes lie 3%
    // of all nodes at 400,000 a move and 3.5% at 1,000,000, beside `f_v_known_near`, which ends at
    // four plies; a search three plies deeper from an empty table found 3 of 2,518 wrong.
    // Nodes to a depth x0.978 [0.952, 1.004] beside the two.
    f_t_lead = 0, 0, 1;
    lead_from = 5, 1, 64;
    lead_price = 20, 0, 1000;
    lead_more = 20, 0, 2000;
    // The same node ten plies and more from the leaves asks the table where its other moves lead: one
    // to a position that is known, up to `others_lack` plies too shallow for `others_price` each, to
    // give beta ends it. 0.8% of all nodes at 400,000 a move, 1.7% at 1,000,000, for 1.0% more
    // instructions; never wrong where a search was right (2,061 cases). Nodes to a
    // depth x0.99 [0.96, 1.03]: no saving shown. (Like idea: enhanced transposition cutoffs, common
    // knowledge since the 1990s.)
    f_t_others = 0, 0, 1;
    others_depth = 10, 3, 64;
    others_lack = 4, 0, 64;
    others_price = 20, 0, 1000;
    // A node surely far above beta is cut without asking the network, on a guess:
    // by so many mean errors of such guesses (1/16), more for each ply of depth,
    // and so many centipawns.
    f_e_guess = 0, 0, 1;
    e_guess_errors = 20, 0, 160;
    e_guess_deeper = 4, 0, 64;
    e_guess_room = 10, 0, 100;

    // A late move gets half a ply less for its first look if one reply has refuted two moves before
    // it and is still possible after it, and half a ply more if two replies were
    // needed or it makes that one impossible.
    f_same_reply = 0, 0, 1;
    // Where no cut is expected and an earlier late move was refuted only by the third reply or a
    // later one, the late moves that follow get a ply back: the opponent's answers are hard to
    // find here. Counted at 300,000 nodes a move in an older build: there more depth turns 2.4 times (to
    // the full depth) and 1.6 to 2.6 times (one ply) as many answers for its nodes as at other late
    // looks. Never played.
    f_d3_hard_won = 0, 0, 1;
    // Where a cut is expected and the table has a move, that move's own child is looked up before
    // the null move, ProbCut and the test against the others: if it stands there as deep as a
    // full look and gives beta, that is the answer. Nodes to depth 18 x0.87 [0.82, 0.92] on 151
    // boards of our games; nearly all of it where the hash move would have been tested and
    // searched deeper once more. (Found by undoing one act at a time in our own wrong moves: the
    // table often knows already what a node is about to ask. Like idea, for all moves of a node:
    // enhanced transposition cutoffs, common knowledge since the 1990s.)
    f_v_known = 0, 0, 1;
    // The same, and a child up to `known_lack` plies shallower will do, for `known_price`
    // centipawns a missing ply: x0.80 [0.75, 0.85], at 1,000,000 nodes x0.78. Of 2,000 such
    // cuts the search without the rule says the same in 99%, and one four plies deeper finds 3%
    // wrong, most of them children of full depth. (A rival of `f_v_known`, not a partner.)
    f_v_known_near = 0, 0, 1;
    known_depth = 3, 2, 64;
    known_lack = 4, 0, 20;
    known_price = 20, 0, 1000;
    // A null move that cut when it was last tested here, up to two plies shallower, cuts
    // without a new test: of 3,435 such nodes at 1,000,000 nodes a move 8 answers became worse
    // and 3 better, judged four plies deeper. (In 82 to 90% of these answers the test was
    // quiescence alone, where one of one or two plies would be made now. The cut is told to the
    // table halfway up to the node's depth, like every pass.)
    f_y6_known_pass = 0, 0, 1;

    // ----- Rules of our records that were only read in short searches, or hardly -----
    // The margin by which the other moves have to fall short of the hash move stops growing at
    // twelve plies: their scores move by 7 to 8 centipawns a ply at every depth from nine on,
    // while the margin doubles.
    f_d5_bar = 0, 0, 1;
    // With ten plies left and more the evaluation after a late move counts three times as much
    // for its depth, by at most a ply. Counted in searches of 6 million nodes, such a look was
    // wrong in 4 of 2036 cases where that evaluation lay 150 and more below alpha, in 307 of
    // 5344 where it lay at most 60 below. The turning point, 150 below alpha at nine plies and 24 more
    // for each further one, leaves the depth of late looks as it was on average. (Like idea: Coda, Incipit.)
    f_p4_after = 0, 0, 1;
    // Half a ply that rounding takes from a look, or gives to it, goes on to the position after the
    // move and counts for the looks below it: a line of ten looks is then as deep as their sum
    // says, not wrong by up to half a ply for each. A look at one of its limits is whole.
    f_v_carry = 0, 0, 1;
    // What the hash table says of the position after a late move counts for the depth of the
    // look by its distance from alpha and by the depth it comes from, not yes or no.
    f_v_graded = 0, 0, 1;
    // A late move gets no less depth for a bound of the position after it that
    // quiescence got by standing pat: the evaluation after the move, which has
    // had its say already, in other words.
    f_pat_no_vote = 0, 0, 1;

    // ----- Where a short search went wrong (EXPERIMENTS.md, 27 December 2026) -----
    // Late moves are spared less, the more plies the nodes on the path took off
    // their own depth: this much for each, up to four, and half of it more if none.
    // Faults of a shorter first look for 1,000 nodes of a full one, by plies lost, 400,000 nodes
    // a move: 7 to 9 plies left 0.43, 0.50, 0.59, 0.69, 0.77 for 0, 1, 2, 3, 4 and more (+/- 0.05 to
    // 0.26); 5 to 6 plies 1.13, 1.35, 1.92, 1.78, 2.08. At 100,000 the same order.
    // (No like idea known to us.)
    f_dr_lost = 0, 0, 1;
    path_lost = 200, -500, 1000;
    // Doubt gives a node's moves more depth only up to this size of the correction, in
    // centipawns: what is given beyond buys half as much for its nodes.
    // Faults of a shorter first look for 1,000 nodes of a full one, 7 to 9 plies left: 0.53, 0.53,
    // 0.48, 0.51 (+/- 0.07) for a correction up to 8, 16, 24, 32, but 0.36 +/- 0.05 beyond; 5 to 6
    // plies 1.70, 1.43, 1.55, 1.30 and 0.71 +/- 0.28. 17 to 30% of these nodes lie beyond.
    // (No like idea known to us.)
    f_dr_cap = 0, 0, 1;
    doubt_most = 28, 0, 128;
    // A late quiet that never had a lesson under these very pawns is spared more, any
    // other one less. The pawn history cannot tell: its 512 rows are shared.
    // Of the late quiets known from elsewhere 38 to 49% are new under their pawns as the rule plays, so
    // these two leave the depth of late quiets as it was on average. At equal history
    // they pass 0.7 times as often as the others at 7 to 13 plies, and a full look at them
    // finds 0.6 times as many faults for its nodes (100,000 and 400,000 nodes a move).
    // (No like idea known to us.)
    f_dr_new = 0, 0, 1;
    new_more = 300, -500, 2048;
    new_less = 250, -500, 2048;
    // The pawn history gets 8,192 rows for 512: fewer structures share one.
    // With 512 rows and tables carried through a game, 11% of the nodes find their row last taught
    // by other pawns (400,000 nodes a move), and one late quiet in six looks known here though it never
    // had a lesson under these pawns; at equal history it passes 0.5 to 0.6 times as often at 7 to 13 plies.
    // (The size of a table; what others give theirs we did not look up.)
    f_dr_rows = 0, 0, 1;
    // A node that looked won (calm and ahead, no hash move at an expected cut, others as
    // good as the hash move) is searched a ply or two less deep. When then no
    // move keeps the promise, it is searched again at its whole depth.
    // Before the rule, such nodes were wrong by a look at their whole depth in 0.4 to 2.7% where they
    // failed high, but in 4 to 14% where they failed low. As it plays, with tables carried, the second
    // search turns 12% (calm), 6% (no hash move) and 17% (hash move shortened) at 8 to 10 plies, 10, 4
    // and 14% at 11 to 14: 0.7 and 0.2 turned for 1,000 nodes, where a full look at a late move
    // mends 0.4 to 0.5 and 0.1. From 15 plies on 0.05.
    // (No like idea known to us.)
    f_dr_broken = 0, 0, 1;
    broken_from = 5, 2, 16;
    // A node that answers against its expectation (no move cut where a cut was expected, or
    // one did where none was) is searched once more, a ply deeper, before it is believed.
    // Not where the reply it rests on was itself asked twice, there or further down: asked all
    // the same, such answers turned in 1% (cuts) and 4% (no cut) at 8 to 10 plies.
    // As it plays, with tables carried, a ply more turns 12% of the missing cuts and 8 to 10% of the
    // unexpected ones at 8 to 10 plies, 10 to 11 and 14 to 17% at 11 to 14: 0.7 to 0.8 and 0.2 to 0.4
    // turned for 1,000 nodes (100,000 and 400,000 nodes a move), for 12% of all nodes.
    // (No like idea known to us.)
    f_dr_surprise = 0, 0, 1;
    surprise_from = 8, 2, 16;

    // ----- Riders in long games: on against off at 400,000 and 1,600,000 nodes -----
    // From nine plies on no null move where the network itself lies below beta and only
    // corrections or a hash score reach it. Counted by two authors apart, in games of ours: 80%
    // of such null moves fail (others 38%), and of those that cut 12 to 34% are wrong (others
    // 1 to 3%); with a lead under 50 8 to 12% are wrong at every depth. The nodes inside a null
    // move grow with the search, 6.5, 10, 14, 19% at 20,000 to 2,000,000, what it is worth does
    // not: +7, +16, +11 Elo. (Read before at 20+0.2 for the most part: -1.4 +/- 2.0.)
    f_t3_null_raw = 0, 0, 1;
    // The history of a late quiet speaks twice as loud where it is asked how far the move is from
    // being left out, and the depth of its look keeps today's weight. Louder alone is stricter
    // too, for the mean history there is about -4,500: 424 / 1024 of a ply is put back, so that
    // the evaluation leaves out as many as today (x1.01 at 400,000 nodes a move) but others:
    // with 10 plies and more to go 1.4 times as many, with one or two 0.93.
    // Counted on 1,500,000 late quiets of 116 of our games, each searched at every depth: with
    // the history 1.75 to 2.5 times as loud, in one size for both uses, 5.7 [4.0, 7.5]% and 6.0
    // [4.2, 7.7]% fewer good moves are missed at the same work. (`prune_hist` 256
    // and `prune_quiet` -424 of `exp/hist-weights`, never played.)
    f_s7_loud_out = 0, 0, 1;
    // At 6 to 9 plies a node loses one ply at most to the three rules that shorten it as a whole:
    // after a move that was spared much and did harm, for a calm lead, for want of a hash
    // move. Judged by a search four plies deeper, two or three plies at once were right and
    // wrong in 9 and 9 of 1,898 such nodes at 100,000 nodes a move, and in 6 and 45 of 3,770 at
    // 1,000,000. Each rule alone costs the same at both sizes.
    f_y6_one_ply = 0, 0, 1;
    // The mark of a former main line counts only if this search left it. Half of all marks
    // are of earlier searches. Late first looks that beat alpha, no cut expected, 9 to 11 plies
    // left, without a mark / with this search's / with an older one: 0.28, 0.73, 0.37% at 100,000
    // nodes a move, 0.29, 0.62, 0.25% at 1,000,000: there an old mark says nothing any more, and
    // buys three times the nodes a look. (Read at 50,000 nodes: -5.2 +/- 4.4.)
    f_c6_marks = 0, 0, 1;
    // At a main-line node with this many plies and more to go, once a move has raised alpha, the
    // first look at each later move is a ply shallower; what beats alpha is searched again in full.
    // Counted in our own games: 23% of all nodes lie in these looks and below them at a million
    // nodes a move, 41% at four million. (Whether others have a like idea we did not look up.)
    f_far_raise = 0, 0, 1;
    far_from = 16, 8, 32;
    // Three rules (each off) for nodes that are searched a ply or two less deep because they
    // look won: calm and ahead (`calm_lead`), or an expected cut without a hash move
    // (`blind_from`). Counted at 100,000 nodes a move on 4,300 searches from 541 of our own games
    // that none of the rules was chosen on; right and wrong by a search four plies deeper that
    // starts from empty tables. (With the running search's own tables such a judge agrees with
    // itself: 79% right instead of 64.)
    // Whether others do the like we did not look up.
    //
    // At 6 to 9 plies a node is not made shallower where its own entry in the hash table says
    // "at most", with a score under beta. That gives another answer in 7% of these nodes,
    // right : wrong 7,393 : 4,021, for 1.0% more nodes: 0.90 [0.83, 0.97] mended for 1,000 nodes.
    // At the nearest node of ten plies and more above, with every node on the way paid, 0.23
    // [0.16, 0.30]; a ply more for nodes drawn by lot 0.03 [0.01, 0.06]. At 1,000,000 nodes a move
    // (51 games) 1,364 : 767, 1.3% more nodes, 0.75 [0.60, 0.89].
    f_dl_told_low = 0, 0, 1;
    // Up to 9 plies: where such a node lost two plies and then no move reached beta, it is searched
    // again at its whole depth. Another answer in 12%, right : wrong 6,474 : 3,053, for 1.2%
    // more nodes: 0.83 [0.77, 0.89] for 1,000, at ten plies and more 0.24 [0.16, 0.30]. At
    // 1,000,000 nodes 1,196 : 561, 1.4%, 0.80 [0.67, 0.93].
    f_dl_again_two = 0, 0, 1;
    // The same wherever such a node was made shallower at all, from 6 plies up to `who_most`, but
    // not where it was the hash move that lost depth because others were as good: there the
    // second search is wrong more often than right (1,352 : 1,592 at 6 to 9 plies). Another
    // answer in 8%, right : wrong 6,080 : 3,174 (235 of the games), for 5.9% more nodes: 0.42
    // [0.38, 0.46] for 1,000. At 1,000,000 nodes 3,634 : 2,002, 7.6%, 0.35 [0.29, 0.40].
    // Holds nearly all of `f_dl_again_two`: play one or the other.
    // Takes the place of `f_dr_broken`, which is silent while this one is on.
    f_dl_again = 0, 0, 1;
    // No second search of a node of more plies than this (0: no limit). Above ten it mends 0.1 and
    // less for 1,000 nodes, and in locked endings the search no longer gets deep.
    who_most = 10, 0, 64;

    // Only for the factorial of leanings (`LEANINGS`, scripts/leanings.py; tune build):
    // how far a group of constants leans to less effort (4: all the way) or to more (-4).
    lean_count = 0, -8, 8;
    lean_count_deep = 0, -8, 8;
    lean_history = 0, -8, 8;
    lean_futility = 0, -8, 8;
    lean_futility_deep = 0, -8, 8;
    lean_exchange = 0, -8, 8;
    lean_captures = 0, -8, 8;
    lean_reverse = 0, -8, 8;
    lean_reverse_deep = 0, -8, 8;
    lean_late_quiet = 0, -8, 8;
    lean_late_quiet_deep = 0, -8, 8;
    lean_late_capture = 0, -8, 8;
    lean_null = 0, -8, 8;
    lean_null_deep = 0, -8, 8;
    lean_test = 0, -8, 8;
    lean_margin = 0, -8, 8;
    lean_plies = 0, -8, 8;
    lean_cuts = 0, -8, 8;
    lean_quiescence = 0, -8, 8;
    lean_loud_corrections = 0, -8, 8;
    lean_loud_history = 0, -8, 8;
    lean_empty_one = 0, -8, 8;
    lean_empty_two = 0, -8, 8;
}

/// Groups of constants that lean together: the name behind `lean_`, and for each constant
/// its value at 4 and at -4, that is less effort (more is left out, looked at shallower)
/// and more. Both lie equally far from today's, or equally far in what they do; groups that
/// share a constant add up.
/// The groups are DeepSearch's (Alexander's side), with those that grow with depth turned
/// about a depth at which they change nothing.
#[cfg(feature = "tune")]
#[rustfmt::skip]
pub static LEANINGS: &[(&str, &[(&str, i32, i32)])] = &[
    // Quiets left out by their number: how many are tried.
    ("count", &[("lmp_mul", 93, 191)]),
    // ... and how fast that number grows with depth (the same at two plies).
    ("count_deep", &[("lmp_base", 8, 4), ("lmp_mul", 118, 178)]),
    // Quiets left out for a bad history.
    ("history", &[("hist_spare", 2430, 9430), ("hist_prune", 3260, 6460)]),
    // Quiets whose evaluation cannot reach alpha: the margin.
    ("futility", &[("fut_base", 42, 120), ("fut_mult", 45, 85)]),
    // ... and how fast it grows with depth, for captures too (the same at two plies).
    ("futility_deep", &[("fut_base", 113, 49), ("fut_mult", 49, 81), ("cfut_base", 351, 151), ("cfut_mult", 150, 250)]),
    // Quiets that lose material: how much they may lose.
    ("exchange", &[("see_quiet", 8, 22), ("see_hung", 114, 314)]),
    // Captures left out: what they must promise and may lose.
    ("captures", &[("cfut_base", 161, 341), ("cfut_mult", 130, 270), ("see_noisy", 50, 120)]),
    // Reverse futility: the margin.
    ("reverse", &[("rfp_margin", 28, 56), ("rfp_curve", 27, 55)]),
    // ... and how fast it bends upwards with depth (the same at four plies).
    ("reverse_deep", &[("rfp_margin", 48, 36), ("rfp_curve", 17, 65)]),
    // Late quiets: how much shallower, the same at every depth.
    ("late_quiet", &[("eff_quiet_base", 81, -19)]),
    // ... and how fast that grows with depth and number (the same at depth 8, move 10).
    ("late_quiet_deep", &[("eff_quiet_base", -20, 82), ("eff_quiet_div", 203, 359)]),
    // Late captures: how much shallower.
    ("late_capture", &[("eff_noisy_base", 50, -70)]),
    // The null move: how much shallower.
    ("null", &[("nmp_base", 6118, 4070)]),
    // ... and how fast that grows with depth (the same at ten plies).
    ("null_deep", &[("nmp_base", 4094, 6094), ("nmp_slope", 469, 269)]),
    // The test of the hash move: from which depth, for which scores, how deep.
    ("test", &[("se_depth", 8, 6), ("se_known", 3, 5), ("se_share", 38, 52)]),
    // ... and how far the others must fall short. No wider: at 7 the margin is nothing in 1.4%
    // of the tests (at 6 in 2.4%, today and at 8 never), and a margin of nothing hides mates.
    ("margin", &[("se_margin", 10, 8), ("se_former", 16, 0)]),
    // ... and when it earns a second and a third ply.
    ("plies", &[("se_second", 37, 7), ("se_third", 228, 68)]),
    // ... and how much is taken off when it does not stand alone.
    ("cuts", &[("se_neg_beta", 2585, 1385), ("se_neg_cut", 2673, 1473), ("se_neg_alpha", 1408, 688)]),
    // Quiescence: which captures are tried.
    ("quiescence", &[("qs_fut", 100, 212), ("qs_see", -2, -64)]),
    // Yardstick, no question of effort: how loud the corrections are (their loop stays under 1.25).
    ("loud_corrections", &[("corr_pawn", 150, 226), ("corr_nonpawn", 202, 302), ("corr_minor", 60, 90), ("corr_moves", 137, 205), ("corr_moves4", 77, 115)]),
    // Yardstick: how loud the history is in the depth of a look.
    ("loud_history", &[("eff_hist_quiet", 8000, 16900)]),
    // Empty: it shows whether the margins are honest.
    ("empty_one", &[]),
    // Empty.
    ("empty_two", &[]),
];

#[cfg(feature = "tune")]
fn find(name: &str) -> &'static Param {
    LIST.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no constant {name}"))
}

/// Where the leanings put a constant, before its bounds.
#[cfg(feature = "tune")]
fn leaned(constant: &Param, by: impl Fn(&str) -> i32) -> i32 {
    let quarters: i32 = LEANINGS
        .iter()
        .flat_map(|(group, moved)| moved.iter().map(move |m| (group, m)))
        .filter(|(_, (name, ..))| *name == constant.name)
        .map(|(group, &(_, less, more))| {
            let by = by(group);
            if by > 0 { (less - constant.default) * by } else { (constant.default - more) * by }
        })
        .sum();
    constant.default + (quarters as f64 / 4.0).round() as i32
}

/// Every constant of the groups to where they lean now.
#[cfg(feature = "tune")]
fn lean() {
    let by = |group: &str| find(&format!("lean_{group}")).value.load(Relaxed);
    for (name, ..) in LEANINGS.iter().flat_map(|(_, moved)| moved.iter()) {
        let p = find(name);
        p.value.store(leaned(p, by).clamp(p.min, p.max), Relaxed);
    }
}

#[cfg(feature = "tune")]
pub fn set(name: &str, value: i32) -> bool {
    match LIST.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
        Some(p) => {
            p.value.store(value.clamp(p.min, p.max), Relaxed);
            if p.name.starts_with("lean_") {
                lean();
            }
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
#[cfg(all(test, feature = "tune"))]
mod tests {
    use super::*;

    /// All groups leaning all the way, in every company: no constant meets its bounds.
    /// At 0 nothing moves, and the two ways lead to either side of today's value.
    #[test]
    fn leanings_stay_in_bounds() {
        let groups = LIST.iter().filter(|p| p.name.starts_with("lean_")).count();
        assert_eq!(groups, LEANINGS.len());
        for (group, moved) in LEANINGS {
            assert_eq!(find(&format!("lean_{group}")).default, 0);
            for &(name, less, more) in *moved {
                let p = find(name);
                assert!((less - p.default) * (more - p.default) < 0, "{group}: {name}");
                assert_eq!(leaned(p, |g| 4 * (g == *group) as i32), less);
                assert_eq!(leaned(p, |g| -4 * (g == *group) as i32), more);
                assert_eq!(leaned(p, |_| 0), p.default);
                let way = |g: &str, up: bool| {
                    let to = LEANINGS.iter().find(|(name, _)| *name == g).and_then(|(_, m)| m.iter().find(|m| m.0 == name));
                    to.map_or(0, |to| if (to.1 > p.default) == up { 4 } else { -4 })
                };
                for up in [false, true] {
                    let far = leaned(p, |g| way(g, up));
                    assert!((p.min..=p.max).contains(&far), "{name}: {far}, bounds {} to {}", p.min, p.max);
                }
            }
        }
    }
}
