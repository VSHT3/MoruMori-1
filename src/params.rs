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

    // ----- Rules on trial: what several threads save each other -----
    // None of them concerns a thread that is alone. (They were `f_m_*` on
    // `rules/threads-m`; now no thread confirms itself by the first two.)
    //
    // The test of the hash move against the others takes a seventh of all nodes,
    // more than half of these tests have been made by another thread already, and
    // the answer is the one result that never reaches the hash table. Kept in
    // common, a test is made once. An answer stands for no deeper test, but for
    // another thread's that lacks one ply and only steers how deep to search.
    // (Like idea: older Stockfish.)
    f_t4_told = 0, 0, 1, 1.0;
    // The first thread takes a helper's result that lacks one ply for its own:
    // searching on confirms it in 98 of 100 deep nodes. What rests on such a
    // result goes into the hash table a ply less deep, as it was tested, so that
    // the threads cannot talk each other into a depth that none has searched.
    // (Like idea: Coda, Cinder, Ethereal.)
    f_t4_vouch = 0, 0, 1, 1.0;
    // Where a helper holds another root move than the first thread, that move
    // is five to ten times as likely to change in the next doubling of the
    // search as where all agree. The clock listens: agreement ends the search
    // sooner, and the time goes where the threads differ.
    // (Like idea: Stockfish, Coda, Gaia, Triumviratus, Pawnocchio.)
    f_t4_voices = 0, 0, 1, 1.0;
    // How wrong the network lately was for a structure or for the last moves is
    // true for whichever thread meets them, so the threads learn it together, in
    // tables that grow with their number. What moves are worth stays with each.
    // As the threads mostly search the same positions, each error is taught
    // several times: at full steps the common tables cost four threads about 4%
    // more nodes to the same depth. So they share the step as well, and then
    // save 1.3 +/- 1.3% of the nodes.
    // (Like idea: Igel.)
    f_t4_common = 0, 0, 1, 1.0;
    // Where the first thread finds a result that would end the work but is not
    // deep enough, it searches on, and in the next iterations will want it deeper
    // still. It says so, and the first helper that meets the position searches it
    // two plies deeper than the first thread does now. A wish asks for depth and
    // says nothing of the score. Four threads need 4 +/- 3% fewer nodes for the
    // same depth. (That helpers also borrow plies from each other, as the first
    // thread does by `f_t4_vouch`, was tried: 0 +/- 3%.)
    f_t4_wish = 0, 0, 1, 1.0;

    // Five more rules for several threads, thought out from counts of our own
    // (four threads, 100,000 nodes each): 41% of the nodes from depth 4 on are
    // searched as deep by two of them, and in a sixth of the tree a result that
    // is deep enough misses the bar by at most 8 centipawns. One thread alone
    // searches with them as without.
    // Common bars: on its main line a thread asks the later moves whether they
    // beat the next multiple of 8 centipawns, not whether they beat its own
    // score, so that threads whose scores differ a little ask the same
    // question and answer it for each other.
    f_t6_bar = 0, 0, 1, 1.0;
    // A null-window node from depth 6 on is left with everything below it as
    // soon as the hash table holds another thread's answer to it.
    f_t6_drop = 0, 0, 1, 1.0;
    // Helpers begin at the depth that the last search left in the hash table
    // for this root, not at 1: they work ahead while the first thread repeats
    // the shallow iterations.
    f_t6_dive = 0, 0, 1, 1.0;
    // Once its time is up the first thread stops in the middle of an iteration
    // if the best move has been searched at this depth and every helper has the
    // same one. (Without it only the hard limit stops an iteration.)
    f_t6_enough = 0, 0, 1, 1.0;
    // The clock reads the best move's share of the effort from the root nodes of
    // all threads, not of the first alone.
    f_t6_joint = 0, 0, 1, 1.0;

    // ----- Rules on trial: several threads in a long search -----
    // None of them concerns a thread that is alone. The counts are from four
    // threads with 25 million nodes together, on 20 to 40 positions of our own.
    //
    // A deep node takes a thread long, and another may finish the same position
    // in the meantime. Its answer ends the work at once, from however far below,
    // as it would have done had it been there when the node began. That happens
    // to one in 800 of the nodes from depth 8 on, one in 100 from depth 24 on.
    f_t7_meanwhile = 0, 0, 1, 1.0;
    // The last helper doubts: in every second iteration it asks whether the
    // first thread's move keeps its score, three plies deeper and in a window
    // that costs little, then deeper still for as long as its last iteration
    // took. If not, all threads take that refutation at its word until they are
    // as deep, and the clock waits for the answer. (Not told, the first thread
    // left its move later after 48 of 83 refutations, and after 156 of 584
    // looks that found none; 14 positions.)
    f_t7_doubter = 0, 0, 1, 1.0;
    // The first helper goes deeper on fewer moves: in every second iteration it
    // searches the three root moves the choice lies between, two plies deeper.
    // If another move than the first thread's comes out best there, all threads
    // give that one a full look at the root until they are as deep.
    f_t7_rivals = 0, 0, 1, 1.0;
    // A result from the hash table spares the search, and with it the lesson.
    // The histories and corrections of a thread learn from another's result
    // when they first meet it as if they had found it themselves: a quarter of
    // the answers of depth 8 and more, a lesson every 100 nodes or so.
    f_t7_lesson = 0, 0, 1, 1.0;
    // What a draw is worth follows the root score, and each thread had its own:
    // in four to five of ten iterations a helper's draws were worth a centipawn
    // or two more or less, and went into the common hash table as such.
    // With this there is one worth of a draw for all, the first thread's.
    f_t7_draw = 0, 0, 1, 1.0;

    // Tests only: the first helper overlooks a stop for this many milliseconds.
    smp_late = 0, 0, 10000;
    // An expected cut node without a hash move is searched a ply shallower.
    f_blind_ply = 1, 0, 1;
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
