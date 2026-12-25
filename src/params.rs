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
    // Size of the correction, per 32 centipawns.
    eff_doubt = 235, -500, 2000, 90.0;
    // How far the evaluation lies below alpha, per 256 centipawns.
    eff_behind = 169, -500, 1500, 80.0;
    // Facts about the move: its history (divisor), a hash move that is a
    // capture, a direct check, danger and its relief.
    eff_hist_quiet = 11154, 3000, 20000, 600.0;
    eff_hist_noisy = 6478, 2500, 14000, 550.0;
    eff_tt_noisy = 905, 0, 3072, 110.0;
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

    // ----- Leaving nodes early -----
    // Evaluation above beta by mult * depth + curve * depth^2 / 16.
    rfp_margin = 45, 8, 150, 5.0;
    rfp_curve = 13, 0, 80, 4.0;
    rfp_better = 59, 0, 150, 7.0;
    rfp_swing = 20, 0, 100, 5.0;
    rfp_doubt = 40, 0, 512, 24.0;
    rfp_quiet = 20, 0, 120, 6.0;
    rfp_keep = 58, 0, 100, 6.0;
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
    // An expected cut node without a hash move is searched a ply shallower.
    f_blind_ply = 1, 0, 1;

    // ----- Rules on trial: the clock (judged on the real clock only) -----
    // 15% more time for every move: two seconds of ten were left at the end.
    // Without effect with moves to go: there the last ones would pay for it.
    f_k_more = 0, 0, 1;
    // More time where more thinking changed most by our count (15 to 30 men),
    // less with every man on the board, few men, or a decided game. With moves
    // to go the men count against those of the other moves before the control.
    f_k_worth = 0, 0, 1;
    // The whole increment is planned for the move that earns it, not 3/4.
    f_k_inc = 0, 0, 1;
    // The clock is shared among as many moves as there are men, from 22 down to
    // 10: what is left when the game ends has bought nothing.
    f_k_rest = 0, 0, 1;
    // Moves to go: the last ten moves before the control keep only one share
    // back, not two. Without effect on a clock with an increment.
    f_k_period = 0, 0, 1;
    // Moves to go: a move before the control counts by the chance that the game
    // gets that far. After the first control ours last half a period on average.
    // (Like idea: Stockfish 2 to 11, Triumviratus, Coda.)
    f_k_ending = 0, 0, 1;
    // An iteration only starts if its end is likely to lie nearer to the
    // target than its beginning.
    f_k_nearest = 0, 0, 1;
    // Past 1.5 targets the search ends between two root moves, once one move
    // of the iteration has held: the rest would mostly confirm it.
    f_k_cut = 0, 0, 1;
    // The hard stop comes after six shares of the clock instead of four: today's
    // stopping rule asks for more than four more often than the old one did.
    f_k_late = 0, 0, 1;
    // The hard stop waits half as long again while no root move has reached
    // the window: the move at hand has just been refuted.
    f_k_trouble = 0, 0, 1;
    // More time the more nodes a single rival of the best move took.
    f_k_rival = 0, 0, 1;
    // Less time after the reply that our line expected, more after another:
    // the hash table knows the one position and not the other.
    f_k_foreseen = 0, 0, 1;

    // A second set, from where a doubling of time won points in our own games
    // and from the searches logged for the stopping rule.
    // 30% less time with 31 or 32 men and 15% less with 27 to 30: a second
    // there buys a third of what it buys around the thirtieth move.
    // (Like idea: Triumviratus, Altair.)
    f_k_early = 0, 0, 1;
    // 20% more time with 19 to 22 men and 40% more with 18 or fewer: today's
    // rule asks for little there and leaves a sixth of the clock unused.
    // Without effect with moves to go: there it would starve the last ones.
    // (Like idea: RubiChess, Triumviratus.)
    f_k_fewer = 0, 0, 1;
    // A quarter less time for a move that has led since the first tenth of the
    // search, a tenth more for a younger one. (That a move which stands
    // needs less time is in common use, mostly as a count of iterations.)
    // (Like idea: Stockfish 9 and 10.)
    f_k_lead = 0, 0, 1;
    // The best move's share of the nodes counts more steeply.
    // (Like idea: Incipit.)
    f_k_steep = 0, 0, 1;
    // The engine keeps the average of its own searches at what they aim for
    // (`Even` in search.rs), so that no new search ages tm_travel again.
    f_k_even = 0, 0, 1;
    // The clock is planned over the moves that will probably come, each counted
    // with what our searches take of a target with so many men. The later ones
    // leave a third to a half of theirs, so today's may ask for it.
    // With f_k_even, which wants the same, both act, the one on the target and
    // the other on the stopping rule. The plan then adds a fifth at most, not a
    // half, and without an increment nothing, so that the two together do not
    // starve the last moves. The most a move may take off the clock stays.
    // (Like idea: Stockfish 2 to 11, Triumviratus, Coda, Caissa, Cinder.)
    f_k_plan = 0, 0, 1;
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
