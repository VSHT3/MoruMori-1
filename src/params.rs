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
    // Those worths by the men from deeper games, and half the way there. Both on is
    // the same as `f_w6_deep` alone: it wins, and `f_w6_half` then changes nothing.
    f_w6_deep = 0, 0, 1;
    f_w6_half = 0, 0, 1;
    worth_seventh = 871, 400, 1300, 20.0;
    // Centipawns for king and rook at home, by wing: they may still castle, or no
    // longer (`f_t5_rights`).
    rights_short = 4, -40, 40;
    rights_long = 2, -40, 40;
    rights_short_lost = -22, -80, 40;
    rights_long_lost = -13, -80, 40;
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

    // ----- Rules on trial, round six: what a long search knows and a short one does not -----
    // Counted on positions of our own games at 60+0.6, tables warm from the moves before, one
    // thread: 134 searches of 100,000 nodes and 75 of 1,000,000. At cases drawn by lot the
    // process was copied: once as it is, once the other way, once a search four plies deeper as
    // the judge. Of two figures the first is from the small searches.
    //
    // Of two results of one position the one two plies deeper and more stays in the table,
    // whatever each of them says, but at most fifteen times running: what cannot answer
    // must not keep the answers out for ever. The newer best move goes to it all the same.
    // What is asked of a position and what is found there was written down in stretches of
    // our games (218 at 100,000 nodes a move, 100 at 1,000,000), and the rules played side by
    // side on it, by the nodes that a search as deep takes on average. Of what the askers
    // would cost the newest result alone spares 12.7 and 12.5%, today's rule 13.4 and 13.5,
    // the deeper by one or two plies 13.5 and 13.7, by three or six less; staying three
    // times costs 0.05 of that, fifteen times nothing. Without an end to it locked endings
    // took five times the nodes and more in 12 of 645 cases, with it in none, today in 2
    // (counted with the searches before, below).
    // (Moves, evaluations and what the test of the hash move asks were not counted.)
    f_k6_deeper = 0, 0, 1;
    // The same, and results of the two searches before stay as well (acts whether the switch
    // above is on or not): 15.2 and 16.6%. From three searches ago nothing is won. In a game
    // 8 and 16% of all nodes ask what the last search knew and the first, shallow iterations
    // of this one have written over.
    f_k6_last_search = 0, 0, 1;
    // The table remembers how often in a row deeper searches of a node gave the same answer.
    // From twelve plies on late moves of a node that has failed low four times running lose
    // half a ply. A ply less changes 46 and 28 answers for a million nodes there, 344 and
    // 183 where it has failed low once or twice.
    // (Like idea: Reckless, Coda, Gaia, Clover.)
    f_k6_low = 0, 0, 1;
    // A late quiet after three failed moves, a cut expected, the evaluation 25 and more above
    // alpha: a ply back. (Found by FreeMind on another build.) Refused wrongly in 2.0 and
    // 3.1%, late quiets as a whole in 0.7 and 0.6%; a ply more mends 6,200 and 4,200 answers
    // for a million nodes, elsewhere 220 (few cases: both margins reach below zero).
    // (Like idea: Stockfish, Reckless, Triumviratus.)
    f_k6_lead = 0, 0, 1;
    // It is paid for here: no cut expected, the evaluation 75 and more below alpha, half a
    // ply less. Refused wrongly in 0.03 and 0.05%.
    // (Like idea: Clover, Stockfish, Reckless, Triumviratus, Koivisto.)
    f_k6_far = 0, 0, 1;

    // Tests only: the first helper overlooks a stop for this many milliseconds.
    smp_late = 0, 0, 10000;
    // An expected cut node without a hash move is searched a ply shallower.
    f_blind_ply = 1, 0, 1;
    // ----- What scales with the nodes of a search (DeepSearch) -----
    // Off at 0. Counted on our own positions with 20,000 to 8 million nodes a move, the
    // tables warm from the moves before.
    //
    // The next iteration goes two plies deeper where the last ply cost less than 0.4 times
    // the nodes before it. A further ply multiplies them by 1.67 at 20,000 nodes, 1.58 at
    // 100,000, 1.39 at 500,000 and 1.28 at 8 million, so in long searches most of an
    // iteration is the one before once more. Nodes to the same depth x0.80 [0.68, 0.94]
    // at 3 million; at 20,000 nodes it hardly acts.
    f_d5_stride = 0, 0, 1;
    // The history of captures is read against its running mean: it only climbs (mean of
    // the readings 4,164, 5,365, 6,211, 6,378 at 20,000, 100,000, 500,000, 2 million nodes),
    // and with it captures get more depth and are left out less.
    f_d5_capture_level = 0, 0, 1;
    // The margin by which the other moves have to fall short of the hash move stops
    // growing at depth 12: their scores move by 7 to 8 centipawns a ply at every depth from
    // 9 on, while the margin doubles.
    f_d5_bar = 0, 0, 1;
    // From depth 8 on a node whose table score, from at most four plies less, lies within
    // 5 of the window is treated like one of a former main line. Those marks thin out:
    // with 10 to 12 plies left 31, 26, 16 and 10% of the nodes have one.
    f_d5_contested = 0, 0, 1;
    // From depth 7 on a second look is not a ply shallower because the first beat the best
    // score by little. It is then wrong in 21 to 25% of 2,141 cases (a search four plies
    // deeper says), and the missing ply changes 411 more answers rightly than wrongly for a
    // million nodes with 10 to 12 plies left, 203 with 13 to 15 (a ply more for first moves:
    // 152 and 82). With 4 to 6 left it is worth nothing.
    f_d5_second = 0, 0, 1;
    // Idle lines keep the depth of their late piece moves (`eff_idle`) with sixteen men or fewer; from
    // twenty on nothing changes. With few men it strikes 5.8% of the late quiet moves, with more than 25
    // men 0.6%. From endings at 60,000 nodes a move +2.1 +/- 2.3 Elo (EXPERIMENTS.md).
    f_z_idle = 0, 0, 1;
    // ----- Third round: the last three plies and quiescence (`f_l3_*`) -----
    // Counts: 37,000 verdicts with 0 to 3 plies left, from 51 of our own games at
    // 300,000 nodes a move, asked again of a search to depth 8 or more. "Wrong" is
    // the other side of beta. "Loss" is in points of winning chance.
    // Quiescence that the search enters after a quiet move, with the evaluation at
    // most 30 below alpha, tries one quiet move once the captures are used up: the
    // best by a good history. 36% of these answers are wrong, and that one move is
    // the right one in 13%; a late quiet one ply earlier is in 1 to 2%.
    // (Not where three captures were tried before it.)
    f_l3_quiet = 0, 0, 1;
    // ... and, up to 60 below, the best quiet that attacks a dearer piece from a
    // square where nothing cheaper hits it: right in 14%, and the dearest misses.
    f_l3_quiet_point = 0, 0, 1;
    // The safe half: a quiet move of quiescence that beats alpha has to do it
    // against a search of one ply too, once on a path, for there the opponent has
    // quiet answers. Acts on the quiet check of `f_t_check` as well.
    f_l3_quiet_proof = 0, 0, 1;
    // One quiet move by history also where the opponent has just taken back what the
    // search's last move took: of the captures refuted wrongly there, three in ten
    // of the loss is a quiet move that quiescence does not look at.
    f_l3_after_trade = 0, 0, 1;
    // Bishop takes guarded knight is an even trade in quiescence, not a loss of 10:
    // 22 of 25 captures left out wrongly for losing in the exchange were this one.
    // (A limit of -50 for all, which is nearly the same, read +0.3 +/- 5.5 in the
    // old search. Equal values for the two are common.)
    // (Like idea: Alexandria, Koivisto, Weiss, Coda.)
    f_l3_even_trade = 0, 0, 1;
    // A capture in quiescence that refutes the first move of the node before by no
    // more than 20 is asked again with a ply: 37% wrong, and the dearest of all cuts.
    // (Like idea: Incipit.)
    f_l3_narrow_capture = 0, 0, 1;
    // `f_t_near_hash` (and `f_t3_near_sides`) only where the node before did not
    // expect the opposite:
    // against its expectation 56% of those answers are wrong, with it 23%.
    f_l3_near_doubt = 0, 0, 1;
    // Up to two plies from the leaves, where a cut is expected, a quiet that attacks
    // a dearer piece from a safe square is not left out for coming late: it is the
    // right move three times as often as the others left out there.
    // (Like idea: Koivisto.)
    f_l3_late_threat = 0, 0, 1;
    // The saving half: half as many quiets, up to three plies from the leaves,
    // against the first move of a node, where no cut is expected and the evaluation
    // lies 40 or more below alpha: one such node in 80 finds a quiet that cuts.
    // (Like idea: Quanticade.)
    f_l3_vain_quiets = 0, 0, 1;
    // Up to two plies from the leaves, where a cut is expected, a capture that wins a
    // piece in the exchange cuts unsearched, from 40 below beta on, if the opponent
    // threatens to win nothing: true in 99%, and the search is no surer. (Like idea:
    // Koivisto and Berserk ask for own threats when they leave a node early; form
    // and numbers are from our counts.)
    // (Like idea: Koivisto, Berserk.)
    f_l3_won_piece = 0, 0, 1;
    // Where the node before expects a cut, the evaluation in quiescence counts 15
    // more: of the positions up to 20 below beta there 65% are at beta or above,
    // where none is expected 35%.
    f_l3_expected = 0, 0, 1;
    // ----- The third round: how far to believe what is known already -----
    // Counted on 170 of our own games at 100,000 nodes a move (standing pat: 179 at
    // 40,000): at each place a search three plies deeper with an empty table was
    // the judge. "Loss" is winning chance, in points, where the verdict was wrong.
    // A hash bound that contradicts the evaluation is only a bound: the truth lies
    // beyond it, 1.4 to 2.2 times as far from the evaluation as "at least" says and
    // 1.1 to 1.8 times as far as "at most" from three plies on. The node's estimate
    // goes half as far again, for "at most" a quarter.
    f_t3_beyond = 0, 0, 1;
    // `f_t_near_hash` by side and depth. "At least" just below beta holds from one
    // ply on, and from seven within 20. "At most" just above alpha, against an
    // evaluation that reaches beta, loses more than quiescence does (2.1 against
    // 1.4) and settles nothing below seven plies.
    f_t3_near_sides = 0, 0, 1;
    // A quiet leaf up to 10 below beta (20 from the fifth move on) cuts by standing
    // pat where the quiet move into it was not the first of its list; where a
    // capture was, from the fifth on. Two in three are worth beta, quiescence says
    // so of one in three: loss 2.7, so 1.7 (difference 1.0 +/- 0.2).
    // (Like idea: Incipit.)
    f_t3_pat_place = 0, 0, 1;
    // A pair. Reverse futility asks five eighths of the lead where parent, network
    // and place agree (cut expected, the network alone at beta, not the first move
    // of its list): in 1,500 such nodes the search said the same but for 1%, ...
    // (Like idea, as far as the expected cut goes: Stockfish.)
    // (Like idea: Stockfish, Clover, Pawnocchio, Incipit.)
    f_t3_rfp_expected = 0, 0, 1;
    // ... and none is tried at the last ply where no cut is expected: a third of
    // those was wrong whatever the lead, of the others one in fifty.
    f_t3_rfp_unexpected = 0, 0, 1;
    // From depth 9 on no null move where the network itself lies below beta and
    // only corrections or a hash score reach it: 80% of those fail (others: 38%),
    // and of those that cut 12 to 34% are wrong (others: 1 to 3%).
    f_t3_null_raw = 0, 0, 1;
    // A late move into a position that the table holds as worth 50 less than
    // alpha, and 10 more for each ply it knows too little, fails without a look:
    // of 2,700 such looks (one in nine) one in 150 beat alpha.
    // (Like idea: Cinder, Ethereal, Coda, Stockfish.)
    f_t3_known_lost = 0, 0, 1;
    // Hopeless quiets off the principal variation: where the table holds a result of a ply
    // or more on this position, 60 more is asked. Of 3,400 quiets there that could hope
    // for up to 60 above alpha 1 in 5,000 beat it by weight; at unknown nodes 1 in 55.
    // (Like idea: Hobbes.)
    f_t3_hope_known = 0, 0, 1;
    // The evaluation after a late move, which says how deep it is looked at, is
    // sharpened by the hash bound of that position: it then foretells the
    // judge's verdict 5% better and that of the look 6%.
    f_t3_after_hash = 0, 0, 1;
    // Corrections past 45 centipawns count half as much again beyond that: the
    // tables end at their limits, and at 72 they were 20 +/- 5 too small, at 118
    // 33 +/- 6 and 43 +/- 8 (leaves, nodes); below 45 at most 8.
    f_t3_corr_far = 0, 0, 1;
    // The table by minor pieces and kings is read three times as strongly: beside
    // the others it said 2.2 +/- 0.5 times too little, all others about enough.
    f_t3_corr_minor = 0, 0, 1;
    // The mark of a former principal variation gives late moves too much depth: a
    // ply less off the variation, unless their move here stood third or later. Pays
    // 0.3 and 0.6 (0.4 and 0.8 by answers that moved the root score), and takes a
    // quarter of the nodes of late looks.
    // (Like idea: Stockfish 13 to 16, PlentyChess, Stormphrax.)
    f_d3_worn_mark = 0, 0, 1;
    // Depth for the choice of the move: late moves on lines that leave the last main
    // line within three plies get half a ply back, those further down it half a ply
    // less. Followed to the end of the iteration, an answer turned by one ply changes
    // the move to be played 1.6 times as often for the same nodes on the first (190
    // changes in all) and 0.6 times on the second, where it changes the score 1.8 times
    // as often. The games say which of the two counts.
    // (Like idea: Stockfish of early 2021.)
    f_d3_choice = 0, 0, 1;
    // Late looks near the leaves up to half a ply deeper, those with more than
    // seven plies left up to half a ply shallower: a root score that moves for it
    // costs fifteen to twenty times the nodes at ten plies that it costs at four.
    f_d3_tilt = 0, 0, 1;
    // On the principal variation and at the root: the two moves that were hardest to
    // refute at the last visit get a ply back, those not among the ten hardest lose
    // three quarters. One of the two takes over in 4.5% of all visits, each of the
    // moves past the tenth in 0.1%.
    // (Like idea: Triumviratus, Coda, Caissa.)
    f_d3_rivals = 0, 0, 1;
    // The first move, off the principal variation, gets half a ply more where the table's
    // entry is four plies shallower or more: two plies pay 1.4, one 1.5. (Known in public
    // engines the other way round: less depth for a node with so old an entry.)
    f_d3_old_answer = 0, 0, 1;
    // The first move, off the principal variation, by the sum that would spare a late move
    // depth: half a ply more where it speaks against the move, for more depth refutes such
    // a cut 1.8 times as often for the same nodes, and to pay for it a quarter less where
    // the sum speaks for the move by more than a ply (0.55).
    f_d3_against_odds = 0, 0, 1;
    // A late move that has worked in this iteration at another node of the same ply
    // gets half a ply back (pays 1.3 and 1.5), one that has failed there three
    // times and never worked half a ply less (pays 0.8).
    // (Like idea: killer moves; Berserk, Integral, Koivisto.)
    f_d3_cousins = 0, 0, 1;
    // ----- The third night: what the search learns, and in what order it tries -----
    // Our counts, from self-play at 400,000 nodes a move: 59,400 nodes at which a
    // copy of the process searched every move in full, and 192,000 late moves whose
    // first look had failed, looked at again a ply deeper and in full. "For its
    // nodes" is what that ply finds for each node it costs.
    // From depth 5 on a quiet that comes up is first asked for the evaluation after
    // it, which its search needs anyway. Where that lies more than 25 below alpha,
    // or the exchange takes the piece, it goes back in line by as much: six quiets at
    // most, and only where the node itself stands at alpha or above (elsewhere all
    // would go back). By count the first quiet cuts in 1 case of 100 where that
    // evaluation lies 75 below, in 7 of 10 where it lies 25 above.
    // (Like idea: Gaia.)
    f_m3_audition = 0, 0, 1;
    // The same at depth 3 and 4: half an evaluation a node more, for 64.3 good moves
    // in 100 nodes instead of 63.4.
    // (Like idea: Gaia.)
    f_m3_audition_low = 0, 0, 1;
    // A capture that loses nothing, but whose like has mostly failed, waits for two
    // quiets, and no longer: it cuts in 12 to 33 cases of 100, the first quiet in 37
    // (56 with a good history), the third in 19. (`f_r2_picker` puts the even ones
    // before all quiets; with this rule on it has nothing left to do.)
    // (Like idea: Weiss, Stockfish.)
    f_m3_capture_waits = 0, 0, 1;
    // The move that beat the hash move's bar in its last test comes first in the next
    // one (84 of 100 such tests end with the same move), and right after the hash
    // move where that fails: good in 36 cases of 100, the first quiet in 14.
    // (Old Stockfish kept these tests in the hash table, which does the first half.)
    // (Like idea: Stockfish 1.6 to 8.)
    f_m3_rival = 0, 0, 1;
    // A quiet that failed before the one that cut is blamed for the depth of the look
    // it had, not for that of the node (2.0 against 3.7 plies on average), a quarter
    // more in all, so that the sum of blame stays.
    // (Like idea: Clover, PlentyChess, Obsidian.)
    f_m3_fair_blame = 0, 0, 1;
    // The histories shall hold what the network cannot say: a quiet that cuts though
    // the evaluation after it lies below beta (one in four) earns half as much again,
    // one after which it lies more than 25 above (one in two) a quarter less, so that
    // the sum of the lessons stays.
    // (Like idea: Quanticade, Stormphrax, PlentyChess.)
    f_m3_unsaid = 0, 0, 1;
    // The first lesson of an empty history entry counts half. (Twice, `f_g_new`, lost
    // 3.4: one case is no rule. Together the two cancel out.)
    f_m3_first_lesson = 0, 0, 1;
    // What the evaluation after a move says, and what it does not see: half a
    // ply back for a late quiet after which it lies at most 40 below alpha, if nothing
    // of ours can be taken: a ply more finds two to four times as much there for its
    // nodes as elsewhere.
    // (Like idea: Incipit, Coda.)
    f_m3_near_safe = 0, 0, 1;
    // Up to depth 8 half a ply back for a late quiet that guards, blocks or hits what
    // refuted the first move, unless its history is bad: a ply more finds twice as
    // much there for its nodes.
    // (Like idea: Triumviratus, Stockfish 1 to 4.)
    f_m3_meets = 0, 0, 1;
    // A table of remedies, [the reply that refuted the first move][quiet]: what cut
    // and what failed after that reply was seen, wherever it was seen. It moves a
    // late quiet whose history is not bad by up to half a ply. (Once place and evaluation
    // are known it tells more of a late quiet's chance than all five histories together.)
    // (Like idea: Koivisto.)
    f_m3_remedies = 0, 0, 1;
    // A pair. The history of a late quiet counts half as much again for its depth: a
    // ply more finds four times as much for its nodes with a good history (above
    // 4,000) as with a bad one (below -4,000), so the good ones are due more, ...
    f_m3_louder = 0, 0, 1;
    // ... but from depth 8 on a good history earns no depth where the evaluation
    // after the move lies more than 75 below alpha: 28 of 22,000 were missed there.
    f_m3_good_history_only = 0, 0, 1;
    // The histories are read from their own running mean. It rises from 1,500 to 9,000
    // in the course of a game, which is worth two thirds of a ply for every late
    // quiet, though the same number promises less late in a game than early.
    // (Replaces the fixed lifts of `f_x_swing`, `f_x_surprise`, `f_r2_swing_level`.)
    f_m3_level = 0, 0, 1;
    // ----- The third round: the 36 chosen rules taken further (RulesAmplify) -----
    // Counted on our own games at 300,000 nodes a move. "Wrong": a search three
    // plies deeper says the other thing. "Success" of a late move: its first look
    // beats alpha, beside others looked at as deep at the same type of node.
    // OLD RULE OFF: a capture that cannot reach alpha with its victim is no longer
    // left out for that; the exchange test and quiescence judge it. By count no
    // node is saved by the rule (x0.97 +/- 0.05 to a depth without it).
    f_a3_no_capture_futility = 0, 0, 1;
    // OLD RULE OFF: the second look never goes a ply deeper than the node asks. That
    // ply went where the first look was clearest, and there the second is wrong
    // least often already (23% against 34%).
    f_a3_no_deeper = 0, 0, 1;
    // ONE OF THE 36 OFF (`f_c_count_quiets`, worth nothing in its second match): captures
    // searched before count among the late moves again. They do say something: after
    // two of them quiets succeed 0.6 times as often as others, after three 0.4.
    // (Like idea: Stockfish, Reckless, Ethereal.)
    f_a3_count_captures = 0, 0, 1;
    // OLD CONSTANTS OFF: ten of the 25 weights of the fourth tune, those that the tuner
    // left within two thirds of its own last step from zero.
    f_a3_few_terms = 0, 0, 1;
    // The evaluation after a move, which `f_r_expected` asks, for a new use: up to depth 8
    // four late quiets in a row that leave it 128 below alpha end the quiets, but for
    // checks, attacks on something dearer and pieces saved. The next one succeeds in 0.1
    // to 0.3% of cases. (Deeper it is rarer still, but the good looks that are lost lie
    // there; not in the test of a hash move either: GlanceMind's games.)
    f_a3_sunk_rest = 0, 0, 1;
    // The same evaluation as a second opinion: up to depth 3 a quiet that its bad
    // history leaves out is made and searched after all if the network then stands at
    // alpha or above. 1 in 8 is, and nearly all that the rule loses is there.
    f_a3_ask_network = 0, 0, 1;
    // `f_t_near_hash` in the search: "at least beta" from one or two plies less is an
    // answer, 25 centipawns clear for each, where the parent expected it and the
    // evaluation says so too. Wrong in 5% near the leaves (full depth: 8%); from depth 5
    // on, at 1.5 million nodes a move, in 0.5% (full depth: 2.3%), and no more often
    // the deeper. (`f_z_hash_far` took away an old rule that asked for 271 centipawns
    // and no witness. Like idea: many engines believe a shallower score far above beta.)
    // (Like idea: Cinder, Coda, Stockfish, Hobbes, Triumviratus.)
    f_a3_short_answer = 0, 0, 1;
    // `f_o_costly` for captures: one that failed at more nodes than the cutting move
    // took is blamed half as much again, a cheaper one a quarter less.
    f_a3_costly_capture = 0, 0, 1;
    // A pair around `f_r_expected`. Dear half: where a first look beats alpha although
    // the evaluation after the move lies below it, the second look is not shortened,
    // and a ply deeper where no cut was expected (there 61% of such cuts are wrong).
    f_a3_unexpected = 0, 0, 1;
    // Cheap half: two plies less, not one, where that evaluation promised 128 more than
    // alpha: 95% of those second looks say yes (from 64 on: 92%, below alpha: 69%).
    f_a3_expected_twice = 0, 0, 1;
    // `f_s_unseen` bolder: half a ply less already where no cutoff touched the quiet
    // after the last move alone (success 0.40), a whole one after both (0.34 with the
    // half that it loses today).
    f_a3_unseen_more = 0, 0, 1;
    // `f_r_back` bolder: two plies less, not one, for a quiet that undoes the side's
    // last move without need (success 0.58 with the ply that it loses today).
    f_a3_back_more = 0, 0, 1;
    // `f_n_half_trust` for "at most" alone: "at least" from quiescence was shown by a
    // capture or by standing pat and counts in full (error 122 centipawns against 197
    // with half, where it lies 100 or more above the evaluation).
    f_a3_half_upper = 0, 0, 1;
    // `f_g_plan` longer: the first eight plies of the last main line are the plan, not
    // four. Quiets of its fifth to eighth ply succeed 1.37 times as often as others,
    // without any favour yet; those of the first four 1.27 times, with half a ply.
    f_a3_plan_long = 0, 0, 1;
    // `f_rqs_evade` less bold: a second quiet evasion is tried after all where the best
    // so far is within 100 of alpha. What is left out there is wrong in 21%, else in 7%.
    // (Like idea: Stockfish, Obsidian, Caissa, Incipit.)
    f_a3_evade_close = 0, 0, 1;
    // `f_p_count_good` by type of node: the count of late quiets is not a quarter lower
    // where a cut is expected and half lower where none is. (Left out wrongly: 8.4%
    // against 3.3%.) The second half pays for the first.
    f_a3_count_side = 0, 0, 1;
    // The same for a capture that waited behind the quiets because it loses in the
    // exchange: more than 20 below alpha before the opponent has taken back. 3 of 9,800.
    // (Like idea: Reckless, PlentyChess, Integral, Hobbes.)
    f_c3_sunk_capture = 0, 0, 1;
    // A quiet after the fourth move that leaves no attacked square and newly hits or
    // guards nothing that matters, more than 20 below alpha where no cut is expected, up
    // to depth 8: price 8 to 41 (3 to 13 for those that `f_c3_sunk` lets pass).
    // (Like idea: older Stockfish, Triumviratus.)
    f_c3_idle = 0, 0, 1;
    // The next two save the evaluation too, which is most of what such a move costs.
    // No cut expected and the evaluation 75 or more below alpha: from depth 4 on the
    // quiets end with the third move. 10 of 31,000 beat alpha, 7 to 11% of the time.
    // (Like idea: Coda, Quanticade.)
    f_c3_vain = 0, 0, 1;
    // Up to depth 8, no cut expected, three quiets sank to 75 or more below alpha and
    // none asked came within 50: the rest are not asked. 16 of 24,900 beat alpha, 3 to
    // 13% of the time (half to two thirds of it at nodes of `f_c3_vain`).
    f_c3_foretold = 0, 0, 1;
    // ... and the next three pay it back with a second glance: a quiet that a rule
    // leaves out and that loses nothing is asked for the evaluation after it, and
    // searched where that lies at most 15 below alpha.
    // Up to depth 6 with the evaluation above alpha, or up to 40 below where a cut is
    // expected: those that attack a dearer piece from a safe square, take a man out of
    // danger, or guard one that hangs or that the reply to an earlier move took. They
    // are a fifth of all moves missed at depth 3 to 5. Price 0.7 to 0.9.
    // (Like idea: older Stockfish, Triumviratus.)
    f_c3_glance = 0, 0, 1;
    // Up to depth 5 where a cut is expected and the evaluation lies 20 or more above
    // alpha: the first five, whatever they do. Price 0.8 to 1.0.
    f_c3_glance_first = 0, 0, 1;
    // All of them on the principal variation, up to depth 8, with the evaluation at most
    // 30 below alpha. One such node in five misses a move that way at depth 3, one in
    // seven at depth 4 and 5. Price 0.7 to 0.9.
    f_c3_glance_main = 0, 0, 1;
    // At depth 3 a bad history alone leaves out no quiet where the evaluation is above
    // alpha, or up to 40 below and a cut is expected: price 0.9, from depth 4 on 6 to 11.
    // (Like idea: Clover.)
    f_c3_bad_history = 0, 0, 1;
    // Reverse futility asks half the lead at depth 4 to 10 where a cut is expected and
    // the opponent can win nothing by a capture: of 3,500 such nodes with a lead of
    // 0.5 to 1 margins 3 were below beta, with such a threat 11 of 2,400.
    // (Like idea: Koivisto and Berserk ask for threats there, our `f_c_rfp_hang` for
    // cheaper attackers.)
    // (Like idea: Clover, Pawnocchio, Koivisto, Berserk.)
    f_c3_calm_lead = 0, 0, 1;
    // ----- The third night: what of either side stands attacked (area h, `menace.rs`) -----
    // A piece hangs if something cheaper attacks it, or if it is attacked and
    // guarded by nothing. Counted in games of our own at a million nodes a move, on
    // 13 million late looks. The ratios: how often such a look beats alpha beside
    // others looked at as deep, in the same kind of node, with as good a history and
    // as good an evaluation after the move.
    // A ply less for a late quiet that leaves a piece hanging, or takes its only
    // guard or its cover away, and neither checks nor attacks anything for it: a
    // sixth of the late quiets, ratio 0.16.
    // (Like idea: Triumviratus.)
    f_h3_leaves = 0, 0, 1;
    // Half a ply back for a late quiet after which nothing hangs any more: the
    // piece goes, is guarded, or the line is shut. Ratio 1.63.
    // (Like idea: Stockfish 6 to 13, Coda, Triumviratus.)
    f_h3_answers = 0, 0, 1;
    // Half a ply back for a late quiet that attacks a piece nothing guards, from
    // where it does not hang itself. Ratio 1.58.
    // (Like idea: Koivisto, Triumviratus, Coda.)
    f_h3_strikes = 0, 0, 1;
    // A pair, both bold. With at most four plies to go a quiet that leaves a piece
    // hanging for nothing is not searched: at the last ply 1.2% of them beat alpha,
    // of the other quiets there 10%.
    // (Like idea: Triumviratus.)
    f_h3_out = 1, 0, 1;
    // Past the count of late quiets, up to three times the count, those that answer
    // a threat or make one are searched all the same: 5% of what the count leaves
    // out, and 17% of the good moves among it.
    // (Like idea: Stockfish 1.8 to 4, Triumviratus.)
    f_h3_in = 0, 0, 1;
    // Quiets that were searched or left out for leaving a piece hanging do not use
    // up the count of late quiets: they say nothing of those still to come.
    f_h3_count = 0, 0, 1;
    // A pair. Reverse futility asks a third less of a lead where a piece of theirs
    // still stands attacked by something cheaper after their move, and none of ours
    // hangs: the cuts that adds are wrong in 0.9%, all of today's in 2.0%.
    // (Like idea: Reckless, Clover, Koivisto, RubiChess, Pawnocchio.)
    f_h3_lead_prey = 0, 0, 1;
    // Half as much again where one of ours hangs and none of theirs does: of the
    // cuts by so little 3.8% are wrong.
    // (Like idea: Halogen, Coda, Reckless, Pawnocchio and others.)
    f_h3_lead_hung = 0, 0, 1;
    // The same reply has refuted two moves running: a quarter ply less for a late
    // move that lets it stand (half after four), a quarter back for one that
    // deals with it. Ratios 0.77 and 1.47.
    // (Like idea: Triumviratus.)
    f_h3_same_reply = 0, 0, 1;
    // Three quarters of a ply back for late moves where passing lost at least 50: one
    // in five beats alpha. (Where it lost 100 and more, not for quiets that do
    // nothing about the reply, `f_s_threat`: so it was counted.)
    // (Like idea: Stockfish, GaiaChess.)
    f_h3_passed = 0, 0, 1;
    // Bold. From depth 3 on quiets that leave a piece hanging for nothing wait behind
    // the others, by the price of a knight: where a quiet cuts and a piece hung, 48% of
    // those tried before it left it there, of the cutting ones 14%.
    // (Like idea: Stockfish, Pawnocchio, Coda, Caissa and others.)
    f_h3_order = 0, 0, 1;
    // A late capture that leaves another piece hanging: three quarters of a ply
    // less; one after which nothing hangs, and that holds in the exchange: half back.
    // Ratios 0.65 and 1.66.
    f_h3_capture = 0, 0, 1;
    // A quiet that failed is not blamed if it left a piece hanging: it failed for
    // that, and may be good where nothing hangs.
    f_h3_blame = 0, 0, 1;
    // Three quarters of a ply less for a late quiet that loses the mover in the
    // exchange, however deep. Ratio 0.31, and a fifth of the late quiets from depth
    // 8 on. (That such moves deserve less is an old, common idea.)
    // (Like idea: Hobbes.)
    f_h3_gives = 0, 0, 1;
    // ----- Third round: captures and exchanges in the search (`f_x3_*`) -----
    // Counted on 970,000 moves of our own games at 300,000 to 600,000 nodes a move,
    // each asked again a ply and two plies deeper than the whole depth. The figures with
    // a range are those of a second set, 1,085,000 moves, looked at once with the rules
    // fixed; what does not pay (1.1) is from the first, ProbCut from 27,000 tries apart.
    // "Wrong": two plies deeper it is on the other side of alpha. "Mends": the wrong
    // ones by 30 and more that one ply more puts right for each node it costs, beside
    // one ply more for any move at that depth (1), weighed by winning chances.
    // Order has nothing left to win: tries before a capture that cuts take 0.4% of all
    // nodes. Nine in ten of the mistakes with captures are looks of full depth.
    // Bold. Where a cut is expected and the first move, a capture, fails by at most
    // 25, it is looked at again a ply deeper: 20% are wrong; mends 3.3 +/- 0.4.
    f_x3_first_fails = 0, 0, 1;
    // Its partner takes the risk: from depth 5 on the first capture that takes back,
    // where a cut is expected, is looked at a ply less. It cuts, and wrongly in 2 of
    // 100: its nodes find 0.4 times as many mistakes as others.
    f_x3_retake_cheap = 0, 0, 1;
    // Bold. A capture that cuts by at most 25 where no cut was expected has to do it
    // again a ply deeper: 18% are wrong; mends 3.4 +/- 0.6. (Beside `f_b_twice`, which
    // asks what else speaks against a cut, of any move and by any distance.)
    f_x3_unexpected = 0, 0, 1;
    // Bold, and not of captures: the same for a quiet move from depth 8 on, where 18%
    // are wrong and it mends 4.6 +/- 0.7. From depth 4 to 7 it does not pay (1.1).
    f_x3_unexpected_quiet = 0, 0, 1;
    // From depth 4 on a capture whose reduced look fails by at most 20 gets the whole
    // depth and a ply: mends 1.8 +/- 0.2. (Unreduced ones that fail so: 1.1.)
    f_x3_near_miss = 0, 0, 1;
    // A capture that loses nothing, fails by at most 40, and leaves the opponent's men
    // with more to guard than they can: it took the last guard of a man we hit, or
    // each one that could take back is such a guard. A ply more mends 2.1 +/- 0.5.
    f_x3_duty = 0, 0, 1;
    // From depth 4 on a capture within 20 of alpha, on either side, to which the table
    // answers with a capture on another square: the trades have not come to an end.
    // A ply more mends 1.9 +/- 0.2 below alpha and 2.2 +/- 0.5 above it.
    f_x3_elsewhere = 0, 0, 1;
    // From depth 4 on a capture by a piece that fails by at most 40 and leaves us a
    // passed pawn more: a ply more mends 2.5 +/- 0.4. (Where a pawn takes: 1.1.)
    f_x3_passer = 0, 0, 1;
    // Where a cut is expected all moves are spared two plies: one less for a capture
    // that loses nothing. Reduced, they are wrong 6 and 4.6 times as often a node as
    // others at depth 4 to 7 and from 8 on.
    // (Like idea: RubiChess, Berserk, Incipit, Caissa, Hobbes.)
    f_x3_cut_good = 0, 0, 1;
    // The exchange before the history: a bad history neither leaves out nor reduces a
    // capture that wins material. Of those left out as hopeless in spite of a won
    // exchange 3% are wrong, 7% where a cut is expected, others 0.4%; nearly all had a
    // bad history. (`f_x_cfut_floor` lifts the margin of losing captures too.)
    // (Like idea: Koivisto, Altair, Starzix.)
    f_x3_won_history = 0, 0, 1;
    // Up to three plies from the leaves captures that lose 150 or more are left out,
    // but for checks and those next to the king: 0.4% are wrong.
    // (Like idea: Ethereal, Berserk, Weiss, Altair and others.)
    f_x3_sac_leaf = 0, 0, 1;
    // ProbCut asks half the margin of a capture that takes back: its cuts are wrong in
    // 0.2%, those of other captures in 0.6%, and 77% of its failures are good moves.
    f_x3_prob_retake = 0, 0, 1;
    // ----- What stands beside the network (EvalAuthor) -----
    // Counted on nodes drawn from the searches of our own games: the evaluation of
    // each against a search of its own of 20,000 to 25,000 nodes with empty tables.
    // "Error" is the squared error in expected score; our corrections take
    // 7.0% off it where nothing can be won at once (80 games, 22,478 nodes). What they
    // learn from: A capture that was best says little of the pieces and pawns that stand
    // there, but not nothing: its result teaches the corrections a quarter. (Off:
    // nothing.)
    // (Like idea: Viridithas, Caissa, GaiaChess, Pawnocchio.)
    f_v3_capture = 0, 0, 1;
    // A node that fails low with moves left out teaches half: what was left out
    // might have held. (`f_b_teach` drops the most doubtful of them altogether.)
    f_v3_left = 0, 0, 1;
    // A node that came out otherwise than the path expected teaches half.
    f_v3_expected = 0, 0, 1;
    // A fault of the pawns or of one side's pieces is there whoever is to move: half
    // of each lesson goes, with its sign turned, to the slot of the other side to move.
    f_v3_both = 0, 0, 1;
    // With twelve men or fewer a lesson counts half as much again, up to the usual
    // cap: positions there come back seldom, and the network errs most.
    f_v3_few_fast = 0, 0, 1;
    // The smallest table stands on where rooks and queens are, not on minor pieces and
    // kings, and is read twice as strongly. (`f_z_corr_minor` is about the old one.)
    // (Like idea: Stormphrax, PlentyChess, Viridithas, Weiss and others; earlier Stockfish.)
    f_v3_heavy = 0, 0, 1;
    // How the corrections are read: half as much more where they make a lead larger,
    // half as much less where they make it smaller.
    f_v3_outward = 0, 0, 1;
    // The correction takes a quarter of its value from that of the position before the
    // last move, with the sign turned: other slots spoke there of nearly the same men.
    f_v3_handed = 0, 0, 1;
    // What the hash table knew beyond the evaluation two plies before is still true for
    // a quarter: so much of it, at most 25 centipawns, is added here.
    f_v3_remembered = 0, 0, 1;
    // With ten men or fewer the network's number counts a fifth more. (By searches;
    // `f_men` and `f_w_pawns` make it smaller there, by results: a match decides.)
    // (Like idea: Stockfish, PlentyChess, Berserk and others.)
    f_v3_few_men = 0, 0, 1;
    // Reverse futility asks less of a lead over beta from a side that stands better by
    // the network's number, and more from one that stands worse (a sixth of it, up to
    // 50): searches end farther from level than evaluations.
    f_v3_side = 0, 0, 1;
    // There only a correction that speaks against the side to move is a doubt, and
    // counts more than twice as much; one that speaks for it is none.
    // (Like idea: GaiaChess, Stockfish, Reckless, Stormphrax and others.)
    f_v3_against = 0, 0, 1;
    // There the margin grows by half of what the network's number has fallen since two
    // plies before and shrinks by half of what it has risen (up to 30).
    // (Like idea: Reckless.)
    f_v3_slide = 0, 0, 1;
    // Futility of quiets: a correction that speaks for the side to move is a reason to
    // hope, half as much again as its size, and one that speaks against it not to.
    // (Like idea: Reckless, GaiaChess.)
    f_v3_hope = 0, 0, 1;
    // Late moves get more depth for a correction that points across the window, away
    // from where the evaluation stands, and none for one that points along.
    // (Like idea: Stockfish, Obsidian, PlentyChess, Reckless and others.)
    f_v3_across = 0, 0, 1;
    // ----- The root and the time -----
    // Counted on 1,640 searches of our own games, 562 at 60+0.6 and the rest at
    // 20+0.2, a million nodes a second, from the tenth iteration on. The first move
    // takes 83 to 87% of the nodes and is replaced in 3 to 6% of the iterations, in
    // 1 to 2% once it has stood for eight.
    // A score above the window ends the iteration if the best move is still the
    // same (not twice in a row). That is so in 15 to 28% of them; the rest of such
    // an iteration costs 10 to 17% of all nodes, changes the move in 2 to 3%, and
    // tells no more of the next score than the bound did.
    f_r3_high_ends = 0, 0, 1;
    // A search begins two plies below the depth the hash table still holds for its
    // root, not at one: the iterations left out took 13 to 15% of the nodes.
    // (Like idea: Crafty.)
    f_r3_resume = 0, 0, 1;
    // The second place at the root, which is never reduced, goes to the move that
    // took the most nodes beside the best one: in 57% of the changes it is the next
    // best, the move that stands second today in 32 to 35%. (Goes before the move
    // of `f_rroot_displaced` and its repair, the next best in 39 to 47%.)
    // (Like idea: Coda, Caissa.)
    f_r3_rival = 0, 0, 1;
    // A late root move gets a fifth of a ply back for every doubling of its share
    // of the nodes above 1/128: with the share doubles the chance that it is the
    // next best, from 0.1 to 13%. At 1/256 it loses a fifth, from 1/512 down two.
    // (`f_r_contested` knows one step, `f_n_root_effort` orders the quiets.)
    f_r3_by_effort = 0, 0, 1;
    // The first root move has just come out below the window: the late ones of the
    // same look get a ply back. One of them reaches the window in 9 to 10%, else a
    // change comes in 2 to 4%. (`f_r_rescue` helps in the looks after that one.)
    f_r3_leader_fell = 0, 0, 1;
    // Late root moves get half a ply back in the iteration after one that met a
    // score below its window (one in five to eight): the best move changes in 6 to
    // 7% of these, else in 2 to 5%. (`f_r_rescue` helps within the iteration.)
    // (Like idea: RubiChess.)
    f_r3_aftermath = 0, 0, 1;
    // A best root move that has stood for eight iterations is searched a ply less
    // deep and the others as before: half of all nodes go to it there, and only
    // the others can change the answer. (`f_rroot_calm` takes from the others.)
    f_r3_stands = 0, 0, 1;
    // After an iteration that met its score in the first window, with a best move
    // that has stood for six, the next depth is left out: it would change the move
    // in 1 to 2%, and 43 to 62% of the iterations are such.
    f_r3_stride = 0, 0, 1;
    // From depth 8 on, once the best move has stood for two iterations, the next depth is
    // left out: never two in a row, and never the last one asked for. (RandomMind; found by
    // drawing ideas at random, +7.4 +/- 4.3 at 15,000 nodes as the best of 32, and
    // +1.7 +/- 4.7 on the clock at 10+0.1, its 2.2% of speed charged.)
    f_r_stairs = 0, 0, 1;
    // The half-width of the first window follows the score: 4 centipawns and the
    // mean of its last four changes, for 9. That holds 68 to 83% of the next
    // scores, today's 70 to 86%, with a window that is narrower on the whole.
    // (Like idea: Stockfish of 2010, Reckless, Cinder.)
    f_r3_width = 0, 0, 1;
    // The look after a score below the window is a ply shallower, as the one after
    // a score above it is today: those looks cost 13 to 21% of all nodes, 1.4 to
    // 1.8 times as much a case, and in 60 to 63% the score comes back.
    // (Like idea: Reckless, Cinder, Pawnocchio.)
    f_r3_low_shallow = 0, 0, 1;
    // A root move that is about to take over is searched a ply deeper before it
    // does: 11 to 18% of new best moves are gone again an iteration later.
    f_r3_sure = 0, 0, 1;
    // The from-to history forgets by the nodes of the search that is over, not the
    // same after each: they are 0.3 to 2.5 times (p10, p90) the mean of the four
    // searches before.
    f_r3_age_by_work = 0, 0, 1;
    // Clock: with the time used up, a score above the window is an end too if the
    // best move is the same: 14 to 34% of the searches, 3 to 5% of the time.
    f_r3_stop_high = 1, 0, 1;
    // Clock: an iteration begun after 0.7 of the time is the last in two of three
    // cases. From there on the best move is searched a ply less deep and the
    // others as before: only they can still change the answer.
    f_r3_last_asks = 0, 0, 1;
    // Clock: a score that is the same after six iterations wins 42% less time than
    // one that moved by a centipawn: 13 to 16% of the searches, 5 to 7% of the
    // time, and three times the nodes changed the move in 2 of 134.
    // (Like idea: Alexandria, Reckless, Quanticade, Hobbes, Pawnocchio, Starzix.)
    f_r3_still = 0, 0, 1;
    // Clock: with an increment a move's target stays below a third of its hard stop.
    // Late in a game the two lie closer in a third of the searches at 60+0.6, and a
    // hard move may take no longer than an easy one; so the clock then settles at some
    // five increments, not at two and a half. (RandomMind)
    // Why three: 4,682 judged searches from move 31 on, the stop held at 240,000 nodes.
    // Against a target of a third of it the whole stop loses 13% less expected score, a
    // half 6% less, a quarter 9% more, a fifth 16% more; they use .74, .51, .38 (a third),
    // .30 and .25 of the stop. Finished games replayed on paper at 60+0.6: 3, 3.5 and 4 are
    // level, 2 is worse by one of two prices and level by the other; 5 would act on a full
    // clock too, whose stop lies at 4.88 targets.
    f_r3_purse = 0, 0, 1;
    // ----- A search that adjusts itself (night four, `tide.rs`) -----
    // Counted in 48 games of our own (200,000 nodes a move, root score below 150;
    // some 310,000 decisions), each judged by a search of 2,000 nodes or more with a hash
    // table of its own that did not take the decision: the search's own second look
    // misses half to nine tenths of the mistakes. "e-fold" below: a count 2.7 times
    // as high as usual. The rates of mistakes differ from search to search by a
    // factor of 1.1 to 1.8 beyond what the rules know, so no count can win much.
    //
    // The tide: of the nodes half to a whole margin above beta, the share that did
    // not reach it, theirs against ours (8.5% on the whole, 5 to 13% by search). An
    // e-fold goes with 0.4 to 0.6 times the usual mistakes of every rule that cuts
    // for a side and with 1.3 to 1.8 times those of every rule that leaves out its
    // moves, 9 to 48 centipawns' worth (z 3 to 8, all rules together 17). It is no
    // forecast of the score.
    //
    // Reverse futility: 24 centipawns off the margin of the side with the tide for
    // an e-fold, on for the other, at most 30. Saving the same nodes, 4 +/- 3% fewer
    // wrong cuts.
    f_o4_tide_lead = 0, 0, 1;
    // The same 24 for the null move, for what it asks and for its reduction; and
    // the test of the hash move ends the node of a side with the tide against it
    // only if another move beats beta by up to 15 more.
    f_o4_tide_proof = 0, 0, 1;
    // Late moves of the side with the tide get half a ply more at the first look
    // for an e-fold, those of the other as much less.
    f_o4_tide_depth = 0, 0, 1;
    // Futility of quiets and captures, and the limit of the bad history: the same 24
    // centipawns, or 3,000 of history, for the side with the tide.
    f_o4_tide_hope = 0, 0, 1;
    // A quiet at the last ply that quiescence sees above alpha is confirmed with a
    // ply up to 20 centipawns above it; the tide moves that limit between 0 and 50.
    // (15% of such answers are wrong, 0.6 times as many for an e-fold.)
    f_o4_tide_leaf = 0, 0, 1;
    // The count that ends the quiets, 3/4 to 4/3 of it by how often the quiets in its
    // second half beat alpha for that side (5%; 3 to 7.5% by search). The first
    // quiet left out would have beaten alpha in 9%, 2.3 times that for an e-fold.
    f_o4_band_count = 0, 0, 1;
    // Quiescence: up to 40 centipawns more or less for what a capture may hope for, by
    // how often the captures that could just reach alpha did (4%; quiet checks, which
    // are not among them, 14%). Of those left out 1.3% were wrong, 3.8 times that for an e-fold.
    f_o4_band_capture = 0, 0, 1;
    // The noise: how far results lie from the evaluation, over the last 4,000 (9 to
    // 11 centipawns, 3.5 to 17 by search; nearly the same in the next search). A
    // centipawn of lead says a quarter less where it is 1.4 times as high (z 6.6):
    // the margin of reverse futility follows its square root, 5/8 to 3/2.
    // (Like idea: Cinder, Triumviratus, Gaia.)
    f_o4_noise_lead = 0, 0, 1;
    // Where results are noisy, late quiets are left out wrongly less often, not more
    // (0.7 times where it is half as high again, z 2.9): the count goes the other way.
    f_o4_noise_count = 0, 0, 1;
    // The first window at the root by the noise, 4 to 20 for 9: from the quietest to
    // the noisiest fifth of the searches the score still moves by 1.8 to 11
    // centipawns, and leaves a window of 9 in 2 to 43%.
    // (Like idea: Reckless, Cinder.)
    f_o4_noise_window = 0, 0, 1;
    // The correction by the noise, 0.85 to 1.2 of it: the deep score goes its way by
    // 0.7 of its size in quiet searches and by 1.1 in noisy ones (z 2.9).
    f_o4_noise_corr = 0, 0, 1;
    // The lesson of a swing of the evaluation for the history, in units of the usual
    // swing of this game: 80 to 100 centipawns, but 29 to 125 by search (p10, p90), so
    // that in one game most lessons are at their limit and in the next few.
    f_o4_swing_unit = 0, 0, 1;
    // The first window is centred a quarter of the way back to the mean of the three
    // scores before the last: scores come back (z 26 in 9,100 iterations), and
    // it holds 82% of the next ones instead of 78%.
    // (Like idea: Stockfish, Reckless, Berserk, Gaia.)
    f_o4_window_back = 0, 0, 1;
    // ----- The third night: what a refit of our tables showed (GlanceMind) -----
    // Our count: 75,240 nodes that failed low, 67 games of 100,000 nodes a move, every
    // legal move searched by itself; read again on 45 new games. Weights fitted anew
    // choose hardly better than ours once moves that lose in the exchange stand last.
    // What is missing is a look at all, and that in quiescence. At its first node, the
    // evaluation up to 30 below alpha, behind the captures:
    // After a null move also the best quiet move by the whole order (right in 16 cases
    // of 100). Passing looks good there as long as the answer may not be a quiet one.
    f_g3_quiet_null = 0, 0, 1;
    // Where a cut is expected, after any move, the two best (the first is right in 37
    // cases of 100, the second in 25). (`f_l3_quiet` has one after a quiet, by history.)
    f_g3_quiet_two = 0, 0, 1;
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
    // An eighth of the usual lead cuts where a cut is expected, the evaluation rises
    // and the table's move is a capture: 0.32 +/- 0.05. (Without the capture 1.9.)
    f_c4_capture_rising = 0, 0, 1;
    // The other way: a lead of less than twice the margin does not cut if our last
    // move was quiet, no piece of theirs hangs and the table has a result from nearly
    // this depth. Such cuts are wrong at 6.9 +/- 1.6; where a piece of theirs hangs,
    // once in 2,500. (`f_t3_rfp_unexpected`: none at the last ply where none is expected.)
    f_c4_known_quiet = 0, 0, 1;
    // Up to three plies from the leaves the count of quiets does not leave out a move
    // among the first eight that loses nothing in the exchange, if the opponent's last
    // move was quiet and the evaluation is no more than 30 below alpha: 6.2 +/- 0.4.
    // (For a move that loses something 0.9, after a capture 3.3, past the eighth 1.3.)
    f_c4_first_eight = 0, 0, 1;
    // Nor, up to three plies from the leaves, one of good history where the evaluation
    // is above alpha, the table has no move and nothing cheaper attacks a piece of
    // ours: 8.0 +/- 0.7. (With each of the four turned round 1.5 to 2.0.)
    // (`f_p_count_good` spares them up to twice the count, wherever they stand.)
    f_c4_good_late = 1, 0, 1;
    // A late quiet gets a ply back if their move stood fourth or later, the table has
    // no move here and the histories praise ours: 1.9 +/- 0.1. (After an early move
    // of theirs 0.8, without the praise 1.1, with a move in the table 1.4.)
    f_c4_late_praised = 0, 0, 1;
    // A ply back if nothing so far came within 20 of alpha, but this move leaves the
    // evaluation within 25 of it: 2.5 +/- 0.1. (Each alone: 0.8 and 0.7.)
    f_c4_short_near = 0, 0, 1;
    // A ply less with eight plies or more to go if the evaluation after the move is
    // more than 60 below alpha and nothing attacked the man that moves: 0.14 +/- 0.09.
    // (Of an attacked man 1.6, with less depth 1 to 2.5.) (`f_d3_far_below` takes a
    // ply at 100 below, whatever the depth.)
    f_c4_deep_calm = 0, 0, 1;
    // ----- The fourth night: what is known before the search (FourHash) -----
    // Counted in our own games, a million nodes a move, table kept: 490 million nodes,
    // the samples judged by a search four plies deeper from an empty table, the main
    // counts once more by one eight plies deeper. What `f_t_near_hash` lives on: "at
    // least" is a move found, "at most" only that none was. Near the window the first is
    // right in 69% of the cases where quiescence says otherwise, the second in 42%. And 8%
    // of all nodes ask what this very search has answered already.
    //
    // A node about to be searched a ply or two shallower than asked (`f_s_high_calm`, no
    // hash move, a move that was spared much) asks the table again at the depth that is
    // left: the search would do no more. The same answer in 99.3% of 5,100 cases.
    f_h4_ask_again = 0, 0, 1;
    // An answer that the table holds with less depth than was asked for (null move,
    // ProbCut, several moves in the test of the hash move, a node made shallower), or did
    // not take for a deeper one, is kept beside it for the same question at the same depth.
    // Asked again, 3 of 39,000 cuts by the first three came out differently.
    // (`f_told` believed older and shallower answers, and lost.)
    f_h4_same_question = 0, 0, 1;
    // What a position is worth at least is kept beside the table when an "at most" or a
    // shallower result takes its place. Where it answers and the table does not, it is
    // right in 66% of the cases where a new search says otherwise; an "at most" kept in
    // the same way in 38%.
    f_h4_at_least = 0, 0, 1;
    // The second look goes by what the table held of the position after the move before
    // the first one. Good for us: a ply shallower (wrong in 24%, at full depth in 23%).
    // Refuted by three plies or more: a ply deeper (wrong in 38%, a ply less in 44%).
    // (`f_r_expected` and `f_a3_unexpected` ask the evaluation instead.)
    f_h4_second_word = 0, 0, 1;
    // `f_t_near_hash` in the search, its good half alone: "at least", as deep as asked and
    // ten short of beta at most, is a cut. The search says the same in 94%, for 5% of all
    // nodes. (`f_t_near_main`, up to depth 6, took "at most" too, wrong in 20 to 45%.)
    f_h4_near_least = 0, 0, 1;
    // The table is told the whole of a score above beta; pulled towards beta is only what
    // goes up to the parent, now from the table too. A search four plies deeper falls below
    // the whole in 6 to 7% from depth 6 on, below the pulled one in 4 to 10%; and the whole
    // serves the windows to come. (`f_z_high_pull` handed it up, and lost.)
    f_h4_whole_least = 0, 0, 1;
    // The table said "at least beta" from four plies less or more than that, and now no move
    // got there: wrong in 57%. From depth 6 on asked again a ply deeper: 20% change, 87 in
    // 100 of them rightly. (`f_b_store` and `f_b_teach` only doubted what was told.)
    f_h4_broken_word = 0, 0, 1;
    // ----- The fourth round: what the game has shown (`story.rs`) -----
    // Counts: 52,000 of our own finished games at 10+0.1 (6.7 million scores with the
    // result), and 132 of them thought through again move by move with 400,000 and
    // 1,200,000 nodes (174 million first looks at late moves). "Ratio": how often such
    // a look beats alpha, over how often others with the same depth, node, history and
    // evaluations do. How a score came about says nothing in the results: not its
    // trend, nor how long a lead has stood.
    // A position that stood on the board before the root, and is no draw yet, is worth
    // seven eighths of its score, two thirds with fewer than eight men or, below
    // sixteen, twenty half-moves without a pawn move or capture. At an equal score such
    // positions brought 0.85 to 0.92 of the result, with few men 0.56 to 0.75
    // (35,600 of them, set beside others with a like count of half-moves).
    f_v4_again = 0, 0, 1;
    // The opponent played the reply our last search expected: half a ply less for late
    // moves of the first six plies, which that search has looked at. Ratio 0.53, 0.72
    // and 0.81 at plies 1-2, 3-4 and 5-6; after another reply 0.94, 0.98 and 1.02.
    f_v4_foreseen = 0, 0, 1;
    // The side whose score has risen by 15 or more since our last search gets a quarter
    // ply back for its late moves: ratio 1.13 and 1.19 (ours, theirs), the other side's
    // 0.90 and 0.92. (`f_o4_tide_depth` asks which side's near leads fail.)
    f_v4_riser = 0, 0, 1;
    // The same for the side that stands better at the root by 80 or more: ratio 1.14 to
    // 1.26, the other side's 0.78 to 1.06.
    f_v4_better = 0, 0, 1;
    // A quarter ply back for a late quiet of a bishop, rook or queen that has not moved
    // on the line since the root: ratio 1.17 to 1.21, of one that has 1.02.
    f_v4_fresh_man = 0, 0, 1;
    // Of what the tables say of moves after moves a quarter goes on from one search of a
    // game to the next: 13% fewer nodes to depth 17 in 2,363 positions of our games
    // (+/- 1.4; a half kept: 9%), and the score there lies no further from that of a longer
    // search. Forgetting more of the from-to history costs 10%. (That
    // histories fade between moves is common.)
    f_v4_forget = 0, 0, 1;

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

    // ----- The fourth night: work that decides nothing (FourWork) -----
    // Counted on 1,360 positions of our own games. "Wrong" is against a search of the
    // node three plies deeper, from an empty table and without the null move, ProbCut and
    // reverse futility there. In plain nodes of eight plies and more a ply less saves
    // four nodes of a hundred for every 20 answers in a million nodes that it changes;
    // each rule below that takes a ply does so where it changes about half as many.
    //
    // The exchange is not asked of a quiet that goes to a square nothing attacks: it
    // holds in 99.7% of 28 million cases, two thirds of all quiets.
    // (Like idea: Caissa, Hobbes, Triumviratus.)
    f_w4_empty_square = 0, 0, 1;
    // With half a pawn to spare the null move is looked at a ply shallower.
    // (Like idea: Stockfish.)
    f_w4_null_short = 1, 0, 1;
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
    f_u4_last_word = 1, 0, 1;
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
    f_i4_close_call = 1, 0, 1;
    // With three to eight: the move is a check that loses nothing.
    // (Like idea: Stockfish, Koivisto.)
    f_i4_first_check = 0, 0, 1;
    // With nine and more: two attacked pieces of ours have a single guard each.
    f_i4_two_held = 0, 0, 1;
    // From three on: it answers a check, there are two answers at most, and a cut is
    // expected.
    // (Like idea: Stockfish, Viridithas.)
    f_i4_two_answers = 0, 0, 1;
    // ----- Fifth round: what the memories of quiet moves say (`f_t5_*`) -----
    // Counted in 72,000 nodes that a quiet move answers and the hash table knows no move
    // for, from 408 stretches of our own games at 100,000 and at 2 million nodes a move;
    // every quiet was judged by a search a ply deeper. The figures: how much less the sum
    // of all memories errs about which of two quiets is the good one, at 100,000 and at 2
    // million nodes; 95% +/- 0.2 and 0.2 to 0.4.
    // The memory by pawn structure is taught by praise alone, and a move never praised
    // under these pawns stands well below one that was, whatever the praise. Its blame
    // foretells 0.4 times as much as its praise, a point for a point. -1.6%, -0.9%.
    // (Like idea, that the two are not worth the same there: Igel.)
    f_t5_praise_only = 0, 0, 1;
    // What the evaluation after a move teaches stands in a from-to table of its own, read
    // as loudly as the other. In one table the swings, one at every node, wash out what
    // the searches taught, the more the longer the search. -1.2%, -2.5%.
    f_t5_swings_apart = 0, 0, 1;
    // The from-to table warns and does not recommend: above zero it counts a quarter,
    // below it a third more. A free weight above zero comes out at -0.1 +/- 0.1, below
    // at 0.9. -1.5%, -1.3%; beside the rule before another -0.6%, -0.4%.
    f_t5_from_to_worst = 0, 0, 1;
    // Where nothing was taken and no pawn moved for 14 half-moves (21 with 13 men or fewer),
    // the first 300 centipawns of a lead fade faster than by `fade`: 0.8% a half-move from
    // the tenth on, 0.6% from the twelfth with few men. By the results of 83,000 of our
    // own games (6.3 million rows) a lead of the network after 20 to 29
    // quiet half-moves is worth 0.75 of itself with 22 men and more, 0.83 with 14 to 21,
    // 0.9 with fewer; `fade` leaves 0.94. Right after a pawn move or capture that ends such
    // a run it is worth all of itself again. This goes about half of the way, since boards
    // on which nothing happens are also those where nobody found a way. Leads above 400
    // keep their worth for longer. (That the evaluation fades with the counter at all is
    // old and common.)
    f_t5_quiet_fade = 0, 0, 1;
    // What castling is worth beside the network, which does not see the rights.
    f_t5_rights = 0, 0, 1;

    // Mends, off until games have judged them.
    // A node with a repetition at hand never says less than the draw, also where
    // it was asked above it.
    f_y6_draw_floor = 0, 0, 1;
    // A late quiet left out by its number ends the quiets only if its history
    // put it where it stood.
    f_y6_count_lifted = 0, 0, 1;
    // Deep expected cut nodes: the first move loses depth faster with the evaluation's
    // lead over beta.
    f_y6_lead_bold = 0, 0, 1;

    // ----- What was left of a second hat of odd ideas (RandomMind) -----
    // After depth 1 the iterations begin five below the depth of the last search of the game.
    f_r2_snooze = 0, 0, 1;
    // From depth 8 on, when the best move has taken three quarters of all nodes, the next depth
    // is left out: never two in a row, never the last.
    f_r2_share = 0, 0, 1;
    // Clock: once two fifths of the time are used, the search ends after an iteration whose
    // thousands of nodes read the same backwards.
    f_r2_palindrome = 0, 0, 1;
    // From depth 9 on, after a fall of the score by 8 centipawns, the iterations go back a
    // depth before they go on, once for each new depth.
    f_r2_stumble = 0, 0, 1;

    // ----- What a search takes over from the one before (CarryMind) -----
    // The mark of a former main line counts only if this search left it: older ones
    // are of lines that the game has mostly left.
    f_c6_marks = 0, 0, 1;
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
