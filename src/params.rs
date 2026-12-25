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
//! The switches that stand at 1 are the 35 rules (and the fourth tune's terms)
//! which the first night chose and 0.3.1 has as plain code; the 36th, pins in the
//! exchange, is plain code here too. They are not drawn in the second night.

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
    // Quiets after this many moves are spared no more for what is known of
    // themselves than the most spared before.
    eff_last = 16, 6, 255, 1.5;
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
    // After a reduced search beats alpha: margins for a ply more or less.
    again_deeper = 42, 5, 150, 6.0;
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
    // Percent of the late moves a marked node tries.
    lmp_mark = 100, 40, 150, 5.0;
    // Quiets whose evaluation plus base + mult per ply of effort stays below alpha.
    fut_base = 83, 0, 250, 12.0;
    fut_mult = 73, 15, 200, 6.0;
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
    hist_spare = 4840, 0, 20000, 700.0;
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
    // The test is not asked again while the last one answers it
    // (`told`): plies its look may be behind, and the same where
    // the answer ends the node. (Like idea: old Stockfish, 1.6 to 8.)
    f_told = 0, 0, 1;
    told_age = 1, 0, 3;
    told_cut = 0, 0, 3;

    // ----- Leaving nodes early -----
    // Evaluation above beta by mult * depth + curve * depth^2 / 16.
    rfp_margin = 45, 8, 150, 5.0;
    rfp_curve = 13, 0, 80, 4.0;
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
    nmp_eval_div = 192, 80, 500, 16.0;
    nmp_margin_base = 136, 0, 400, 20.0;
    nmp_margin_depth = 23, 0, 60, 2.5;
    // ProbCut: a capture that beats beta by this much at reduced depth.
    probcut_depth = 4, 1, 8, 0.5;
    probcut_margin = 172, 40, 400, 14.0;
    probcut_better = 30, 0, 150, 8.0;
    // A nearly deep enough hash score this far above beta is believed.
    hash_far = 271, 60, 900, 25.0;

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
    path_one = 15, -64, 96, 16.0;
    path_two = -1, -64, 96, 16.0;
    // Effort spared, in 1/1024 ply: by the swing of the evaluation over the
    // last move (per 128 centipawns), by the men on the board, the plies from
    // the root and the place of the move that led here (per 8).
    eff_swing = 108, -2000, 2000, 140.0;
    eff_men = 41, -480, 640, 80.0;
    eff_ply = -248, -1000, 1000, 100.0;
    eff_place = 183, -1500, 1500, 150.0;
    // ... by how far the best move so far lies below alpha (per 128
    // centipawns), and at the root by how long the best move has stood.
    eff_short = -273, -2000, 2000, 140.0;
    eff_settled = 58, -1500, 1500, 70.0;
    // Late moves tried, by the trend of the evaluation; the futility of quiets
    // by the trend and by the men on the board.
    lmp_trend = -9, -100, 100, 6.0;
    fut_trend = 116, -300, 300, 30.0;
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
    nmp_doubt = 41, -200, 256, 16.0;
    nmp_men = -11, -900, 900, 90.0;
    probcut_doubt = -10, -200, 256, 16.0;
    // The singular margin, in 1/16: by the depth of the hash score beyond this
    // node's, and by its lead over beta (per 32 centipawns). And what the hash
    // move loses by how far the others came above the bar.
    se_trust = -24, -100, 100, 14.0;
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

    // Tests only: the first helper overlooks a stop for this many milliseconds.
    smp_late = 0, 0, 10000;
    f_killer = 1, 0, 1;
    // An expected cut node without a hash move is searched a ply shallower.
    f_blind_ply = 1, 0, 1;
    // Quiescence never drops a recapture for futility.
    f_qs_recapture = 1, 0, 1;

    // ----- Undecided ideas of the last days, for the factorial -----
    // The evaluation leans towards what the network said one and two plies
    // before: three looks at nearly the same position err less than one.
    f_x_path = 0, 0, 1;
    // Quiescence tries the quiet move that the hash table remembers.
    f_x_qs_hash = 0, 0, 1;
    // The swing of the evaluation teaches from the middling move, not from
    // zero: most moves lose a little, since the turn is worth something.
    f_x_swing = 0, 0, 1;
    // Less depth for the first move at an expected cut node, where three times
    // as many nodes lie as under all first looks at late moves: always, ...
    f_x_lead = 0, 0, 1;
    // ... when the hash table's result is nearly as deep as this search, ...
    f_x_lead_near = 0, 0, 1;
    // ... in check, ...
    f_x_lead_check = 0, 0, 1;
    // ... and the more the evaluation lies above beta.
    f_x_lead_high = 1, 0, 1;
    // Late quiets are spared less for each ply of depth beyond the eighth:
    // by our counts deep nodes reduce them too far.
    f_x_deep = 0, 0, 1;
    // Quiets are left out as if they were spared a third of a ply more.
    f_x_prune = 0, 0, 1;
    // The second look goes a ply deeper only for a clearer surprise, the
    // clearer the deeper it is, for that is where the ply is dear.
    f_x_again = 0, 0, 1;
    // A quiet that passed its reduced look and failed the full one was nearly
    // good: no blame where another quiet cuts, praise where none does.
    f_x_praise = 0, 0, 1;
    // A lesson follows how wrong the tables together were about the move.
    f_x_surprise = 0, 0, 1;
    // A capture's bad history takes no more off its futility margin than the
    // margin itself, ...
    f_x_cfut_floor = 0, 0, 1;
    // ... and never asks more of its exchange than to be even.
    f_x_see_floor = 0, 0, 1;
    // A hopeless quiet that attacks a dearer piece was put before the others
    // for that: it does not end the quiets behind it.
    f_x_fut_attack = 1, 0, 1;
    // Full window: a late move that takes the line over is judged half a ply deeper,
    f_x_line_taken = 0, 0, 1;
    // a hash move that stood alone and was extended gets a quarter ply less,
    f_x_line_alone = 0, 0, 1;
    // and any move less where hash score and evaluation are far apart.
    f_x_line_far = 0, 0, 1;
    // ----- Switches: how deep late moves are looked at, and looked at again -----
    // Late moves half a ply less where nearly the same search failed low before.
    f_r_known_low = 0, 0, 1;
    // Half a ply back with at most four pieces beside pawns and kings.
    f_r_few_men = 0, 0, 1;
    // Half a ply back once the hash move broke its promise to beat alpha.
    f_r_fell = 0, 0, 1;
    // Half a ply back for each first look the second one took back (two at most).
    f_r_alarm = 0, 0, 1;
    // Half a ply less for quiets that leave the piece hanging that refuted another.
    f_r_answer = 0, 0, 1;
    // Half a ply less while the best of four or more moves is far below alpha.
    f_r_far_best = 0, 0, 1;
    // Half a ply back for the second late quiet of a plan that improves.
    f_r_two_late = 1, 0, 1;
    // A ply less for a quiet that undoes the side's last move without need.
    f_r_back = 1, 0, 1;
    // Root: a ply back for a move that took a sixteenth of the nodes so far.
    f_r_contested = 0, 0, 1;
    // Root: a ply back for late moves once the iteration has failed low.
    f_r_rescue = 0, 0, 1;
    // Second look a ply shallower if the evaluation had promised its success.
    f_r_expected = 1, 0, 1;
    // Second look in two steps if three or more plies are to be made up.
    f_r_halfway = 0, 0, 1;
    // ----- Rules on trial: what is left out -----
    // Reverse futility asks more lead while something cheaper attacks a piece of ours.
    f_c_rfp_hang = 0, 0, 1;
    // No reverse futility where only the correction lifts the evaluation to beta.
    f_c_rfp_raw = 1, 0, 1;
    // Near the leaves less lead is asked if a pawn can take the piece that just moved.
    f_c_rfp_pawn = 0, 0, 1;
    // Near the leaves a hash score far below alpha, a little too shallow, is believed.
    f_c_hash_low = 0, 0, 1;
    // Near the leaves razoring asks for less where the evaluation is falling.
    f_c_razor_fall = 0, 0, 1;
    // After a null move that failed half as many late quiets again are tried.
    f_c_null_failed = 0, 0, 1;
    // ProbCut also where all moves should fail but the evaluation reaches beta.
    f_c_prob_all = 0, 0, 1;
    // Captures searched before do not use up the count of late quiets.
    f_c_count_quiets = 1, 0, 1;
    // In check the count is not lowered for a falling evaluation: none is known.
    f_c_count_check = 1, 0, 1;
    // Near the leaves losing captures with a bad history count as late moves too.
    f_c_late_capture = 0, 0, 1;
    // Near the leaves less bad history is enough where the three nearest tables agree.
    f_c_hist_agree = 0, 0, 1;
    // A piece that something cheaper attacks may lose more in a quiet's exchange test.
    f_c_see_lost = 1, 0, 1;
    // ----- Rules under trial: order of moves, lessons of the histories -----
    // A piece attacked and guarded by nothing goes to a square out of reach
    // earlier: the threat bonus today sees only cheaper attackers.
    f_o_loose = 0, 0, 1;
    // A quiet to a square that is attacked and that nothing else of ours
    // guards waits: it gives the piece away even to an equal or dearer one.
    f_o_hang = 0, 0, 1;
    // Discovered checks get the bonus direct checks have: they force as much.
    f_o_uncover = 0, 0, 1;
    // If the reply to a move that just failed took another piece of ours,
    // moves of that piece come earlier: the threat stands against the rest too.
    f_o_answer = 0, 0, 1;
    // From depth 8 on quiets are ordered also by what the hash table says of
    // the positions they lead to: costly nodes deserve a look at known answers.
    f_o_peek = 0, 0, 1;
    // The hash move of two plies ago that was not played there comes earlier:
    // what was best then is often still open and still good.
    f_o_unplayed = 0, 0, 1;
    // In check, a piece put in between where it is simply lost comes later: the
    // histories do not see that the checker can take it.
    f_o_block = 0, 0, 1;
    // While a cheaper piece attacks one of ours, mere exchanges elsewhere wait
    // until after the quiets: they leave that piece hanging.
    f_o_urgent = 1, 0, 1;
    // A quiet that failed at more nodes than the cutting move took is blamed
    // half as much again, a cheaper one a quarter less: order is to save nodes.
    f_o_costly = 1, 0, 1;
    // A cutoff by a draw score teaches no move: it hangs on the path to the
    // node, not on the move.
    f_o_drawn = 0, 0, 1;
    // Quiets tried in vain before a capture that cut are blamed too, by half:
    // today only a quiet's cutoff tells the tables that they failed.
    f_o_late_capture = 0, 0, 1;
    // Cutoffs in the test of the hash move against the others teach nothing:
    // they beat a bound lowered on purpose, not the real one.
    f_o_untaught = 0, 0, 1;
    // ----- Rules on trial: what a node knows and keeps -----
    // The lead of a lonely hash move is void once the move comes out below the others.
    f_n_gap_void = 0, 0, 1;
    // A quiet hash move that stood alone against all others earns history.
    f_n_alone_earns = 0, 0, 1;
    // The capture that leads into a pawn ending is searched a ply deeper.
    f_n_pawn_end = 0, 0, 1;
    // Exact scores teach the correction tables as if from twice the depth.
    f_n_corr_exact = 0, 0, 1;
    // A hash score from quiescence moves the evaluation only half the way.
    f_n_half_trust = 1, 0, 1;
    // A variation node with a known exact score is searched a ply shallower.
    f_n_known_pv = 0, 0, 1;
    // A null move that beats beta hands up half of its lead.
    f_n_null_half = 0, 0, 1;
    // Ahead and long without progress, captures and pawn moves are spared a ply less.
    f_n_progress = 0, 0, 1;
    // After a fail low the root looks only below the bound that failed.
    f_n_root_below = 0, 0, 1;
    // Quiet root moves are ordered by the effort they took before.
    f_n_root_effort = 0, 0, 1;
    // ----- Captures and quiescence: switches of the factorial -----
    // With several pieces under attack by cheaper ones, a capture by one of
    // them may lose it.
    f_t_doomed = 0, 0, 1;
    // The capture that takes back is tried earlier.
    f_t_retake = 0, 0, 1;
    // Captures that lose material are reduced more.
    f_t_losing = 0, 0, 1;
    // No futility for the capture of the opponent's last piece.
    f_t_last_piece = 0, 0, 1;
    // Quiescence: standing pat is worth less while a pawn attacks a piece.
    f_t_bite = 0, 0, 1;
    // Quiescence: a real search's hash score close to the window settles it.
    f_t_near_hash = 1, 0, 1;
    // Quiescence: behind alpha the whole exchange must close the gap.
    f_t_net_gain = 0, 0, 1;
    // Quiescence: one quiet check, after a quiet move, once on a path.
    f_t_check = 1, 0, 1;
    // Quiescence: a safe pawn step to the seventh rank.
    f_t_push7 = 0, 0, 1;
    // Quiescence: a capture that cuts after another failed teaches the history.
    f_t_learn = 0, 0, 1;
    // ----- What lost games point to (the kind of move, no numbers) -----
    // (The first seven act from depth 6 on, and not in check.)
    // Half a ply back for a quiet that goes to a square, or hits a man, that
    // the opponent's last move stopped guarding: no history knows of it.
    f_l_let_go = 0, 0, 1;
    // Half a ply back for a man that the piece which has just moved attacks.
    f_l_flee = 0, 0, 1;
    // Half a ply back for a quiet that attacks the man that has just moved.
    f_l_chase = 0, 0, 1;
    // Half a ply back for a quiet that guards a man attacked and unguarded.
    f_l_guard = 0, 0, 1;
    // Half a ply back for a piece that bears on the king's surroundings from
    // its new square: the dearest oversights were such moves.
    f_l_aim = 0, 0, 1;
    // Half a ply back for a pawn that comes within three squares of the king.
    f_l_storm = 0, 0, 1;
    // Half a ply back for a pawn that attacks a pawn: it opens the position,
    // and what comes through shows some moves later.
    f_l_break = 0, 0, 1;
    // A ply back for the first eight replies to the best root move: the
    // refutation of the move we are about to play is worth the most.
    f_l_refute = 1, 0, 1;
    // Half a ply back in the null-window nodes of the first two plies.
    f_l_near_root = 0, 0, 1;
    // Half a ply back at deep nodes whose evaluation is within 20 of alpha.
    f_l_close = 0, 0, 1;
    // From depth 6 on a bad history leaves out no quiet, it costs a ply.
    f_l_hist_keep = 0, 0, 1;
    // From depth 7 on no null move with a lead below 30: wrong cuts lie there.
    f_l_null_thin = 0, 0, 1;
    // From depth 10 on a second move that beats beta at half depth makes the
    // node a quarter shallower instead of ending it.
    f_l_multi_soft = 0, 0, 1;
    // A quiet at the last ply that beats alpha by at most 20 in quiescence is
    // asked again with a ply: quiescence sees no quiet answer.
    f_l_confirm = 1, 0, 1;
    // ----- Ideas from papers and from other games (area s) -----
    // Late quiets that do nothing about the threat a failed null move showed
    // are looked at half a ply less: the reply is known already.
    f_s_threat = 1, 0, 1;
    // With three or more pairs of pawns locked, the lead fades twice as fast
    // as the fifty-move counter runs: a fortress shows by nothing happening.
    f_s_locked = 0, 0, 1;
    // Ahead, an even exchange of pieces is looked at half a ply deeper: fewer
    // men make a lead easier to win, and only depth shows that they do.
    f_s_trade = 0, 0, 1;
    // A draw is worth a little less to the side the root score favours: its
    // lead is a fact about the game that one line's evaluation can miss.
    f_s_draw = 1, 0, 1;
    // Both sides have a passed pawn and few pieces: its steps are spared a ply
    // less, as one tempo decides such a race and the evaluation cannot count it.
    f_s_race = 0, 0, 1;
    // Far from level, a later move takes over the line only if it is better by
    // a fiftieth of the score: less than that does not change the game.
    f_s_far = 0, 0, 1;
    // A quiet's history counts for less the more its tables contradict each
    // other: a mean of voices that disagree is the least certain.
    f_s_shrink = 0, 0, 1;
    // A free null move: the table already knows that the opponent, were it his
    // turn here, could not hold the score below beta.
    f_s_passed = 0, 0, 1;
    // From depth 8 on, a move into a position the table knows to be good
    // enough ends the node before any search.
    f_s_children = 0, 0, 1;
    // A late quiet that no cutoff ever touched after these last two moves gets
    // half a ply less: a zero there means never seen, not half good.
    f_s_unseen = 1, 0, 1;
    // Where there are fewer than 24 moves a late one is spared up to half a
    // ply more: the tenth of twelve is worse than the tenth of forty.
    f_s_choices = 0, 0, 1;
    // ProbCut's other half: a node far below alpha that half the depth confirms
    // is left, where no cut was expected.
    f_s_low = 0, 0, 1;
    // Late moves correct their own depth while the engine plays: a kind of move
    // whose first looks beat alpha more often than others looked at as deep at
    // the same place gets more depth, one that does so less often gets less.
    f_s_self = 0, 0, 1;
    // ----- Rules in pairs: a cheaper half and the half that pays for it -----
    // Reverse futility asks a fifth less of a lead where nothing cheaper
    // attacks our pieces, and 70 more where something does.
    f_p_rfp_calm = 0, 0, 1;
    // The null move is searched a ply shallower where three or more are left to it
    // (from depth 11); a cut by less than 50 is confirmed at the usual depth.
    f_p_null_twice = 0, 0, 1;
    // The capture that refutes the null move names what is threatened: quiets
    // of that piece come earlier, late quiets that leave it get half a ply less.
    f_p_null_names = 0, 0, 1;
    // ProbCut by a margin 50 smaller, confirmed at a ply more.
    f_p_prob_sure = 0, 0, 1;
    // Where the hash move's rivals are nearly as good, it gets a ply less at an
    // expected cut node, and the second look at full depth late moves have.
    f_p_first_twice = 0, 0, 1;
    // Late checks that hold in the exchange get half a ply more, paid for by
    // those that lose material.
    f_p_check_safe = 0, 0, 1;
    // Quiescence in check: the evasion that cut after another failed teaches the
    // histories, and they say whether quiets end after one, two or three moves.
    f_p_evasion = 0, 0, 1;
    // A quarter fewer late quiets, but those with a good history do not count
    // as late before twice that number.
    f_p_count_good = 1, 0, 1;
    // A failed node keeps the move that came closest, to be tried first; as it
    // is only a hint, the node is still searched as one without a hash move.
    f_p_closest = 0, 0, 1;
    // Quiets may give away twice as much with a check or an attack on something
    // dearer, a quarter less without.
    f_p_offer = 0, 0, 1;
    // ----- Rules on trial by their absence: at 1 the old rule is off -----
    // Without the killer move: the histories may know by now what it knows.
    f_z_killer = 1, 0, 1;
    // Without the history by pawn structure: ordering hardly needs it (counted).
    f_z_pawn_hist = 0, 0, 1;
    // The move two plies back speaks for the one four plies back too.
    f_z_four = 0, 0, 1;
    // Without the history of the first plies, never shown to help.
    f_z_low = 0, 0, 1;
    // A cutoff from the hash table teaches nothing: it was taught when searched.
    f_z_hash_lesson = 1, 0, 1;
    // Without the lesson for a quiet move that nothing answers, our youngest.
    f_z_upset = 0, 0, 1;
    // The correction by minor pieces is not read: that by all pieces covers it.
    f_z_corr_minor = 0, 0, 1;
    // The correction by the moves one and four plies back is not read.
    f_z_corr_four = 0, 0, 1;
    // The size of the correction moves no margin (those of `f_x_terms` aside), ...
    f_z_doubt_margin = 0, 0, 1;
    // ... and gives late moves no depth. (Both together were tried once.)
    f_z_doubt_depth = 0, 0, 1;
    // Only whether the evaluation rises counts for depth, not how much.
    f_z_trend = 1, 0, 1;
    // The hash score of the position after a move does not change the depth of
    // its first look: the evaluation there already does.
    f_z_child = 0, 0, 1;
    // Quiets past the sixteenth are judged by their own facts like the others.
    f_z_last = 1, 0, 1;
    // An expected cut node without a hash move is made shallower as a whole,
    // not its late moves once more, ...
    f_z_cut_blind = 0, 0, 1;
    // ... or only its late moves, not the whole.
    f_z_blind_ply = 0, 0, 1;
    // A refuted node does not take the variation mark of its parent.
    f_z_mark = 0, 0, 1;
    // Fractions of a ply are rounded, not drawn by lot. (Not where a rule shifts a
    // first or a main-line move by less than half a ply: in the first night seven
    // such rules did nothing beside this one.)
    f_z_round = 1, 0, 1;
    // No ply more or less for a node because its move was spared much.
    f_z_hindsight = 0, 0, 1;
    // Without razoring: futility leaves the same quiets out move by move.
    f_z_razor = 1, 0, 1;
    // A hash score from too little depth never cuts, however far above beta.
    f_z_hash_far = 1, 0, 1;
    // Whether a capture is left out for what it loses no longer depends on its
    // history. (Whether it waits behind the quiets still does.)
    f_z_see_hist = 0, 0, 1;
    // The best score of the moves searched is handed up whole, not pulled towards
    // beta. (The cuts before the moves still pull theirs.)
    f_z_high_pull = 0, 0, 1;
    // ----- Draws and endings (switches) -----
    // A side with nothing but its king and at most one minor piece cannot win:
    // no score above the draw is believed for it, none below for its opponent.
    f_d_cannot_win = 0, 0, 1;
    // Late in a line without any capture or pawn move since the root, one more
    // quiet piece move is searched half a ply less: such positions are mostly
    // reached by a shorter way as well.
    f_d_idle_line = 1, 0, 1;
    // The step of a pawn past the middle whose way to promotion is empty and
    // attacked nowhere is spared a ply less; one searched in full stays so.
    f_d_free_road = 1, 0, 1;
    // A side that can only move its king may have to spoil its position, so
    // being ahead is no reason to leave the node early.
    f_d_only_king = 0, 0, 1;
    // A new main line keeps its ply where the hash table has no move only
    // because every move was searched to this depth and failed.
    f_v_confirm = 0, 0, 1;
    // In check at the end of the main line all evasions are tried, not two
    // moves and no more quiets: the score found there is what the root reports.
    f_v_evade = 1, 0, 1;
    // The second and third move of a main-line node are never left out
    // unsearched: they are the first rivals of the line.
    f_v_rival = 1, 0, 1;
    // Along the main line the opponent's other moves are looked at a quarter
    // ply deeper and ours a quarter less: a reply missed there makes us play
    // the losing move, a better move of ours missed there only hides a gain.
    f_v_theirs = 0, 0, 1;
    // Where the last quiet move of the main line threw the evaluation by more
    // than half a pawn, the line does not end there but goes on for one ply.
    f_v_restless = 0, 0, 1;
    // The last four moves of the game and the evaluations before them stand in
    // front of the root; where none is known, nothing had changed before it.
    f_g_past = 0, 0, 1;
    // The history by ply moves up two plies with the game instead of being
    // emptied, and fades with every iteration, so the old gives way to the new.
    f_g_low = 0, 0, 1;
    // The next two moves of each side on the last main line are its plan: where
    // they are quiet and can be played, they are spared half a ply less, also in
    // the first iterations of the search after the next move.
    f_g_plan = 1, 0, 1;
    // The first lesson an empty history entry gets counts double: it stands
    // against entries that were taught all game long.
    f_g_new = 0, 0, 1;
    // A killer stays until a better one comes, for the cousins of its node too, and
    // moves up two plies with the game, instead of being dropped.
    f_g_killer = 0, 0, 1;
    // ----- Rules under test: quiescence -----
    // Captures in order of what is left after the piece is taken
    // back: half the worth of the cheaper one comes off where the square is held.
    f_rqs_order = 0, 0, 1;
    // One ply from the end, more than a pawn behind and with no piece of
    // theirs attacked, quiescence answers.
    f_rqs_idle = 0, 0, 1;
    // In check, no quiet evasion once one move was tried (else: two).
    f_rqs_evade = 1, 0, 1;
    // The last result of a node, not the path to it, says whether it should cut.
    f_rhash_type = 0, 0, 1;
    // A node without a hash move asks the table where its moves lead.
    f_rhash_ask = 0, 0, 1;
    // Of two depths to draw from, the one the table has answered is taken.
    f_rhash_draw = 0, 0, 1;
    // A cut by the null move is told to the table, at the depth it was tested.
    f_rhash_null = 1, 0, 1;
    // A move to a position known to be good for us is not searched reduced,
    // whatever else speaks against it. (In the first night later rules could
    // still reduce it; alone it searches the same tree as then.)
    f_rhash_sure = 0, 0, 1;
    // After a fail high at the root the next look is as deep as the
    // iteration (off: a ply shallower each time, up to three).
    f_rroot_deep = 0, 0, 1;
    // The root move that the best one last took the place of is tried second.
    f_rroot_displaced = 0, 0, 1;
    // Late root moves are looked at shallower the more iterations the best
    // one has stood, and deeper when it has stood for less than three.
    f_rroot_calm = 0, 0, 1;
    // A late root move is looked at deeper while the reply that refutes it
    // still changes from look to look, shallower once the same one has served
    // more than three times running.
    f_rroot_reply = 0, 0, 1;
    // ----- Rules on trial: the evaluation and its corrections -----
    // What a move did to the evaluation is told without the corrections: they
    // are read from other slots after it, and that is not its doing.
    f_reval_swing = 0, 0, 1;
    // Half the doubt where a searched hash score bears the evaluation out; where
    // it does not, a quarter of the difference is added to it.
    f_reval_proof = 0, 0, 1;
    // A best capture that wins no material teaches the corrections as a quiet
    // move does.
    f_reval_trade = 0, 0, 1;
    // The trend over two plies starts from the evaluation as the hash score
    // sharpens it.
    f_reval_rise = 0, 0, 1;
    // ----- The principal variation -----
    // Full window: an eighth of a ply more in positions that were not on the
    // principal variation of the last iteration, ...
    f_m_young = 0, 0, 1;
    // ... and an eighth less in those that were.
    f_m_stood = 0, 0, 1;
    // Moves are left out on the evaluation's promise: where the best of those
    // searched came out below it, as many late quiets again are tried for every
    // 25 centipawns (at most nine times as many) and a bad history excuses less.
    // In check the promise is the evaluation before the checking move.
    f_promise = 1, 0, 1;
    // A move that these rules leave out is searched all the same if one sum of
    // what is known of it says so (`called_back`). It holds the fact that
    // `f_promise` asks, so it stands without that rule as well; then more moves
    // are left out and more are called back.
    f_y_called = 0, 0, 1;
    // The 25 weights of the fourth tune, for facts that the decisions did not
    // ask for (their values stand above): all of them together, or none.
    f_x_terms = 1, 0, 1;
    // ----- The second night: rules of the first whose code missed its sentence.
    // Each stands beside its first form (which it silences) under its own name.
    // Drawn scores teach the correction tables nothing. (`f_n_corr_draw` of the
    // first night asked too late, when some no longer looked like draws.)
    f_n_draw_corr = 0, 0, 1;
    // Half the doubt where a searched hash score within 50 centipawns bears the
    // evaluation out, a quarter of the difference more where it contradicts.
    // (`f_reval_proof` halves it also where a far bound says nothing.)
    f_reval_near = 0, 0, 1;
    // A piece attacked and guarded by nothing goes to a square out of reach
    // earlier, and squares behind it on the attacker's line are within reach.
    f_o_loose_line = 0, 0, 1;
    // If the reply to a move that just failed took another piece of ours, moves
    // of that piece come earlier, where it is attacked already now. (The reply
    // may have hit it only because the move opened a line.)
    f_o_answer_hit = 1, 0, 1;
    // A cutoff by a draw score teaches no move, neither when it is searched nor
    // when the hash table gives it.
    f_o_drawn_hash = 0, 0, 1;
    // A late root move is looked at deeper while the reply that refutes it
    // changes from look to look, shallower once the same one has served more than
    // four times running. A reply not known, or seen for the first time, is no
    // change and says nothing.
    f_rroot_reply_known = 0, 0, 1;
    // Half a ply back once the hash move, if there was one, broke its promise.
    // (`f_r_fell` counts bounds without a move too.)
    f_r_fell_move = 0, 0, 1;
    // The root move that the best one last took the place of is tried second;
    // the first legal move, best before anything was searched, does not count.
    f_rroot_displaced_true = 0, 0, 1;
    // A failed node keeps the move that came closest, to be tried first. It is
    // only a hint: everywhere else the node counts as one without a hash move.
    // (With `f_p_closest` a capture kept as one still speaks against the quiets.)
    f_p_closest_hint = 0, 0, 1;
    // A quarter fewer late quiets, but each with a good history is tried before
    // twice that number, also behind one without. (`f_p_count_good` ends the
    // quiets at the first without.)
    f_p_count_each = 0, 0, 1;
    // ----- What speaks against a result: parent, evaluation, hash score -----
    // A node that fails low with moves left out, against two or three of them, is
    // stored a ply shallower, ...
    f_b_store = 0, 0, 1;
    // ... and teaches neither the corrections nor the move before it.
    f_b_teach = 0, 0, 1;
    // A move refuted by standing pat, where a cut was expected and the move
    // threatens to win more than the lead it stands on, is asked with a ply.
    f_b_threat = 0, 0, 1;
    // A cut that rests on a look plies short is remembered and taught with
    // the depth it had.
    f_b_short = 0, 0, 1;
    // A hash move that fails in a shortened look against the word of its hash
    // entry is looked at again without the shortening.
    f_b_again = 0, 0, 1;
    // A cut against which two or three of them speak is asked again a ply
    // deeper.
    f_b_twice = 0, 0, 1;
    // A hash result against evaluation and parent has to be a ply deeper.
    // (Like idea: Stockfish, Obsidian, Alexandria, Integral, Triumviratus.)
    f_b_hash = 0, 0, 1;
    // ----- Further ideas of the second night -----
    // As `f_s_children`, but asked after the null move and ProbCut and only of a
    // node whose evaluation is no more than 60 below beta, or in check (SearchV5B).
    // (Known from the literature as enhanced transposition cutoffs.)
    f_s_ahead = 0, 0, 1;
    // RuleScience's further ideas (rule-science.md, numbers 13 to 21):
    // Far behind, a check that loses its piece gets no depth for being a check:
    // it only pushes the loss over the horizon.
    // (Like idea: Stockfish.)
    f_s_vain_check = 0, 0, 1;
    // A ply back for a late check that leaves the king no square: few answers
    // are left, so the proof is cheap.
    // (Like idea: Triumviratus, Stockfish.)
    f_s_no_flight = 0, 0, 1;
    // Late moves on the path are counted for each side: after two of our own the
    // next is spared an eighth of a ply more, after two of theirs a quarter less.
    // (Like idea: Stockfish.)
    f_s_path = 0, 0, 1;
    // A ply less for a quiet that brings a piece back to its square by three
    // moves without need: it has done nothing.
    // (Like idea: Stockfish, Triumviratus.)
    f_s_circle = 0, 0, 1;
    // An eighth of a ply back for quiets within two squares of where the
    // opponent's last move went.
    f_s_near = 0, 0, 1;
    // Where passing gets us mated, the node is searched a ply deeper.
    // (A textbook idea; Stockfish had one like it.)
    f_s_mated = 0, 0, 1;
    // With one piece left every cut by the null move is confirmed by a search,
    // not only from depth 14 on: zugzwang is near.
    // (Like idea: Weiss, Altair, Triumviratus.)
    f_s_null_sure = 0, 0, 1;
    // An expected cut node where eight moves have failed is probably none: a ply
    // back for the moves after them.
    f_s_many_failed = 0, 0, 1;
    // Evaluation at beta and nothing cheaper attacks a piece of ours: the node is
    // searched a ply shallower (from depth 5, never on a principal variation).
    // (Like idea: Stockfish, Stormphrax, Hobbes, Gaia.)
    f_s_high_calm = 1, 0, 1;
    // ----- What results say of the evaluation (LabelCheck, label-check.md) -----
    // The evaluation goes to nothing as the fifty-move counter runs to 100, not
    // to three quarters: the results of 31,625 of our games fit that best.
    // (Common idea (Stockfish); form and
    // number come from that count alone.)
    f_fade = 0, 0, 1;
    // Half the way to one scale for all numbers of men, by the results of our
    // own games: middlegame scores a little larger, endings smaller.
    // (Like idea: Stockfish, PlentyChess, Stormphrax, Integral, Hobbes, Clover, Pawnocchio,
    // Viridithas, Coda, Cinder; the sizes are counted on our games alone.)
    f_men = 1, 0, 1;
    // With two and more pairs of pawns locked face to face the evaluation shrinks,
    // the more so with few pieces: by the results of our own games such a lead is
    // worth less than its number says, whatever the fifty-move counter shows.
    f_locked = 0, 0, 1;
    // ----- Where our own games answer another way than the evaluation (ErrorReader) -----
    // Counted on 614,000 quiet positions of our own self-play, results against the
    // bundled network, both in the engine's centipawns; no outside engine had a say.
    // The side to move gets 6 centipawns less: the network makes too much of being
    // on move (by 6.3 +/- 0.4, the same in both sets of games).
    // (Like idea: Stockfish, Ethereal, Weiss.)
    f_e_tempo = 0, 0, 1;
    // The side that is the exchange up, a rook for a bishop or knight with the other
    // pieces equal in number whatever the pawns, gets 14 centipawns more: that much
    // the network misses (16.1 +/- 2.7; 14.6 +/- 2.8 where it says less than 200).
    f_e_exchange = 0, 0, 1;
    // A lead is worth more with the queens off (10.4% +/- 1.5) and with all pawns
    // on one wing (16.4% +/- 2.3), less with every passed pawn of either side
    // (3.5% +/- 0.6), beside other positions with as many men. With `f_locked` on
    // the figures are 10.8, 16.0 and 3.8, so the two multiply and can be told apart.
    // (Like idea: Stockfish, Ethereal, RubiChess, PlentyChess.)
    f_e_lead = 0, 0, 1;
    // ----- What a lead is worth by kind of position (ScaleRules) -----
    // The network's number is resized, in proportion, before the corrections, which
    // then learn in the new size. They repair none of the fault: in every kind they
    // add 1 to 5% to the number. Factors beside other positions with as many men,
    // from positions of our own searches played out by the engine against itself,
    // half-way between the ends of principal variations and nodes from anywhere.
    // In pawn endings (pawns on both sides) 0.70: 0.49 +/- 0.06 and 0.95 +/- 0.06.
    // (Pawn endings are treated as a kind of their own in the hand evaluations of
    // Stockfish 14, Ethereal and RubiChess too; the rule and its number are from our
    // own play-outs.)
    f_w_pawns = 0, 0, 1;
    // With a pawn of either side a step from promotion 0.84: 0.77 +/- 0.03 and
    // 0.92 +/- 0.06.
    f_w_seventh = 1, 0, 1;
    // With bishops and knights only, on both sides and more than two, 1.13: 1.17
    // +/- 0.06 and 1.09 +/- 0.09; with `f_e_lead` on it is still 1.16 and 1.08.
    f_w_minors = 0, 0, 1;
    // ----- Variants after the first night: the best rules taken further -----
    // As `f_t_near_hash` in quiescence, but up to 20 centipawns from the window
    // (first: 10), ...
    f_t_near_wide = 0, 0, 1;
    // ... or up to 40, ...
    f_t_near_far = 0, 0, 1;
    // ... or also by a hash score from a search of one ply (first: two).
    f_t_near_shallow = 0, 0, 1;
    // The same in the search itself, up to depth 6: a hash score from a ply more
    // than asked that lies within 10 of the window settles the node.
    f_t_near_main = 0, 0, 1;
    // Quiescence always tries the capture that takes back, even where it loses.
    f_qs_take_back = 0, 0, 1;
    // The search never leaves out the capture that takes back.
    // (Like idea: Stockfish, Viridithas, Caissa, Hobbes, Pawnocchio, Gaia, Triumviratus.)
    f_c_take_back = 0, 0, 1;
    // No killer move, and the quiet that cut is taught a quarter more instead.
    f_z_killer_taught = 0, 0, 1;
    // Exchanges know pins (`Position::held_back`); here the maps of attacks do: a pinned
    // piece of the opponent threatens nothing.
    // (Like idea: Stockfish, Cinder.)
    f_t_pin_danger = 0, 0, 1;
    // Reverse futility only where the network without corrections stands half the
    // margin above beta, or the hash table says so.
    f_c_rfp_raw_half = 0, 0, 1;
    // The moves of the plan are spared a whole ply less, not half.
    f_g_plan_full = 0, 0, 1;
    // Full window: a quarter ply more, not an eighth, in positions that were not
    // on the principal variation of the last iteration.
    f_m_young_more = 0, 0, 1;
    // A cut by the null move is told to the table half-way between the depth it
    // was tested at and the node's own.
    f_rhash_null_deep = 1, 0, 1;
    // A failed quiet's blame by its nodes, steeper: twice where it took over twice
    // those of the cutting move, half where it took under a quarter.
    f_o_costly_more = 0, 0, 1;
    // As `f_o_hang`, but only from depth 3 on: everywhere it cost 3.6% of speed.
    f_o_hang_deep = 0, 0, 1;
    // A late quiet to an attacked square that nothing else of ours guards is
    // looked at half a ply less. (Asked only of moves about to be searched.)
    // (Like idea: Hobbes, Pawnocchio.)
    f_o_hang_late = 0, 0, 1;
    // ----- ... and the worst turned round -----
    // Leaving hopeless nodes early lost (`f_s_low`): late moves are not spared
    // more because the evaluation lies below alpha.
    f_c_behind_even = 0, 0, 1;
    // Razoring more readily lost (`f_c_razor_fall`): where the evaluation is
    // falling, it asks near the leaves for a third more.
    f_c_razor_shy = 0, 0, 1;
    // Less depth for the first move at an expected cut node lost (`f_x_lead`): it
    // gets a sixth of a ply more, ...
    f_x_lead_more = 0, 0, 1;
    // ... or a quarter more where the hash result is nearly as deep.
    f_x_lead_near_more = 0, 0, 1;
    // As `f_x_lead_more`, but only for a first move that was not tested against
    // the others: of tested ones a ply more was right as often as wrong.
    // (Like idea: Koivisto, Triumviratus, Hobbes, Quanticade, Stormphrax, Reckless.)
    f_x_lead_untested = 0, 0, 1;
    // The size of the correction earns its place in the margins
    // (`f_z_doubt_margin`): half as strong again there, the same on average, ...
    f_x_doubt_more = 0, 0, 1;
    // ... and in those of razoring, hopeless captures and quiescence too.
    // (Like idea: Reckless, Gaia, Triumviratus.)
    f_x_doubt_wide = 0, 0, 1;
    // The lesson for a quiet that nothing answers earns (`f_z_upset`): half as
    // much again.
    f_x_upset_more = 0, 0, 1;
    // So does the correction by the moves one and four plies back
    // (`f_z_corr_four`): read half as strongly again.
    f_x_corr_four_more = 0, 0, 1;
    // Keeping a move of a failed node lost (`f_p_closest`): a move that the table
    // still holds from before is not tried first once the node has failed low.
    // (Like idea: Ethereal, Stockfish, Quanticade.)
    f_c_forget = 0, 0, 1;
    // ----- Damian's readers, second part: repaired forms, and pairs of old rules -----
    // As `f_l_let_go`, but not for attacking the man that has just moved, which
    // stands on a square it hit before (`f_l_chase` is about that).
    f_l_let_go_only = 0, 0, 1;
    // As `f_l_flee`, but only for a man that the last move has newly attacked.
    f_l_flee_new = 0, 0, 1;
    // As `f_t_check`, but only after a quiet move, not after a null move too.
    f_t_check_quiet = 0, 0, 1;
    // OLD RULES OFF, both at once: an expected cut node without a hash move is
    // neither shallower as a whole nor in its late moves.
    f_z_blind_both = 0, 0, 1;
    // OLD RULES OFF, both at once: neither a cutoff from the hash table nor a quiet
    // that nothing answers teaches anything.
    f_z_lessons_both = 0, 0, 1;
    // ----- Repairs: places where the code did not do what it says (SearchEyes) -----
    // Counts are per million nodes of self-play at 20,000 nodes a move.
    // A capture with a bad history has to lose nothing to come before the quiets,
    // not to win something: 12,136 that lose nothing were put behind them, and
    // 1,610 of those never tried, as quiescence and ProbCut see no more of them.
    // (`f_x_see_floor` says the same where captures are left out.) Not promotions.
    // (Like idea: Stockfish, Reckless, Stormphrax, Hobbes, Quanticade, Coda.)
    f_r2_picker = 0, 0, 1;
    // A queen that goes back along the line of the rook or bishop attacking it
    // has not escaped: 616 quiets were praised for that. (`f_o_loose_line` knows
    // it of unguarded pieces that nothing cheaper attacks.)
    f_r2_queen_line = 0, 0, 1;
    // A hopeless quiet ends the quiets behind it, but not the checks, which that
    // rule lets pass: 2,967 times one stood there. (`f_x_fut_attack` asks which
    // quiet ends them, `f_y_called` which of the rest are asked again.)
    // (Like idea: Stockfish 8, Coda.)
    f_r2_futile_checks = 0, 0, 1;
    // A node whose hash move is being tested against the others has one. Late
    // moves lost depth there as if it had none (22,817), and not for its being a
    // capture (8,809). (With `f_z_cut_blind` or `f_z_blind_both` no node loses
    // depth for that, and only the second half of this rule is left.)
    // (Like idea: Stockfish, Reckless, Coda.)
    f_r2_singular_hash = 0, 0, 1;
    // The swing of the evaluation teaches by how far it is from the mean swing,
    // which follows the search, so the lessons add up to nothing: they were -427
    // on average, and all histories sank, the further the longer a search ran.
    // (`f_x_swing` takes off a fixed 60. This one silences it.)
    f_r2_swing_level = 0, 0, 1;
    // A move that was the best until a later one cut is blamed like the others
    // tried before that one: 356.
    // (Like idea: Ethereal, Berserk, Weiss, Alexandria.)
    f_r2_overtaken = 0, 0, 1;
    // The test of the hash move leaves the count of cutoffs two plies on as it
    // found it, for the moves after it read that count: 2,450.
    // (Like idea: Gaia.)
    f_r2_test_cutoffs = 0, 0, 1;
    // Quiescence in check: when enough quiets were tried, the losing captures
    // behind them still are: 79 to 136 times one stood there. (`f_rqs_evade`,
    // `f_p_evasion` and `f_v_evade` say how many quiets are enough.)
    // (Like idea: Stormphrax, Berserk, Stockfish.)
    f_r2_evasion_captures = 0, 0, 1;
    // Quiescence does not pull a score towards a beta that is a mate: 160, more
    // where games are played to their end.
    // (Like idea: Reckless, PlentyChess, Alexandria.)
    f_r2_mated_beta = 0, 0, 1;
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
    // ----- Where depth goes -----
    // Counted in our own games at 300,000 nodes a move: first looks drawn by lot and
    // asked again in a copy of the process, 230,000 late ones that had failed at full
    // depth, 860,000 one ply deeper, and 125,000 first moves one or two plies deeper.
    // "Pays 0.6" means that more depth turns 0.6 times as many answers for the same
    // nodes as in other looks at the same kind of node, with the same depth left and
    // spared as much. The first figure is for the full depth, the second for one ply;
    // 95% ranges are a factor of 1.2 to 1.4 each way for the first and 1.1 to 1.25
    // for the second, taking the looks as independent.
    // Late moves by our evaluation after them, held against the best of the late moves
    // before them: 90 or more below it a ply less (every second late look; pays 0.4
    // and 0.55), better than it half a ply back (pays 1.7 and 1.2).
    // (Like idea: Stockfish.)
    f_d3_beside_best = 0, 0, 1;
    // A late move after which our evaluation is more than 100 below alpha gets a ply
    // less, on top of what the distance takes off: one ply pays 0.16. Half of all
    // late looks are such.
    // (Like idea: Incipit, Coda.)
    f_d3_far_below = 0, 0, 1;
    // The first late move of a node gets a ply back: it is the next in line if the
    // first move fails. Pays 1.7 and 1.8, the one after it 1.2.
    // (Like idea: Stockfish 12.)
    f_d3_next_in_line = 0, 0, 1;
    // Where no cut was expected and an earlier late move was refuted only by the third
    // reply or a later one, the rest get a ply back: the opponent's answers are hard
    // to find here. Pays 2.7 and 2.5.
    f_d3_hard_won = 0, 0, 1;
    // Where no cut was expected but their move here stood third or later in its
    // list, late moves get a ply back: the place was not foreseen. Pays 2.7 and 2.5.
    // (Like idea: Stockfish 9 to 16, RubiChess.)
    f_d3_late_guest = 0, 0, 1;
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
    // Once a move has raised alpha on the principal variation, the later ones get a ply
    // less: pay 0.55 and 0.43. (Known in public engines, which take depth off after a
    // new best move there. A ply for each such move read -3.5 +/- 5.0 in our search
    // of 16 December.)
    // (Like idea: Altair, Stormphrax, Viridithas, Stockfish.)
    f_d3_raised = 0, 0, 1;
    // Late looks near the leaves up to half a ply deeper, those with more than
    // seven plies left up to half a ply shallower: a root score that moves for it
    // costs fifteen to twenty times the nodes at ten plies that it costs at four.
    f_d3_tilt = 0, 0, 1;
    // After a late quiet of our own that was spared two plies, and while the evaluation
    // does not rise, late moves get half a ply less: pay 0.6 and 0.5.
    // (`f_r_two_late` gives half a ply back where it rises.)
    f_d3_after_late = 0, 0, 1;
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
    // ----- Third round: moves and nodes left out at depth 3 to 10 (`f_c3_*`) -----
    // Counts from our own games at 300,000 nodes a move. Of 11,600 nodes about to fail
    // low with moves left out each such move was searched in full, in a copy of the
    // process: 313 of 230,000 would have turned the node. 170,000 late moves that were
    // searched, with their nodes, and 55,000 nodes searched again two plies deeper.
    // "Price" is nodes for each move that beats alpha, 1 what late quiets cost on
    // average at that depth. Out of check, and at null windows but for one rule.
    // One sign stands above all others: where the evaluation after the move lies. Of
    // the moves left out 1 in 100 comes up to alpha there, and it holds half of those
    // that would have turned the node. (Classic futility asks the evaluation before
    // the move.) The first six leave out more, no move that checks or attacks a
    // dearer piece from a safe square, ...
    // From the fifth move on a quiet after which the evaluation lies 75 or more below
    // alpha is left out, not reduced. 4 of 84,000 such looks beat alpha. They are 10 to
    // 20% of the nodes of late quiets, but 97 in 100 took a single node; what the others
    // hold is 1.5% at depth 6 to 8, 5% at 9 and 10. So nodes to depth 13 fall by 10%, work
    // by 1 +/- 3%. (At depth 11 and 12 the price is 3.)
    // (Like idea: Incipit, Coda, Koivisto.)
    f_c3_sunk = 0, 0, 1;
    // The same for the second to fourth move where it lies 120 or more below: 1 of
    // 8,900 beat alpha, 2 to 3% of the nodes.
    // (Like idea: Incipit, Coda, Koivisto.)
    f_c3_sunk_early = 0, 0, 1;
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
    f_h3_out = 0, 0, 1;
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
    // The result of a single ply teaches nothing: it is the evaluation of a
    // neighbour, with the same faults.
    // (Not to be drawn: beside `f_b_twice`, `f_z_four`, `f_y_called` and `f_e_tempo`
    // one position of 100 made the search explode in one run of five.)
    f_v3_tip = 0, 0, 1;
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
    f_r3_stop_high = 0, 0, 1;
    // Clock: an iteration begun after 0.7 of the time is the last in two of three
    // cases. From there on the best move is searched a ply less deep and the
    // others as before: only they can still change the answer.
    f_r3_last_asks = 0, 0, 1;
    // Clock: a score that is the same after six iterations wins 42% less time than
    // one that moved by a centipawn: 13 to 16% of the searches, 5 to 7% of the
    // time, and three times the nodes changed the move in 2 of 134.
    // (Like idea: Alexandria, Reckless, Quanticade, Hobbes, Pawnocchio, Starzix.)
    f_r3_still = 0, 0, 1;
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
    // The clock by the noise, 0.8 to 1.25 times: two plies on the score has moved
    // by 3 centipawns after the quietest fifth of the searches, by 16 after the noisiest.
    // (Like idea: older Stockfish.)
    f_o4_noise_clock = 0, 0, 1;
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
    // The refit itself, half of the way: in the order of the quiets a check counts a
    // third more, a piece saved half more, an attack on something dearer nearly three
    // times as much. (Tuning by games had left all three where they are.)
    // (Like idea: Stockfish, Reckless, Coda.)
    f_g3_order_signs = 0, 0, 1;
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
    // A lead of any size cuts if their move stood eighth or later in its list, our
    // evaluation rises and nothing cheaper attacks a piece of ours: 0.46 +/- 0.05.
    // (Without the first 6.4, without the second 0.7, without the third 0.6.)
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
    f_c4_good_late = 0, 0, 1;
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
    // Late moves by how far below alpha a shallower "at most" lies: within 5 a node that
    // fails low is wrong in 20 to 26%, from 21 on in 2 to 6%. Half a ply more, half a ply
    // less. (`f_r_known_low` gave them all less, and lost.)
    f_h4_how_low = 0, 0, 1;
    // That "at most" within 20 of alpha, but the evaluation at beta or above: a node that
    // fails low there is wrong in 27 to 41%. Half a ply more for late moves.
    f_h4_contested = 0, 0, 1;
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
    // Twenty half-moves without a pawn move or capture at the root, and the last four
    // scores within 20: as long as neither comes, the evaluation counts 27/32. A lead
    // was worth 0.81 to 0.86 there if a quiet move followed, 0.9 to 1 after a pawn move.
    // (`f_fade` and `f_s_locked` ask for the counter in the tree, not for the game.)
    f_v4_stood = 0, 0, 1;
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
    // Clock: half the time where the last four searches came to scores within 8 of
    // level. Three times the nodes changed the move there 0.47 (+/- 0.17) times as often
    // as the clock's own facts promise, and won 0.04 thousandths, not 0.24 (14,500
    // searches in 236 games). A tenth of all moves. (Overlaps with `f_r3_still`.)
    f_v4_clock_level = 0, 0, 1;
    // Clock: a quarter more time where the score is 4 or more below that of our last
    // search, a fifth less where it is as much above. In the same count three times the
    // nodes changed the move 1.10 and 0.85 times as often as promised, and won 1.2 and
    // 0.7 times as much. (That a falling score deserves time is an old, common idea.)
    f_v4_clock_fall = 0, 0, 1;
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
