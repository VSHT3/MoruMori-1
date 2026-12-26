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
    asp_delta = 6, 3, 40, 1.2;
    // Wider by the square of the score over this, and by this share (1/128) of
    // itself after every miss.
    asp_score = 16000, 3000, 100000, 1500.0;
    asp_grow = 64, 16, 256, 7.0;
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
    hist_w_pawn = 76, 0, 256, 10.0;
    hist_w_one = 130, 32, 256, 10.0;
    hist_w_two = 126, 32, 256, 10.0;
    hist_w_four = 114, 0, 256, 10.0;
    // The first plies of the tree have a table of their own (ordering only).
    hist_w_low = 128, 0, 512, 20.0;
    // Learning from a cutoff: min(mult * depth - sub, max), for the quiet
    // that cut, for the quiets tried before it, and for captures.
    hist_mult = 386, 100, 900, 25.0;
    hist_sub = 229, -200, 700, 30.0;
    hist_max = 2651, 1000, 5000, 160.0;
    malus_mult = 433, 100, 900, 25.0;
    malus_sub = 200, -200, 700, 30.0;
    malus_max = 2230, 800, 5000, 160.0;
    // Share (1/128) of it for a quiet that took more nodes than the move that
    // cut, and for one that took fewer.
    malus_dear = 201, 32, 512, 14.0;
    malus_cheap = 103, 0, 256, 7.0;
    capt_mult = 342, 100, 900, 25.0;
    capt_sub = 229, -200, 700, 30.0;
    capt_max = 2421, 800, 5000, 160.0;
    // Share (1/128) of a lesson the continuation and pawn histories take.
    cont_rate = 121, 12, 128, 7.0;
    pawn_rate = 128, 12, 128, 7.0;
    // Percent of a cutoff's lesson that a cut from the hash table costs the early
    // quiet move that led into it.
    hash_blame = 0, 0, 100, 5.0;
    // Plies of depth added to a cutoff's lesson when the evaluation stood at
    // or below alpha.
    hist_surprise = 1, 0, 4, 0.4;
    // Past the caps above each further ply of depth from the eighth adds this.
    learn_deep = 67, 0, 400, 20.0;
    // Percent of the from-to history kept from one search to the next.
    hist_keep = 91, 40, 100, 3.0;
    // The swing of the evaluation at which a quiet move earns by itself.
    hist_swing = 8, 0, 24, 1.0;
    swing_most = 1200, 200, 5000, 110.0;

    // A quiet move that no reply answers, where one was expected to, earns
    // this much for each place it stood back in its list, from the given
    // place on and up to a limit.
    upset_step = 101, 0, 400, 15.0;
    upset_max = 1800, 0, 8000, 200.0;
    upset_from = 3, 1, 20, 1.0;

    // ----- Order of moves -----
    // Bonus for a direct check, and for taking a piece out of reach of a
    // cheaper attacker (malus for moving into one), piece value * w / 32.
    order_check = 9295, 0, 24000, 800.0;
    order_threat = 971, 0, 2400, 90.0;
    // Bonus for attacking a dearer piece from a square no cheaper one attacks.
    order_attack = 2883, 0, 16000, 600.0;
    // Share (1/128) of that for a piece that the reply to an earlier move took.
    order_hit = 128, 0, 512, 14.0;
    // Captures: victim value * w / 16 beside the capture history; exchanges
    // may lose this share of the score (1/1024) and still count as good.
    order_victim = 252, 100, 600, 22.0;
    order_good = 16, 0, 60, 2.5;

    // ----- Static evaluation -----
    // How far (1/128) a hash score that only quiescence stands behind moves
    // the estimate.
    eval_shallow = 68, 0, 128, 7.0;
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
    corr_limit = 49, 12, 127, 4.0;
    // An error counts up to this many centipawns.
    corr_clip = 128, 32, 512, 10.0;
    // Slots a side of each table, as a power of two.
    corr_bits = 16, 12, 16;
    // What the network's score is worth by the men on the board (search.rs), and
    // with a pawn of either side a step from promotion, in 1/1024.
    men_share = 128, 0, 512, 16.0;
    worth_seventh = 865, 400, 1300, 20.0;
    // Fifty-move counter: the evaluation loses w / 2048 of itself by move fifty.
    fade = 513, 0, 2048, 90.0;

    // ----- Effort: how much less than a full ply-by-ply search a move gets -----
    // Everything here is in 1/1024 ply. Base: (base + ln(depth) * ln(moves) / div),
    // in hundredths.
    eff_quiet_base = 49, -120, 250, 9.0;
    eff_quiet_div = 267, 150, 400, 12.0;
    eff_noisy_base = -22, -150, 120, 9.0;
    eff_noisy_div = 336, 200, 550, 16.0;
    // Facts about the node. Positive terms take depth away.
    eff_cut = 2047, 0, 4096, 130.0;
    eff_cut_blind = 483, 0, 3072, 110.0;
    eff_all = 0, -1024, 2048, 100.0;
    eff_in_check = 426, -1000, 2048, 100.0;
    eff_pv = 994, 0, 6000, 160.0;
    eff_ttpv = 826, 0, 5000, 140.0;
    eff_ttpv_score = 376, -500, 4000, 100.0;
    eff_ttpv_depth = 327, -500, 4000, 100.0;
    eff_worse = 1255, 0, 3072, 110.0;
    // A node that fails low takes the mark of its parent once more moves than
    // this were tried.
    mark_spread = 0, 0, 8;
    // Size of the correction, per 32 centipawns.
    eff_doubt = 235, -500, 2000, 90.0;
    // How far the evaluation lies below alpha, per 256 centipawns.
    eff_behind = 99, -500, 1500, 80.0;
    // Facts about the move: its history (divisor), a hash move that is a
    // capture, a direct check, danger and its relief.
    eff_hist_quiet = 11288, 3000, 20000, 600.0;
    eff_hist_noisy = 6478, 2500, 14000, 550.0;
    eff_tt_noisy = 905, 0, 3072, 110.0;
    eff_check = 1020, 0, 3072, 110.0;
    // (per 64 centipawns at stake); and for a capture that it takes back.
    eff_danger = 42, -100, 400, 20.0;
    eff_attack = 267, -500, 2048, 90.0;
    eff_recapture = 600, -500, 2500, 100.0;
    // A free road to promotion, a line without a capture or pawn move since
    // the root, and a move of the plan.
    eff_road = 845, -500, 3072, 200.0;
    eff_idle = 424, -500, 2048, 130.0;
    eff_plan = 493, -500, 2048, 90.0;
    // Facts seen once it is made: cutoffs below (per cutoff past the first),
    // the evaluation after it against alpha (per 128 centipawns), and what
    // the hash table knows of the position it leads to.
    eff_cutoffs = 320, 0, 900, 40.0;
    eff_after = 522, -300, 1500, 70.0;
    eff_child_good = 983, -500, 3072, 110.0;
    eff_child_bad = 781, -500, 3072, 110.0;
    // A quiet that does nothing about the threat a failed null move showed,
    // and what passing must have cost for the reply to be one.
    eff_threat = 512, -500, 2048, 90.0;
    threat_loss = 100, 0, 400, 14.0;
    // A quiet that never cut after either of the last two moves; the second
    // step of a plan whose first was spared at least so much; a quiet move
    // straight back.
    eff_unseen = 456, -500, 2048, 90.0;
    eff_steps = 596, -500, 2048, 110.0;
    steps_late = 1950, 0, 6000, 180.0;
    eff_back = 1018, -500, 3072, 150.0;
    // Among the first replies to the move we are about to play.
    eff_refute = 1021, -500, 3072, 180.0;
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
    eff_over = 467, 0, 960, 100.0;
    // Given back for each move past the twelfth.
    eff_many = 0, 0, 24, 2.0;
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
    // The first move of an expected cut node, from this depth on, loses this
    // much for each 128 centipawns the evaluation lies above beta.
    lead_depth = 5, 2, 14, 0.6;
    lead_high = 262, 0, 1024, 40.0;
    // After a reduced search beats alpha: margins for a ply more or less.
    again_deeper = 42, 5, 150, 6.0;
    again_shallower = 14, 0, 60, 3.0;
    // Also a ply less where the evaluation after the move had stood this far
    // above alpha; and quiescence is not believed about a quiet move that
    // beats alpha by no more than again_leaf.
    again_expected = 52, -100, 400, 12.0;
    again_leaf = 19, 0, 150, 3.5;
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
    // Percent of the late moves a marked node tries.
    lmp_mark = 100, 40, 150, 5.0;
    // Quiets whose evaluation plus base + mult per ply of effort stays below alpha.
    fut_base = 77, 0, 250, 12.0;
    fut_mult = 63, 15, 200, 6.0;
    fut_doubt = 40, 0, 512, 24.0;
    // Captures: the same with the victim added.
    cfut_base = 251, 0, 600, 24.0;
    cfut_mult = 200, 30, 500, 18.0;
    // Late moves: (base + depth^2) * mul / 100, less when not improving.
    lmp_base = 3, 0, 12, 0.7;
    lmp_mul = 147, 40, 250, 8.0;
    lmp_worse = 58, 25, 100, 4.0;
    // Of these again so many (1/128). It does what lmp_mul does: tune one.
    lmp_few = 96, 32, 256, 5.0;
    // Up to this multiple (1/128) of the count a quiet with a good history is
    // tried; and the first moves of a main-line node always are.
    lmp_praised = 268, 128, 1024, 20.0;
    lmp_rivals = 3, 1, 12, 0.6;
    // Where the best move so far falls short of the evaluation: as many quiets
    // again for each so many centipawns, at most so many times, and the history
    // a quiet is excused for each centipawn.
    promise_unit = 25, 5, 200, 2.5;
    promise_most = 8, 0, 40, 0.8;
    promise_spare = 200, 0, 1000, 20.0;
    // History below -(w per ply of effort + spare).
    hist_prune = 4635, 500, 10000, 350.0;
    hist_spare = 6885, 0, 20000, 700.0;
    // Exchanges: quiets may lose w * effort^2, captures w * depth.
    see_quiet = 16, 3, 60, 2.2;
    // More for a quiet move of a piece that something cheaper attacks.
    see_hung = 198, 0, 800, 25.0;
    see_noisy = 90, 15, 220, 8.0;
    see_hist = 16, 0, 64, 3.0;

    // ----- The hash move against the others -----
    se_depth = 5, 3, 10, 0.5;
    // How many plies less than the node the hash score may have been searched.
    se_known = 3, 1, 8, 0.4;
    // Depth of the test, percent of the depth left.
    se_share = 47, 30, 75, 2.5;
    se_margin = 9, 2, 48, 1.5;
    se_former = 8, 0, 48, 2.5;
    // Extension: one ply, and up to two more as the gap grows to these.
    se_second = 35, 0, 120, 5.0;
    se_third = 148, 0, 600, 12.0;
    // The gap a PV node asks before the second ply, and what doubt takes off it.
    se_pv = 110, 0, 400, 16.0;
    se_doubt = 32, 0, 256, 12.0;
    // Longer extensions allowed on one path.
    se_most = 10, 4, 40, 2.0;
    // Taken off when the others hold as well.
    se_neg_beta = 1985, 0, 4096, 150.0;
    se_neg_cut = 2073, 0, 4096, 150.0;
    se_neg_alpha = 1048, 0, 3072, 120.0;
    // Share of the measured lead over beta several cutting moves return.
    se_multi = 54, 0, 100, 6.0;

    // Without a hash move a node that matters is searched a ply shallower from
    // this depth on.
    blind_from = 4, 2, 12, 0.4;
    // A cutoff's score is drawn towards beta, with this weight (1/128) against
    // one a ply for the score.
    beta_weight = 128, 0, 1024, 14.0;

    // ----- Leaving nodes early -----
    // Evaluation above beta by mult * depth + curve * depth^2 / 16.
    rfp_margin = 45, 8, 150, 5.0;
    rfp_curve = 19, 0, 80, 4.0;
    rfp_better = 59, 0, 150, 7.0;
    rfp_swing = 20, 0, 100, 5.0;
    rfp_doubt = 40, 0, 512, 24.0;
    rfp_quiet = 20, 0, 120, 6.0;
    rfp_keep = 58, 0, 100, 6.0;
    // Null move: base + depth * slope + lead / div plies, in 1/1024 ply.
    nmp_base = 5094, 2048, 8192, 250.0;
    nmp_slope = 335, 100, 700, 25.0;
    nmp_eval_div = 192, 80, 500, 16.0;
    // Most that the lead may add.
    nmp_most = 3072, 512, 8192, 250.0;
    nmp_margin_base = 128, 0, 400, 20.0;
    nmp_margin_depth = 23, 0, 60, 2.5;
    // Share (1/128) of the way from the depth of the test to the node's own at
    // which the hash table hears of a cut by the null move.
    null_told = 64, 0, 128, 7.0;
    // A node at beta or above with nothing hanging: a ply less from this depth.
    calm_depth = 5, 2, 16, 0.5;
    calm_lead = 0, -100, 300, 4.0;
    // ProbCut: a capture that beats beta by this much at reduced depth.
    probcut_depth = 4, 1, 8, 0.5;
    // Plies its search is shallower than the node.
    probcut_less = 4, 1, 8, 0.4;
    probcut_margin = 172, 40, 400, 14.0;
    probcut_better = 30, 0, 150, 8.0;

    // ----- Quiescence -----
    // A hash score of at least this depth that comes so near to beta, or to
    // alpha, is an answer.
    qs_near_depth = 2, 1, 8, 0.4;
    qs_near_beta = 12, 0, 80, 2.0;
    qs_near_alpha = 13, 0, 80, 2.0;
    // Evasions tried before the quiet ones are left out, off the main line.
    qs_evasions = 1, 1, 6, 0.3;
    // Unless the best is this far below what the evaluation before the check promised.
    promise_evade = 50, 0, 400, 6.0;
    // A capture must reach alpha with this much to spare.
    qs_fut = 156, 30, 450, 12.0;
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
    path_one = 13, -64, 96, 16.0;
    path_two = -1, -64, 96, 16.0;
    // Effort spared, in 1/1024 ply: by the swing of the evaluation over the
    // last move (per 128 centipawns), by the men on the board, the plies from
    // the root and the place of the move that led here (per 8).
    eff_swing = 108, -2000, 2000, 140.0;
    eff_men = 41, -480, 640, 80.0;
    eff_ply = -164, -1000, 1000, 100.0;
    eff_place = 183, -1500, 1500, 150.0;
    // ... by how far the best move so far lies below alpha (per 128
    // centipawns), and at the root by how long the best move has stood.
    eff_short = -446, -2000, 2000, 140.0;
    eff_settled = 58, -1500, 1500, 70.0;
    // Late moves tried, by the trend of the evaluation; the futility of quiets
    // by the trend and by the men on the board.
    lmp_trend = -9, -100, 100, 6.0;
    fut_trend = 118, -300, 300, 30.0;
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
    nmp_doubt = 34, -200, 256, 16.0;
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

    // ----- Several facts at once (night four, FourPairs) -----
    // Our count: 6.5 million decisions of the engine in 104 games against itself (0.4,
    // 1 and 3 million nodes a move), each tried again at other depths in a copy of the
    // process and judged two plies deeper. Combinations of two and three of 150 facts
    // were looked for in one half of the first 48 games and read in the other half;
    // the figures here are those of later games, which had no part in the choice.
    // "Price": wrong answers for the nodes they save, 1 for what a ply more or less
    // of an average late look at the same depth costs. A cut below 1 is a good one, a
    // look above 1 too. "Without": the price where that fact alone does not hold
    // (this one from the first 48 games).
    //
    // Up to nine plies from the leaves a lead of any size cuts if their move stood
    // eighth or later in its list, our evaluation rises and nothing cheaper attacks a
    // piece of ours: 0.46 +/- 0.05 (at any depth).
    // (Without the first 6.4, without the second 0.7, without the third 0.6.)
    // (Like idea: Incipit, Stockfish, Koivisto, RubiChess.)
    f_c4_late_rising = 0, 0, 1;
    // The same in the first six plies for replies to a move of the principal
    // variation, now or before, where the evaluation has risen by more than 50:
    // 0.23 +/- 0.09. (After other moves 1.2, rising by less 0.5, further from the root 1.0.)
    f_c4_near_line = 0, 0, 1;

    // ----- The fourth night: what is known before the search (FourHash) -----
    // Counted in our own games, a million nodes a move, table kept: 490 million nodes,
    // the samples judged by a search four plies deeper from an empty table, the main
    // counts once more by one eight plies deeper. What `f_t_near_hash` lives on: "at
    // least" is a move found, "at most" only that none was. Near the window the first is
    // right in 69% of the cases where quiescence says otherwise, the second in 42%. And 8%
    // of all nodes ask what this very search has answered already.
    //
    // The table is told the whole of a score above beta from depth 6 on; pulled towards
    // beta is only what goes up to the parent, now from the table too. The whole serves
    // the windows to come. From leads of 6 on, a search four plies deeper falls below it
    // in 2 to 8%, below the pulled one in 0 to 7%. (`f_h4_whole_least` does so at every
    // depth; `f_z_high_pull` handed it up, and lost.)
    // (Like idea: Pawnocchio, Triumviratus.)
    f_h4_whole_deep = 0, 0, 1;
    // The path expects a cut and the evaluation stands at beta, but a shallower search left
    // an "at most" within 20 below alpha: a ply more. 7% of the answers change, a node spent
    // there puts three times as many right as one at other nodes with an "at most".
    // (Late moves by how far below alpha that "at most" lies: counted, nothing in it.)
    f_h4_contested = 0, 0, 1;

    // ----- The fourth round: what the game has shown (`story.rs`) -----
    // Counts: 52,000 of our own finished games at 10+0.1 (6.7 million scores with the
    // result), and 132 of them thought through again move by move with 400,000 and
    // 1,200,000 nodes (174 million first looks at late moves). "Ratio": how often such
    // a look beats alpha, over how often others with the same depth, node, history and
    // evaluations do. How a score came about says nothing in the results: not its
    // trend, nor how long a lead has stood.
    // A position that stood on the board before the root, and is no draw yet, is worth
    // Twenty half-moves without a pawn move or capture at the root, and the last four
    // scores within 20: as long as neither comes, the evaluation counts 27/32. A lead
    // was worth 0.81 to 0.86 there if a quiet move followed, 0.9 to 1 after a pawn move.
    // (`f_fade` and `f_s_locked` ask for the counter in the tree, not for the game.)
    // (Like idea: Stockfish, Obsidian, Berserk, PlentyChess and others.)
    f_v4_stood = 0, 0, 1;
    // Clock: half the time where the last four searches came to scores within 8 of
    // level. Three times the nodes changed the move there 0.47 (+/- 0.17) times as often
    // as the clock's own facts promise, and won 0.04 thousandths, not 0.24 (14,500
    // searches in 236 games). A tenth of all moves. (Overlaps with `f_r3_still`.)
    f_v4_clock_level = 0, 0, 1;
    // Clock: a quarter more time where the score is 4 or more below that of our last
    // search, a fifth less where it is as much above. In the same count three times the
    // nodes changed the move 1.10 and 0.85 times as often as promised, and won 1.2 and
    // 0.7 times as much. (That a falling score deserves time is an old, common idea.)
    // (Like idea: Stockfish, Obsidian, Integral, Reckless and others.)
    f_v4_clock_fall = 0, 0, 1;

    // ----- The fourth night: work that decides nothing (FourWork) -----
    // Counted on 1,360 positions of our own games. "Wrong" is against a search of the
    // node three plies deeper, from an empty table and without the null move, ProbCut and
    // reverse futility there. In plain nodes of eight plies and more a ply less saves
    // four nodes of a hundred for every 20 answers in a million nodes that it changes;
    // each rule below that takes a ply does so where it changes about half as many.
    //
    // A null move that cuts at depth 14 and more is not confirmed by a search without
    // one: of 250,000 that did 99.98% held, with one piece left as with five.
    // (With one piece left it is confirmed all the same: a win by zugzwang stayed hidden
    // for good without that.)
    // (Like idea: Ethereal, Obsidian, Weiss, Koivisto, Clover.)
    f_w4_no_confirm = 0, 0, 1;
    // The exchange is not asked of a quiet that goes to a square nothing attacks: it
    // holds in 99.7% of 28 million cases, two thirds of all quiets.
    // (Like idea: Caissa, Hobbes, Triumviratus.)
    f_w4_empty_square = 0, 0, 1;
    // With half a pawn to spare the null move is looked at a ply shallower.
    // (Like idea: Stockfish.)
    f_w4_null_short = 0, 0, 1;
    // ProbCut's second look, a twelfth of all nodes, says yes to quiescence in 98%: half
    // of its depth is enough.
    // (Like idea: Reckless, Viridithas, Stockfish.)
    f_w4_prob_short = 0, 0, 1;
    // No depth for a hash move that stands alone where the evaluation is half a pawn
    // and more above beta and a cut is expected: the node cuts anyway (97%).
    f_w4_sure_alone = 0, 0, 1;
    // `f_s_high_calm` taken further, each a ply less where nothing hangs: half a pawn
    // above beta with three or four plies left, ...
    // (Like idea: Stockfish, Stormphrax, Hobbes, GaiaChess.)
    f_w4_calm_near = 0, 0, 1;
    // ... another one from eight plies on, three quarters of a pawn above, ...
    // (Like idea: Stockfish, Stormphrax, Hobbes, GaiaChess.)
    f_w4_calm_far = 0, 0, 1;
    // ... and half a pawn above where the node bears the mark of a former principal
    // variation, which that rule passes over.
    // (Like idea: Stockfish, Stormphrax, Hobbes, GaiaChess.)
    f_w4_calm_marked = 0, 0, 1;
    // A ply less, from eight on, in check where a cut is expected, ...
    f_w4_check_cut = 0, 0, 1;
    // ... and where a cut is expected that the table has from one to three plies less.
    // (Like idea: Viridithas, Stockfish.)
    f_w4_cut_again = 0, 0, 1;

    // ----- The fourth night: old parts taken out (FourOld) -----
    // The search was written as a whole on 22 December and proved as a whole; most of
    // its parts never had to show what they are worth. Each of these switches takes out
    // exactly one. Counted on 269 positions of our own games, a million nodes each, 77 of
    // them kept aside for the last check: at a node where the part acts the process is
    // copied, once as it is, once without the part, once a judge three plies deeper from
    // an empty table that leaves this node by no early exit. "Right" and "wrong": the two
    // answers differ, and the judge sides with the one without the part, or with the part.
    // "Tree": nodes to depth 15 on 300 positions, +/- 3.6%.
    //
    // OLD RULE OFF: where the evaluation does not rise only half as many late quiets are
    // tried. Without that: 46 right, 14 wrong, nearly all at the last two plies. Tree +1%.
    // (`f_c_count_check`, one of the 36, took it out in check.)
    // (Like idea: Starzix, Stockfish.)
    f_y4_falling_count = 0, 0, 1;
    // OLD RULE OFF: a node of the principal variation without a hash move is searched a
    // ply shallower. At full depth its score is 2.7 +/- 0.5 centipawns nearer the judge's;
    // a ply more where there is a hash move brings 0.5 at many times the nodes. Tree +6%.
    // (`f_v_confirm` kept the ply only where every move had failed before: 1.9 there,
    // 3.0 at the others.)
    // (Like idea: Viridithas.)
    f_y4_main_blind = 0, 0, 1;
    // OLD RULE OFF: after three captures quiescence tries only those that take back and
    // promotions. All that lose nothing: 145 right, 26 wrong. Tree +1%.
    f_y4_leaf_count = 0, 0, 1;
    // OLD RULE OFF: if we stood in check two plies ago, the trend of the evaluation is
    // read against that of four plies ago. Not known instead, as at the start of a game:
    // 5 right, 0 wrong. Tree +4%.
    // (Like idea: older Stockfish, Berserk.)
    f_y4_trend_two = 0, 0, 1;
    // OLD RULE OFF: the first move of a node without a hash move loses a ply if 3.3 plies
    // of reasons speak against it. But nothing better is known: 24 right, 13 wrong. Tree +1%.
    f_y4_first_whole = 0, 0, 1;
    // OLD RULE OFF: in check late moves lose 1.2 plies for an evaluation that does not
    // rise, and get 0.4 back for the check. No evaluation is known there, so neither:
    // 3 right, 1 wrong. Tree +4%.
    // (Like idea: older Stockfish.)
    f_y4_check_trend = 0, 0, 1;
    // OLD RULE OFF: a hash move far above all others is extended by a third ply. By one
    // and one more at most: 38 right, 24 wrong. Tree -6%.
    // (Like idea: older Stockfish, Hobbes, Gaia, Viridithas, Incipit.)
    f_y4_third_ply = 0, 0, 1;
    // OLD RULE OFF: the more the evaluation was corrected here, the longer the extension
    // of a lone hash move. 15 right, 18 wrong. Tree -5%. (`f_z_doubt_margin` took this
    // out together with the margins of futility and reverse futility, and lost.)
    f_y4_alone_doubt = 0, 0, 1;
    // OLD RULE OFF: at a node once on a principal variation late moves get a third of a
    // ply back if the hash score lies above alpha. 5 right, 8 wrong. Tree -5%.
    f_y4_mark_score = 0, 0, 1;
    // OLD RULE OFF: there late moves also get back a quarter of all they were spared.
    // 15 right, 5 wrong. Tree -8%. (`f_d3_worn_mark` takes a ply off instead.)
    f_y4_mark_share = 0, 0, 1;
    // OLD RULE OFF: the null move is tried only where a cut is expected. Wherever the
    // evaluation reaches beta: 30 right, 35 wrong. Tree -1%.
    f_y4_pass_all = 0, 0, 1;
    // OLD RULE OFF: the histories of moves after moves have two tables, one after quiet
    // moves and one after captures. With one the tree is as large (+0.1%).
    f_y4_one_table = 0, 0, 1;
    // OLD RULE OFF: a cutoff that the evaluation did not foresee teaches as if from a ply
    // deeper. Tree without it -2%.
    f_y4_foreseen = 0, 0, 1;
    // OLD RULE OFF: the second root move has no reduced look, whatever speaks against it.
    // Tree +0.1%. (`f_r3_rival` says which move stands there.)
    f_y4_root_second = 0, 0, 1;
    // OLD RULE OFF: what a quiet move saves or leaves hanging moves its depth, by two
    // thirds of a ply for a queen. In 3,071 cases one answer changed, for the worse. The
    // order of moves and the exchange test know it already. Tree -0.3%.
    f_y4_danger = 0, 0, 1;

    // ----- The fourth round: the end of a line (`f_q4_*`, FourQs) -----
    // Counted on 419 of our own games that had no part in choosing the rules, at
    // 1,000,000 nodes a move: 3.5 million nodes with 0 to 4 plies left, each searched
    // with and without the rule, and where the answers part a search eight plies
    // deeper from an empty table. "Net" is right less wrong answers in 10,000 nodes
    // with 1 to 4 plies left, less what the nodes would have bought as a ply more.
    // (No measure of Elo: it finds `f_qs_recapture` good and `f_t_bite` bad, as the
    // games did, but it finds `f_t_near_hash` bad, the best rule of all.)
    // In check, one quiet evasion more where the path expects this side to find a
    // move: 67% of the answers it changes come right. Net +0.56 +/- 0.25.
    f_q4_evade_hoped = 0, 0, 1;
    // One quiet evasion more against quiescence's own quiet check: a check that works
    // only because we look at so few answers proves nothing. Net +0.42 +/- 0.25.
    f_q4_evade_own = 0, 0, 1;
    // A capture led into quiescence, a cut was expected, the evaluation lies at most
    // 30 below alpha, and the answer is no: a real ply, once on a path. (Of quiet
    // moves the node before asks so itself, `f_l_confirm`.) Net +0.22 +/- 0.20.
    // (Like idea: Incipit, older Reckless.)
    f_q4_trade_ply = 0, 0, 1;
    // After such a capture, whatever was expected, the best sound quiet move behind the
    // captures: four in five of the wrong "no" have a quiet answer. Net +0.64 +/- 0.35.
    f_q4_trade_quiet = 0, 0, 1;
    // The quiet check of `f_t_check` also where a capture of the search led into
    // quiescence, not only after quiet moves. Net +0.24 +/- 0.29.
    // (Like idea: older Stockfish, Obsidian, Berserk.)
    f_q4_trade_check = 0, 0, 1;
    // The table answers no with what quiescence said before, a cut is expected and the
    // evaluation lies at most 30 below alpha: a real ply. Net +0.19 +/- 0.13.
    // (Like idea: older Reckless, Incipit.)
    f_q4_old_no = 0, 0, 1;
    // The quiet check only where a cut is expected. Elsewhere the "yes" it brings are
    // seldom right, and they cost 1.5% of the nodes. Net +0.98 +/- 0.43.
    f_q4_check_hoped = 0, 0, 1;
    // At the first node of quiescence, where no cut is expected, the evaluation counts
    // 10 less: a wrong "no" is asked again by the node before, a wrong "yes" never.
    // (10 more lost 10.0 +/- 3.8 on the games that chose the rule.) Not below a second
    // look of `f_l_confirm`, or level endings go on without end. Net +3.05 +/- 1.05.
    f_q4_pat_unhoped = 0, 0, 1;
    // `f_l_confirm` asks again only up to 10 above alpha, not 20, where the cut was
    // expected: 2.7% fewer nodes, 1.5 to 2.8 more wrong answers in
    // 10,000. Net +0.53 +/- 0.49.
    // (Like idea: Incipit.)
    f_q4_confirm_less = 0, 0, 1;
    // "At least" from quiescence moves the evaluation the whole way if a move made it,
    // half the way (`f_n_half_trust`) if the side stood pat. `f_a3_half_upper` holds
    // this one. Net +0.17 +/- 0.12.
    f_q4_shown = 0, 0, 1;
    // Quiescence leaves an entry of a real search in the table: today it overwrites one
    // of one to three plies at 1.5% of its nodes. (Not in the count above, which
    // stores nothing: 3.5 +/- 5.4% fewer nodes to depth 14.)
    // (Like idea: Altair.)
    f_q4_spare_table = 0, 0, 1;

    // ----- Round four: what the search learns while it runs (FourLearn) -----
    // Our count: searches of 1,000,000 nodes a move through our own games, tables kept;
    // at nodes drawn by lot every move was asked by a search a ply deeper, in a copy of
    // the process, whether it beats beta. Forms from half of the games, read again on 22
    // of the others; nodes that the hash move solves are left out. "Error" is that of
    // foretelling which of two moves is the good one.
    // Each entry of the quiets' five tables remembers, in its lowest bit, whether its
    // last lesson was praise, and counts 1,300 more or less for it: beside a slow memory
    // a quick one. (Error -0.6 +/- 0.5%, in every table the same way.)
    f_u4_last_word = 0, 0, 1;
    // The same for captures, 1,500. (-1.3 +/- 1.4%.)
    f_u4_capture_word = 0, 0, 1;
    // How deep a late quiet is looked at goes by its history beside the mean of the
    // node's quiets, not beside zero. Where the first three have failed, a history as
    // good as that of the others promises nothing: own +0.61 +/- 0.16, the others'
    // -0.50 +/- 0.18. (`f_m3_level` takes off one level for the whole search.)
    f_u4_class = 0, 0, 1;
    // A quiet that failed by 20 or less is blamed half, one that failed by 40 or more
    // half as much again: the narrower the last failure, the oftener the move is good
    // the next time, step by step up to 40.
    f_u4_narrow = 0, 0, 1;
    // The best quiet of a node with an exact score is praised like one that cuts. (Two
    // to four thousand in a million nodes; two in three are the best again when the
    // node is searched deeper.)
    // (Like idea: Stockfish, Reckless, Stormphrax, Viridithas, Cinder, Triumviratus,
    // Altair.)
    f_u4_line = 0, 0, 1;
    // A capture, third or later in its list, that no reply answers where one was
    // expected is praised as a quiet is. (Too rare to count its truth: +0.65 +/- 0.97.)
    // (Like idea: Stockfish, Reckless, Stormphrax, Gaia, Triumviratus.)
    f_u4_unanswered = 0, 0, 1;
    // A quiet that cuts as the first move earns a quarter less, a later one half more.
    // (What was praised from further back is good more often the next time.)
    // (Like idea: Stockfish, Stormphrax, Gaia, Triumviratus, Hobbes.)
    f_u4_later_cut = 0, 0, 1;
    // The swing of the evaluation after a quiet teaches the table of answers to the last
    // move too, from the middling swing on. (Error -0.6 +/- 0.2%.)
    // (Like idea: Stockfish, Obsidian, Triumviratus.)
    f_u4_swing_reply = 0, 0, 1;
    // Captures are remembered as answers to the last move and to the one before, as
    // quiets are, and this counts more than their own table. (Error -11 +/- 4%.)
    f_u4_capture_reply = 0, 0, 1;
    // In check the from-to table hardly counts, the answers two and four plies back count
    // more. (Its weight there: -0.08 +/- 0.19, elsewhere +0.64 +/- 0.08. Error in check
    // -3.6 +/- 1.8%.)
    // (Like idea: Stockfish, Triumviratus.)
    f_u4_evasion = 0, 0, 1;
    // A deep result corrects the evaluation no more than twice as strongly as a shallow
    // one, that one twice as strongly as today: corrections taught last at depth 1 are
    // right by 0.55, at 8 and more by 0.01.
    f_u4_corr_even = 0, 0, 1;

    // ----- Round four: what an exchange wins and no evaluation says (FourSwap) -----
    // Counted on nodes of our own games at 0.3 to 1.5 million nodes a move, each asked
    // again in a copy of the process; the figures are those of later games, in which no
    // rule was looked for. The network was taught on positions where nothing hangs. Where
    // the side to move wins a piece at once by an exchange, its evaluation lies below a
    // search of five to eight plies: by 166 for the exchange, 282 for a piece, 366 to 447
    // for more, by 24 where nothing is to be won. What it leaves out ("the prize") is three
    // quarters of what is won, less 30; with it added the spread of the error falls from
    // 152 to 114. What the OTHER side would win if it were its turn says nothing: the side
    // to move can still see to it.
    //
    // The depth of a late quiet move goes by the evaluation after it: less the prize the
    // opponent then has. At the same evaluation such moves beat alpha far less often: from
    // alpha to 60 above it in 18% where no piece hangs after them, in 2% where one does.
    // Asked from 60 below alpha up; all of those get back the mean, 12.
    // (Like idea: Incipit, Coda, Triumviratus, Hobbes.)
    f_g4_after = 0, 0, 1;
    // The same for late captures, most of which are taken back: the bare evaluation stands
    // between the two takes and gives them depth for it. Of 9,200 that it puts above
    // alpha - 60 and the right count more than 100 below alpha 0.7% beat it. All captures
    // get back the mean, 112.
    // (Like idea: Incipit, Coda, Hobbes, Clover.)
    f_g4_after_capture = 0, 0, 1;
    // A ply less for a late quiet move where a piece could be won at once: the takes came
    // before it and were not enough. A ply more mends a fifth of what it does at other late
    // looks for the same nodes, a ply less spoils nothing that counts (0.00 +/- 0.23, 1.5).
    f_g4_forgone = 0, 0, 1;
    // Whether and how fast the evaluation rises, and what the last move did to it, with the
    // prizes of both sides counted in: a man taken that hung before is no swing. They move
    // the margins, and give or take a ply after a late move. Where only this says that we
    // rise, 85 of 100 nodes beat alpha from an evaluation 70 below it. (From depth 3 on.)
    f_g4_swing = 0, 0, 1;
    // The lesson of a quiet move from the swing of the evaluation: before it is praised, a
    // piece it leaves hanging counts against it. (With that in all lessons they go with
    // what the move was worth by 0.78, today's by 0.69.)
    f_g4_lesson = 0, 0, 1;
    // The same lesson for captures, half as loud. They had none, for the bare swing says
    // less of them, 0.59; with the prize of taking back it is 0.74.
    f_g4_lesson_capture = 0, 0, 1;
    // Reverse futility with 4 to 8 plies left, where a cut is expected: a lead that reaches
    // the margin only with the prize cuts too. Of 5,979 such cuts 0.7% are wrong, of the
    // nodes left under the margin with nothing to win 3.3%.
    // (Like idea: Pawnocchio, Koivisto.)
    f_g4_lead = 0, 0, 1;
    // No null move where the opponent then wins a piece worth 150 more than the lead: it
    // cut in 58 of 2,229. His capture is the threat, as if the null move had shown it.
    // (Like idea: Berserk, Clover, RubiChess, Koivisto, Coda.)
    f_g4_null_known = 0, 0, 1;
    // An exchange begun by a man that uncovers a check: only the king may take back. One
    // in 750 of the quiets left out for what they lose, but 22% of them beat alpha: one in
    // twenty of the good moves among them.
    // (Like idea: Stockfish.)
    f_g4_uncover = 0, 0, 1;
    // A move that loses its man on the square is not left out if whoever takes it leaves us
    // an exchange elsewhere that makes up for it: he had two duties, or a line opens. 7% of
    // the quiets and 3% of the captures left out, and half and two thirds of the good ones.
    // (Like idea: Stockfish.)
    f_g4_amends = 0, 0, 1;
    // The same for a losing capture in quiescence, up to 50 below alpha: 56 right answers
    // for a thousand nodes, other losing captures 17, equal trades 87.
    // (Like idea: Stockfish.)
    f_g4_qs_amends = 0, 0, 1;

    // ----- The fourth round: ten plies left and more (LongAuthor) -----
    // Counted in 100 searches of 6 million nodes from 34 games of our own, on 0.3.1 with the
    // six rules of the second night (and before that in 64 searches of 25 games on 0.3.0):
    // verdicts at nodes with ten plies left and more, drawn evenly, each judged by an empty
    // worker with an open window and ten times the nodes. Bands of plies left: 10-12, 13-15,
    // 16-19, 20 and more; no rule reaches a band without cases of its own. "Acts" is per
    // search of 1.5 million nodes (some 95,000, 44,000, 19,000 and 4,400 late moves there, by
    // band); at 20+0.2, some 500,000 nodes, it is a third of that and from 16 on a sixth.
    // Null moves, multi-cuts, cuts by evaluation, ProbCut and moves left out are right there
    // (0 wrong of 630 at the first count) and cost little. What is wrong is a late move that
    // beats alpha where no cut was expected, and a node that fails where one was.
    //
    // Where no cut is expected a late move that beats alpha is wrong in 231 of 482 / 128 of
    // 277 / 46 of 97 / 21 of 37 cases by band; where one is expected, in a quarter. It is
    // asked again a ply deeper: at 10-12 always, at 13-15 where the table knew nothing of
    // the node within four plies. (From 16 on the price is no longer worth it.)
    // Acts 190 times, 6% of all nodes, and takes back 44 verdicts.
    // (Like idea: Stockfish, Caissa and others.)
    f_p4_again = 0, 0, 1;
    // Beside `f_p4_again` a second ply at 10-12 (alone it gives the first one there): it
    // mends 2,130 points of winning chance a search for 300,000 of 6 million nodes, one ply
    // 1,680 for 190,000.
    // (Like idea: Stockfish 16, Hobbes, Pawnocchio, GaiaChess.)
    f_p4_again_twice = 0, 0, 1;
    // Where no cut is expected and the table holds the node 25 or more below alpha, from
    // however shallow a search, the whole node is a ply shallower, from 10 to 19: it was
    // wrong in 28 of 1087 / 10 of 473 / 2 of 125, others in 156 of 1054 / 75 of 629 / 13 of
    // 253. (From 20 on 3 of 68 on both bases: left alone.)
    // Acts 2,130 / 700 / 216 times, at a fifth of all nodes from ten plies on.
    // (Like idea: Clover, Reckless, Coda, GaiaChess.)
    f_p4_known_low = 0, 0, 1;
    // The same where the evaluation lies far below alpha: 150 at 13-15 (9 wrong of 491,
    // others 76 of 611), 75 at 16-19 (2 of 197, others 13 of 181). Acts 677 / 321 times, at
    // 503 / 173 of them beside `f_p4_known_low`: the node is one ply shallower, not two.
    // (Like idea: Clover, Koivisto, Stockfish, Reckless.)
    f_p4_behind = 0, 0, 1;
    // A second set of quiet histories that only nodes with eight plies left and more teach;
    // from 10 on it has a say beside the ordinary ones, half as loud. It looks 0.13 plies
    // deeper at the looks that were wrong than at the right ones at 10-12 [0.01, 0.28] and
    // 0.55 from 13 on [0.30, 0.85] (0.38 and 0.63 at the first count). In place of half of
    // the ordinary ones, as it stood, -0.10 and -0.03: those tell as much. (Not for the
    // order of moves: by it the quiet that cut stood first less often up to 15 plies left.)
    // Changes the depth by half a ply and more at 39% of those looks: in a search of 500,000
    // nodes 6,900 times less and 11,200 times more.
    f_p4_deep_history = 0, 0, 1;
    // What the evaluation says after the move counts three times as much, by at most a ply:
    // 150 and more below alpha 4 looks of 2036 were wrong (2 of 1008 / 2 of 705 / 0 of 235 /
    // 0 of 88), from 60 below on up 235 of 3792 / 57 of 1234 / 15 of 279 / 0 of 39. Two of
    // three looks have half a ply less and more, one of 33 has half a ply more.
    // (Like idea: Coda, Incipit.)
    f_p4_after = 0, 0, 1;
    // Where a cut is expected late moves get a ply of the two back that they lose for it:
    // failed looks are wrong there in 102 of 1436 / 26 of 417 / 5 of 74 / 0 of 17, elsewhere
    // in 185 of 7564 / 46 of 3183 / 11 of 826 / 0 of 183. (A deeper look mends 30% of the
    // wrong ones at 10-12, 60% from 13 on.) Acts on 17,000 looks, one of nine; at a fifth
    // of them `f_s_high_calm` has taken a ply from the whole node.
    // (Like idea: GaiaChess, Triumviratus.)
    f_p4_cut = 0, 0, 1;
    // From the thirteenth move on half a ply less: 71 wrong of 3450 / 12 of 1597 / 3 of 446 /
    // 0 of 131, moves before it 216 of 5550 / 60 of 2003 / 13 of 454 / 0 of 69. Acts on
    // 98,000 looks, three of five.
    f_p4_number = 0, 0, 1;
    // Late moves where no cut is expected: half a ply less at 16-19 (11 wrong of 826), a ply
    // less from 20 on (0 of 183). A million nodes there lose an eighth and less of the points
    // that they lose at 10-12. Acts on 18,600 looks, on 3,000 in searches of 500,000 nodes:
    // the one rule here that a longer clock would show better.
    // (Like idea: Stockfish, Coda, Triumviratus.)
    f_p4_tall = 0, 0, 1;

    // ----- Round four: which moves deserve more depth (`f_i4_*`, FourSing) -----
    // With at most twelve plies left the test of the hash move against the others is asked
    // too where the table's "at least" is four plies and more behind, if it is as deep as
    // the look of the test, ...
    // (Like idea: Stormphrax, Halogen, PlentyChess, Incipit, Quanticade.)
    f_i4_older_proof = 0, 0, 1;
    // ... and if it is not.
    // (Like idea: Quanticade, Incipit.)
    f_i4_thin_proof = 0, 0, 1;
    // The test already with three or four plies left, where the table promises beta.
    // (Like idea: Stockfish, Caissa.)
    f_i4_early_test = 0, 0, 1;
    // The last ply of a line off the principal variation becomes two where the evaluation
    // lies less than 25 above beta; once on a path.
    // (Like idea: Incipit.)
    f_i4_slim_lead = 0, 0, 1;
    // Off the principal variation the first move of a node gets a ply more if it was not
    // tested, for one or more of these reasons. With two to four plies left: the
    // evaluation lies at most 50 below beta.
    // (Like idea: Koivisto, Triumviratus, Hobbes, Quanticade, Stormphrax, Reckless.)
    f_i4_close_call = 0, 0, 1;
    // With three to eight: the move is a check that loses nothing.
    // (Like idea: Stockfish, Koivisto.)
    f_i4_first_check = 0, 0, 1;
    // With nine and more: two attacked pieces of ours have a single guard each.
    f_i4_two_held = 0, 0, 1;
    // From three on: it answers a check, there are two answers at most, and a cut is
    // expected.
    // (Like idea: Stockfish, Viridithas.)
    f_i4_two_answers = 0, 0, 1;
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
