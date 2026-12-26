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

/// Values that nothing changes in this round, constants in every build.
macro_rules! constants {
    ($($name:ident = $default:expr, $min:expr, $max:expr $(, $step:expr)?;)*) => {
        $(#[allow(dead_code)]
        #[inline(always)]
        pub fn $name() -> i32 {
            $default
        })*
    };
}

constants! {
    asp_score = 16000, 3000, 100000, 1500.0;
    asp_grow = 76, 16, 256, 7.0;
    draw_share = 14, 0, 128, 3.0;
    draw_most = 14, 0, 60, 2.5;
    plan_moves = 4, 0, 16, 0.7;
    plan_from = 8, 1, 24, 1.0;
    hist_w_main = 88, 32, 256, 10.0;
    hist_w_pawn = 80, 0, 256, 10.0;
    hist_w_one = 136, 32, 256, 10.0;
    hist_w_two = 129, 32, 256, 10.0;
    hist_w_four = 99, 0, 256, 10.0;
    hist_w_low = 142, 0, 512, 20.0;
    hist_mult = 358, 100, 900, 25.0;
    hist_sub = 197, -200, 700, 30.0;
    hist_max = 2803, 1000, 5000, 160.0;
    malus_mult = 433, 100, 900, 25.0;
    malus_sub = 143, -200, 700, 30.0;
    malus_max = 2125, 800, 5000, 160.0;
    malus_dear = 211, 32, 512, 14.0;
    malus_cheap = 124, 0, 256, 7.0;
    capt_mult = 342, 100, 900, 25.0;
    capt_sub = 196, -200, 700, 30.0;
    capt_max = 2421, 800, 5000, 160.0;
    cont_rate = 112, 12, 128, 7.0;
    pawn_rate = 128, 12, 128, 7.0;
    hash_blame = 0, 0, 100, 5.0;
    hist_surprise = 2, 0, 4, 0.4;
    learn_deep = 67, 0, 400, 20.0;
    hist_keep = 88, 40, 100, 3.0;
    hist_swing = 10, 0, 24, 1.0;
    swing_most = 1192, 200, 5000, 110.0;
    upset_step = 101, 0, 400, 15.0;
    upset_max = 1882, 0, 8000, 200.0;
    upset_from = 4, 1, 20, 1.0;
    order_check = 9004, 0, 24000, 800.0;
    order_threat = 971, 0, 2400, 90.0;
    order_attack = 2819, 0, 16000, 600.0;
    order_hit = 133, 0, 512, 14.0;
    order_victim = 252, 100, 600, 22.0;
    order_good = 21, 0, 60, 2.5;
    eval_shallow = 66, 0, 128, 7.0;
    corr_pawn = 188, 0, 600, 24.0;
    corr_nonpawn = 252, 0, 600, 24.0;
    corr_minor = 75, 0, 400, 20.0;
    corr_moves = 171, 0, 400, 20.0;
    corr_moves4 = 96, 0, 400, 20.0;
    corr_sum_gain = 46, 8, 160, 5.0;
    corr_sum_rate = 64, 8, 128, 5.0;
    corr_limit = 44, 12, 127, 4.0;
    corr_clip = 106, 32, 512, 10.0;
    corr_bits = 16, 12, 16;
    men_share = 125, 0, 512, 16.0;
    worth_seventh = 871, 400, 1300, 20.0;
    rights_short = 4, -40, 40;
    rights_long = 2, -40, 40;
    rights_short_lost = -22, -80, 40;
    rights_long_lost = -13, -80, 40;
    fade = 513, 0, 2048, 90.0;
    eff_quiet_base = 31, -120, 250, 9.0;
    eff_quiet_div = 259, 150, 400, 12.0;
    eff_noisy_base = -10, -150, 120, 9.0;
    eff_noisy_div = 330, 200, 550, 16.0;
    eff_cut = 2261, 0, 4096, 130.0;
    eff_cut_blind = 483, 0, 3072, 110.0;
    eff_all = -261, -1024, 2048, 100.0;
    eff_in_check = 382, -1000, 2048, 100.0;
    eff_pv = 994, 0, 6000, 160.0;
    eff_ttpv = 833, 0, 5000, 140.0;
    eff_ttpv_score = 462, -500, 4000, 100.0;
    eff_ttpv_depth = 227, -500, 4000, 100.0;
    eff_worse = 1404, 0, 3072, 110.0;
    mark_spread = 0, 0, 8;
    eff_doubt = 485, -500, 2000, 90.0;
    eff_behind = 186, -500, 1500, 80.0;
    eff_hist_quiet = 10859, 3000, 20000, 600.0;
    eff_hist_noisy = 6478, 2500, 14000, 550.0;
    eff_tt_noisy = 905, 0, 3072, 110.0;
    eff_check = 1020, 0, 3072, 110.0;
    eff_danger = 23, -100, 400, 20.0;
    eff_attack = 414, -500, 2048, 90.0;
    eff_recapture = 658, -500, 2500, 100.0;
    eff_road = 845, -500, 3072, 200.0;
    eff_idle = 593, -500, 2048, 130.0;
    eff_plan = 438, -500, 2048, 90.0;
    eff_cutoffs = 364, 0, 900, 40.0;
    eff_after = 676, -300, 1500, 70.0;
    eff_child_good = 978, -500, 3072, 110.0;
    eff_child_bad = 771, -500, 3072, 110.0;
    eff_threat = 512, -500, 2048, 90.0;
    threat_loss = 100, 0, 400, 14.0;
    eff_unseen = 425, -500, 2048, 90.0;
    eff_steps = 632, -500, 2048, 110.0;
    steps_late = 1950, 0, 6000, 180.0;
    eff_back = 924, -500, 3072, 150.0;
    eff_refute = 1059, -500, 3072, 180.0;
    refute_moves = 8, 1, 40, 1.2;
    eff_gap = 262, -300, 2000, 80.0;
    eff_alone = -1, -1024, 2048, 100.0;
    eff_raised = 295, -500, 2048, 90.0;
    eff_over = 434, 0, 960, 100.0;
    eff_many = 0, 0, 24, 2.0;
    eff_pv_share = 43, 0, 128, 8.0;
    eff_ttpv_share = 31, 0, 128, 8.0;
    eff_pv_first = 138, 0, 512, 40.0;
    eff_pv_after = 516, 0, 1024, 60.0;
    eff_first = 3328, 1500, 6000, 200.0;
    lead_depth = 5, 2, 14, 0.6;
    lead_high = 286, 0, 1024, 40.0;
    again_deeper = 45, 5, 150, 6.0;
    again_shallower = 22, 0, 60, 3.0;
    again_expected = 31, -100, 400, 12.0;
    again_leaf = 17, 0, 150, 3.5;
    again_back = 2901, 1024, 8000, 300.0;
    again_drop = 110, 20, 500, 25.0;
    prune_depth = 60, 5, 60, 1.0;
    prune_node = 495, 0, 1200, 60.0;
    prune_mark = 444, -500, 2000, 60.0;
    lmp_mark = 100, 40, 150, 5.0;
    fut_base = 81, 0, 250, 12.0;
    fut_mult = 65, 15, 200, 6.0;
    fut_doubt = 99, 0, 512, 24.0;
    cfut_base = 251, 0, 600, 24.0;
    cfut_mult = 200, 30, 500, 18.0;
    lmp_base = 6, 0, 12, 0.7;
    lmp_mul = 142, 40, 250, 8.0;
    lmp_worse = 47, 25, 100, 4.0;
    lmp_few = 96, 32, 256, 5.0;
    lmp_praised = 247, 128, 1024, 20.0;
    lmp_rivals = 4, 1, 12, 0.6;
    promise_unit = 26, 5, 200, 2.5;
    promise_most = 8, 0, 40, 0.8;
    promise_spare = 243, 0, 1000, 20.0;
    hist_prune = 4860, 500, 10000, 350.0;
    hist_spare = 5930, 0, 20000, 700.0;
    see_quiet = 15, 3, 60, 2.2;
    see_hung = 214, 0, 800, 25.0;
    see_noisy = 85, 15, 220, 8.0;
    see_hist = 16, 0, 64, 3.0;
    se_depth = 7, 3, 10, 0.5;
    se_known = 4, 1, 8, 0.4;
    se_share = 45, 30, 75, 2.5;
    se_margin = 9, 2, 48, 1.5;
    se_former = 8, 0, 48, 2.5;
    se_second = 22, 0, 120, 5.0;
    se_third = 148, 0, 600, 12.0;
    se_pv = 110, 0, 400, 16.0;
    se_doubt = 71, 0, 256, 12.0;
    se_most = 10, 4, 40, 2.0;
    se_neg_beta = 1985, 0, 4096, 150.0;
    se_neg_cut = 2073, 0, 4096, 150.0;
    se_neg_alpha = 1048, 0, 3072, 120.0;
    se_multi = 60, 0, 100, 6.0;
    blind_from = 4, 2, 12, 0.4;
    beta_weight = 123, 0, 1024, 14.0;
    rfp_margin = 42, 8, 150, 5.0;
    rfp_curve = 41, 0, 80, 4.0;
    rfp_better = 78, 0, 150, 7.0;
    rfp_swing = 31, 0, 100, 5.0;
    rfp_doubt = 74, 0, 512, 24.0;
    rfp_quiet = 26, 0, 120, 6.0;
    rfp_keep = 56, 0, 100, 6.0;
    nmp_base = 5094, 2048, 8192, 250.0;
    nmp_slope = 369, 100, 700, 25.0;
    nmp_eval_div = 183, 80, 500, 16.0;
    nmp_most = 3072, 512, 8192, 250.0;
    nmp_margin_base = 104, 0, 400, 20.0;
    nmp_margin_depth = 30, 0, 60, 2.5;
    null_told = 64, 0, 128, 7.0;
    calm_depth = 6, 2, 16, 0.5;
    calm_lead = 13, -100, 300, 4.0;
    nmp_few = 12, 0, 30, 1.0;
    nmp_look = 75, 20, 100, 5.0;
    f_null_check = 1, 0, 1;
    probcut_depth = 5, 1, 8, 0.5;
    probcut_less = 5, 1, 8, 0.4;
    probcut_margin = 182, 40, 400, 14.0;
    probcut_better = 33, 0, 150, 8.0;
    qs_near_depth = 3, 1, 8, 0.4;
    qs_near_beta = 10, 0, 80, 2.0;
    qs_near_alpha = 14, 0, 80, 2.0;
    qs_evasions = 1, 1, 6, 0.3;
    promise_evade = 50, 0, 400, 6.0;
    qs_fut = 156, 30, 450, 12.0;
    qs_victim = 100, 30, 140, 5.0;
    qs_see = -33, -150, 100, 9.0;
    qs_moves = 3, 1, 12, 0.6;
    qs_keep = 59, 0, 100, 6.0;
    path_one = 4, -64, 96, 16.0;
    path_two = -1, -64, 96, 16.0;
    eff_swing = 108, -2000, 2000, 140.0;
    eff_men = 41, -480, 640, 80.0;
    eff_ply = -51, -1000, 1000, 100.0;
    eff_place = 183, -1500, 1500, 150.0;
    eff_short = -503, -2000, 2000, 140.0;
    eff_settled = 58, -1500, 1500, 70.0;
    lmp_trend = -9, -100, 100, 6.0;
    fut_trend = 152, -300, 300, 30.0;
    fut_men = -16, -140, 200, 20.0;
    see_behind = -7, -128, 256, 20.0;
    rfp_trend = 7, -200, 200, 20.0;
    rfp_men = -15, -150, 150, 30.0;
    rfp_place = -5, -160, 160, 16.0;
    rfp_hung = 20, -150, 200, 20.0;
    nmp_trend = -14, -200, 200, 20.0;
    nmp_doubt = 21, -200, 256, 16.0;
    nmp_men = -11, -900, 900, 90.0;
    probcut_doubt = -10, -200, 256, 16.0;
    se_trust = -28, -100, 100, 14.0;
    se_lead = -6, -200, 200, 30.0;
    se_over = 191, -2000, 2000, 200.0;
    qs_doubt = 35, -300, 400, 30.0;
    qs_men = 2, -120, 120, 10.0;
    tm_soft = 82, 30, 120, 4.0;
    tm_share = 110, 101, 160, 3.0;
    tm_travel = 740, 150, 1500, 25.0;
    tm_taken_men = 14, 0, 40, 2.0;
    tm_taken_div = 41, 28, 80, 2.0;
    tm_men_kept = 975, 950, 995, 2.5;
    tm_end_men = 24, 8, 32, 1.5;
    tm_end_div = 440, 150, 2000, 40.0;
    tm_plan_least = 70, 40, 100, 3.0;
    tm_plan_most = 150, 100, 250, 6.0;
    tm_plan_bare = 110, 100, 130, 2.0;
    tm_plan_inc = 50, 0, 1000;
    tm_horizon = 200, 40, 400;
    tm_ahead = 50, 0, 100, 5.0;
    smp_late = 0, 0, 10000;
    f_blind_ply = 1, 0, 1;
    f_d5_stride = 0, 0, 1;
    f_d5_capture_level = 0, 0, 1;
    f_d5_bar = 0, 0, 1;
    f_d5_contested = 0, 0, 1;
    f_d5_second = 0, 0, 1;
    f_l3_quiet = 0, 0, 1;
    f_l3_quiet_point = 0, 0, 1;
    f_l3_quiet_proof = 0, 0, 1;
    f_l3_after_trade = 0, 0, 1;
    f_l3_even_trade = 0, 0, 1;
    f_l3_narrow_capture = 0, 0, 1;
    f_l3_near_doubt = 0, 0, 1;
    f_l3_late_threat = 0, 0, 1;
    f_l3_won_piece = 0, 0, 1;
    f_l3_expected = 0, 0, 1;
    f_t3_beyond = 0, 0, 1;
    f_t3_near_sides = 0, 0, 1;
    f_t3_pat_place = 0, 0, 1;
    f_t3_rfp_expected = 0, 0, 1;
    f_t3_rfp_unexpected = 0, 0, 1;
    f_t3_null_raw = 0, 0, 1;
    f_t3_known_lost = 0, 0, 1;
    f_t3_after_hash = 0, 0, 1;
    f_t3_corr_far = 0, 0, 1;
    f_t3_corr_minor = 0, 0, 1;
    f_d3_worn_mark = 0, 0, 1;
    f_d3_choice = 0, 0, 1;
    f_d3_tilt = 0, 0, 1;
    f_d3_rivals = 0, 0, 1;
    f_d3_old_answer = 0, 0, 1;
    f_d3_against_odds = 0, 0, 1;
    f_d3_cousins = 0, 0, 1;
    f_m3_audition = 0, 0, 1;
    f_m3_audition_low = 0, 0, 1;
    f_m3_capture_waits = 0, 0, 1;
    f_m3_first_lesson = 0, 0, 1;
    f_m3_near_safe = 0, 0, 1;
    f_m3_meets = 0, 0, 1;
    f_m3_remedies = 0, 0, 1;
    f_m3_louder = 0, 0, 1;
    f_m3_good_history_only = 0, 0, 1;
    f_m3_level = 0, 0, 1;
    f_a3_no_capture_futility = 0, 0, 1;
    f_a3_no_deeper = 0, 0, 1;
    f_a3_count_captures = 0, 0, 1;
    f_a3_few_terms = 0, 0, 1;
    f_a3_sunk_rest = 0, 0, 1;
    f_a3_ask_network = 0, 0, 1;
    f_a3_short_answer = 0, 0, 1;
    f_a3_costly_capture = 0, 0, 1;
    f_a3_unexpected = 0, 0, 1;
    f_a3_expected_twice = 0, 0, 1;
    f_a3_unseen_more = 0, 0, 1;
    f_a3_back_more = 0, 0, 1;
    f_a3_half_upper = 0, 0, 1;
    f_a3_plan_long = 0, 0, 1;
    f_a3_evade_close = 0, 0, 1;
    f_a3_count_side = 0, 0, 1;
    f_c3_sunk_capture = 0, 0, 1;
    f_c3_idle = 0, 0, 1;
    f_c3_vain = 0, 0, 1;
    f_c3_foretold = 0, 0, 1;
    f_c3_glance = 0, 0, 1;
    f_c3_glance_first = 0, 0, 1;
    f_c3_glance_main = 0, 0, 1;
    f_c3_bad_history = 0, 0, 1;
    f_c3_calm_lead = 0, 0, 1;
    f_h3_leaves = 0, 0, 1;
    f_h3_answers = 0, 0, 1;
    f_h3_strikes = 0, 0, 1;
    f_h3_in = 0, 0, 1;
    f_h3_count = 0, 0, 1;
    f_h3_lead_prey = 0, 0, 1;
    f_h3_lead_hung = 0, 0, 1;
    f_h3_same_reply = 0, 0, 1;
    f_h3_passed = 0, 0, 1;
    f_h3_order = 0, 0, 1;
    f_h3_capture = 0, 0, 1;
    f_h3_blame = 0, 0, 1;
    f_h3_gives = 0, 0, 1;
    f_x3_first_fails = 0, 0, 1;
    f_x3_retake_cheap = 0, 0, 1;
    f_x3_unexpected = 0, 0, 1;
    f_x3_unexpected_quiet = 0, 0, 1;
    f_x3_near_miss = 0, 0, 1;
    f_x3_duty = 0, 0, 1;
    f_x3_elsewhere = 0, 0, 1;
    f_x3_passer = 0, 0, 1;
    f_x3_sac_leaf = 0, 0, 1;
    f_x3_prob_retake = 0, 0, 1;
    f_v3_capture = 0, 0, 1;
    f_v3_left = 0, 0, 1;
    f_v3_expected = 0, 0, 1;
    f_v3_both = 0, 0, 1;
    f_v3_few_fast = 0, 0, 1;
    f_v3_heavy = 0, 0, 1;
    f_v3_outward = 0, 0, 1;
    f_v3_handed = 0, 0, 1;
    f_v3_remembered = 0, 0, 1;
    f_v3_few_men = 0, 0, 1;
    f_v3_side = 0, 0, 1;
    f_v3_against = 0, 0, 1;
    f_v3_slide = 0, 0, 1;
    f_v3_hope = 0, 0, 1;
    f_v3_across = 0, 0, 1;
    f_r3_high_ends = 0, 0, 1;
    f_r3_resume = 0, 0, 1;
    f_r3_rival = 0, 0, 1;
    f_r3_leader_fell = 0, 0, 1;
    f_r3_aftermath = 0, 0, 1;
    f_r3_stands = 0, 0, 1;
    f_r3_stride = 0, 0, 1;
    f_r3_width = 0, 0, 1;
    f_r3_low_shallow = 0, 0, 1;
    f_r3_sure = 0, 0, 1;
    f_r3_age_by_work = 0, 0, 1;
    f_r3_last_asks = 0, 0, 1;
    f_r3_still = 0, 0, 1;
    f_o4_tide_lead = 0, 0, 1;
    f_o4_tide_proof = 0, 0, 1;
    f_o4_tide_depth = 0, 0, 1;
    f_o4_tide_hope = 0, 0, 1;
    f_o4_tide_leaf = 0, 0, 1;
    f_o4_band_capture = 0, 0, 1;
    f_o4_noise_lead = 0, 0, 1;
    f_o4_noise_count = 0, 0, 1;
    f_o4_noise_window = 0, 0, 1;
    f_o4_noise_corr = 0, 0, 1;
    f_o4_swing_unit = 0, 0, 1;
    f_g3_quiet_null = 0, 0, 1;
    f_g3_quiet_two = 0, 0, 1;
    f_c4_late_rising = 0, 0, 1;
    f_c4_near_line = 0, 0, 1;
    f_c4_capture_rising = 0, 0, 1;
    f_c4_known_quiet = 0, 0, 1;
    f_c4_first_eight = 0, 0, 1;
    f_c4_short_near = 0, 0, 1;
    f_c4_deep_calm = 0, 0, 1;
    f_h4_ask_again = 0, 0, 1;
    f_h4_same_question = 0, 0, 1;
    f_h4_at_least = 0, 0, 1;
    f_h4_second_word = 0, 0, 1;
    f_h4_near_least = 0, 0, 1;
    f_h4_whole_least = 0, 0, 1;
    f_v4_again = 0, 0, 1;
    f_v4_foreseen = 0, 0, 1;
    f_v4_riser = 0, 0, 1;
    f_v4_better = 0, 0, 1;
    f_v4_fresh_man = 0, 0, 1;
    f_v4_forget = 0, 0, 1;
    f_h4_whole_deep = 0, 0, 1;
    f_h4_contested = 0, 0, 1;
    f_w4_empty_square = 0, 0, 1;
    f_w4_prob_short = 0, 0, 1;
    f_w4_sure_alone = 0, 0, 1;
    f_w4_calm_far = 0, 0, 1;
    f_w4_calm_marked = 0, 0, 1;
    f_w4_check_cut = 0, 0, 1;
    f_w4_cut_again = 0, 0, 1;
    f_y4_falling_count = 0, 0, 1;
    f_y4_main_blind = 0, 0, 1;
    f_y4_leaf_count = 0, 0, 1;
    f_y4_trend_two = 0, 0, 1;
    f_y4_first_whole = 0, 0, 1;
    f_y4_check_trend = 0, 0, 1;
    f_y4_third_ply = 0, 0, 1;
    f_y4_alone_doubt = 0, 0, 1;
    f_y4_mark_share = 0, 0, 1;
    f_y4_one_table = 0, 0, 1;
    f_y4_foreseen = 0, 0, 1;
    f_y4_root_second = 0, 0, 1;
    f_y4_danger = 0, 0, 1;
    f_q4_evade_hoped = 0, 0, 1;
    f_q4_evade_own = 0, 0, 1;
    f_q4_trade_ply = 0, 0, 1;
    f_q4_old_no = 0, 0, 1;
    f_q4_check_hoped = 0, 0, 1;
    f_q4_pat_unhoped = 0, 0, 1;
    f_q4_shown = 0, 0, 1;
    f_q4_spare_table = 0, 0, 1;
    f_u4_capture_word = 0, 0, 1;
    f_u4_narrow = 0, 0, 1;
    f_u4_unanswered = 0, 0, 1;
    f_u4_swing_reply = 0, 0, 1;
    f_u4_capture_reply = 0, 0, 1;
    f_u4_evasion = 0, 0, 1;
    f_u4_corr_even = 0, 0, 1;
    f_g4_after = 0, 0, 1;
    f_g4_after_capture = 0, 0, 1;
    f_g4_forgone = 0, 0, 1;
    f_g4_swing = 0, 0, 1;
    f_g4_lesson = 0, 0, 1;
    f_g4_lesson_capture = 0, 0, 1;
    f_g4_lead = 0, 0, 1;
    f_g4_null_known = 0, 0, 1;
    f_g4_uncover = 0, 0, 1;
    f_g4_amends = 0, 0, 1;
    f_g4_qs_amends = 0, 0, 1;
    f_p4_again = 0, 0, 1;
    f_p4_again_twice = 0, 0, 1;
    f_p4_known_low = 0, 0, 1;
    f_p4_behind = 0, 0, 1;
    f_p4_deep_history = 0, 0, 1;
    f_p4_after = 0, 0, 1;
    f_p4_cut = 0, 0, 1;
    f_p4_number = 0, 0, 1;
    f_p4_tall = 0, 0, 1;
    f_i4_older_proof = 0, 0, 1;
    f_i4_thin_proof = 0, 0, 1;
    f_i4_early_test = 0, 0, 1;
    f_i4_slim_lead = 0, 0, 1;
    f_i4_first_check = 0, 0, 1;
    f_i4_two_held = 0, 0, 1;
    f_i4_two_answers = 0, 0, 1;
    f_t5_rights = 0, 0, 1;
}

params! {
    asp_delta = 7, 3, 40, 1.2;
    f_z_idle = 0, 0, 1;
    f_l3_vain_quiets = 0, 0, 1;
    f_t3_hope_known = 0, 0, 1;
    f_m3_rival = 0, 0, 1;
    f_m3_fair_blame = 0, 0, 1;
    f_m3_unsaid = 0, 0, 1;
    f_h3_out = 0, 0, 1;
    f_x3_cut_good = 0, 0, 1;
    f_x3_won_history = 0, 0, 1;
    f_r3_by_effort = 0, 0, 1;
    f_r3_stop_high = 0, 0, 1;
    f_o4_band_count = 0, 0, 1;
    f_o4_window_back = 0, 0, 1;
    f_c4_good_late = 0, 0, 1;
    f_c4_late_praised = 0, 0, 1;
    f_h4_broken_word = 0, 0, 1;
    f_w4_null_short = 0, 0, 1;
    f_w4_calm_near = 0, 0, 1;
    f_y4_mark_score = 0, 0, 1;
    f_q4_trade_quiet = 0, 0, 1;
    f_q4_trade_check = 0, 0, 1;
    f_q4_confirm_less = 0, 0, 1;
    f_u4_last_word = 0, 0, 1;
    f_u4_class = 0, 0, 1;
    f_u4_line = 0, 0, 1;
    f_u4_later_cut = 0, 0, 1;
    f_i4_close_call = 0, 0, 1;
    f_t5_praise_only = 0, 0, 1;
    f_t5_swings_apart = 0, 0, 1;
    f_t5_from_to_worst = 0, 0, 1;
    f_t5_quiet_fade = 0, 0, 1;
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
