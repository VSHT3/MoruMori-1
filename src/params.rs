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
//!
//! `name = default, min, max, step => other;` gives the constant another value
//! while more than one thread searches. One thread then plays exactly as
//! without it. In a tune build the other value is the option `<name>_several`.

#[cfg(feature = "tune")]
use std::sync::atomic::AtomicI32;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static SEVERAL: AtomicBool = AtomicBool::new(false);

/// Say whether more than one thread is going to search. The reduction table
/// has to be made again after a change, which is the answer. No search may be
/// running.
pub fn set_several(several: bool) -> bool {
    SEVERAL.swap(several, Relaxed) != several
}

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
    ($($name:ident = $default:expr, $min:expr, $max:expr $(, $step:expr $(=> $other:expr)?)?;)*) => {
        $(
            #[cfg(not(feature = "tune"))]
            #[allow(dead_code)]
            #[inline(always)]
            pub fn $name() -> i32 {
                $($(if SEVERAL.load(Relaxed) {
                    return $other;
                })?)?
                $default
            }
            #[cfg(feature = "tune")]
            #[allow(dead_code)]
            #[inline(always)]
            pub fn $name() -> i32 {
                $($(if SEVERAL.load(Relaxed) {
                    const _: i32 = $other;
                    return several::$name.load(Relaxed);
                })?)?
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
        #[allow(non_upper_case_globals, unused_imports)]
        mod several {
            use std::sync::atomic::AtomicI32;
            $($($(pub static $name: AtomicI32 = AtomicI32::new($other);)?)?)*
        }

        #[cfg(feature = "tune")]
        pub static LIST: &[Param] = &[
            $(Param { name: stringify!($name), value: &store::$name, default: $default, min: $min, max: $max, step: 0.0 $(+ $step)? },)*
            $($($(Param {
                name: concat!(stringify!($name), "_several"),
                value: &several::$name,
                default: $other,
                min: $min,
                max: $max,
                step: $step,
            },)?)?)*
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

    // Several threads. Least depth at which the first thread borrows a ply: it
    // takes a helper's result that lacks one for its own, for searching on
    // confirms it in 98 of 100 deep nodes. What rests on such a result goes into
    // the hash table a ply less deep, as it was tested, so that the threads
    // cannot talk each other into a depth that none has searched. (Like idea:
    // Coda, Cinder, Ethereal.)
    lend_from = 8, 4, 40, 1.0;
    // Effort spared to every move of the helpers: below zero they search wider.
    help_effort = 0, -2048, 2048, 90.0;
    // The hash table keeps a result of this search that is deeper than the new one
    // of the same position by so many plies.
    tt_keep = 4, 1, 16, 0.6;
    // Several threads teach and ask one set of correction tables, which grows
    // with their number. As they mostly search the same positions, each error is
    // taught several times, so they share the step as well.
    // (Like idea: Igel.)
    f_t4_common = 0, 0, 1;
    // The same, but every thread goes whole steps: each counts by its own reading
    // of what is left, so together they do not overshoot. With 1 the common tables
    // alone are asked. With 2 also the thread's own, which learn as before, and
    // the mean of both counts, so that the threads still differ; the common ones
    // are then no larger than one thread's.
    // Counted on the same nodes, four threads, points of the network's squared error
    // mended beyond the 29 to 34 of a thread's own tables, at 2.5, 12.5 and 37.5 million
    // nodes a move: with 1 +5.3, +3.6 and +2.7 (without the added room +5.1, +2.8
    // and +1.7), with 2 +3.8, +3.0 and +2.4; the divided step -2.5, -3.0 and -3.0.
    f_t8_common = 0, 0, 2;

    // Tests only: the first helper overlooks a stop for this many milliseconds.
    smp_late = 0, 0, 10000;
    // An expected cut node without a hash move is searched a ply shallower.
    f_blind_ply = 1, 0, 1;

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
    // A null move cut with the evaluation less than this over beta: a move has to beat beta
    // too, at this percentage of the depth, as in a squeeze.
    // Such cuts were wrong in 4.8, 2.3 and 2.2% at 5 to 7, 8 to 10 and 11 to 14 plies, with 40 cp and
    // more in 0.1%. The look finds 54, 39 and 28% of the wrong ones and doubts under 1% of the right,
    // 2.5, 0.5 and 0.3 found for 1,000 nodes; the pass itself a ply deeper finds half as many or fewer
    // and doubts 2 to 7%. (100,000 nodes a move, tables carried. Checking a null move by a
    // real search is a known idea, see `nmp_look`. When to ask comes from our own count.)
    f_dr_near = 0, 0, 1;
    near_from = 5, 3, 16;
    near_lead = 10, 0, 100;
    near_look = 60, 20, 100;
    // Which threads follow the three rules above. A second look costs the thread that
    // takes it depth; what a helper finds by it reaches the first thread through the hash
    // table for nothing, and there at the whole depth, so that it answers.
    // 0: every thread. 1: the helpers. 2: every second helper (1, 3, ...). 3: the first thread.
    f_dr_who = 0, 0, 3;
    // No second look for `f_dr_broken` and `f_dr_surprise` at a node of more plies than this (0: no
    // limit; the move that `f_dr_near` asks for after a null move is not held by it). With the helpers alone
    // and 10, the looks take 13% of their nodes at 40 million a move, not 33, and the first
    // thread still finds 73% of what they turned.
    who_most = 0, 0, 64;

    // What a helper does otherwise than the first thread: added to the constant that is named,
    // in every thread but the first. Up is less effort: more is left out or looked at
    // shallower (for the window: fewer searches once more). Only `aid_ply` turns: up is less effort
    // from ply 14 on and more nearer to the root. A helper is of use only by what the first
    // thread reads of it, 3 to 6% of its results: nearer to the root more of them.
    // Every late move: how much shallower (1/1024 ply).
    aid_effort = 0, -1024, 1024;
    // ... and how fast that grows with the distance from the root (eff_ply).
    aid_ply = 0, -800, 800;
    // Quiets left out by their number: so much of lmp_mul is taken off.
    aid_count = 0, -100, 100;
    // Quiets left out for a bad history: taken off hist_spare.
    aid_history = 0, -8000, 5930;
    // Quiets whose evaluation cannot reach alpha: taken off fut_base.
    aid_futility = 0, -160, 160;
    // Reverse futility: taken off rfp_margin.
    aid_reverse = 0, -40, 34;
    // The null move: how much shallower (nmp_base).
    aid_null = 0, -3000, 3000;
    // The test of the hash move: taken off its depth (se_share). What it finds is told to
    // the other threads, and answers them only if it looked as deep as they would.
    aid_test = 0, -20, 15;
    // The second ply for a hash move that stands alone: how much later (se_second).
    aid_second = 0, -22, 60;
    // The window at the root: how much wider (asp_delta).
    aid_window = 0, -4, 20;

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
