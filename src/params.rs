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
    hist_w_main = 111, 32, 256, 10.0;
    hist_w_pawn = 76, 0, 256, 10.0;
    hist_w_one = 130, 32, 256, 10.0;
    hist_w_two = 126, 32, 256, 10.0;
    hist_w_four = 114, 0, 256, 10.0;
    hist_w_low = 128, 0, 512, 20.0;
    hist_mult = 419, 100, 900, 25.0;
    hist_sub = 229, -200, 700, 30.0;
    hist_max = 2348, 1000, 5000, 160.0;
    malus_mult = 433, 100, 900, 25.0;
    malus_sub = 200, -200, 700, 30.0;
    malus_max = 2230, 800, 5000, 160.0;
    capt_mult = 342, 100, 900, 25.0;
    capt_sub = 229, -200, 700, 30.0;
    capt_max = 2421, 800, 5000, 160.0;
    cont_rate = 121, 12, 128, 7.0;
    pawn_rate = 128, 12, 128, 7.0;
    hash_main = 0, 0, 100, 5.0;
    hash_blame = 0, 0, 100, 5.0;
    hist_surprise = 1, 0, 4, 0.4;
    learn_deep = 67, 0, 400, 20.0;
    hist_keep = 91, 40, 100, 3.0;
    hist_hash = 40, 0, 120, 6.0;
    hist_swing = 8, 0, 24, 1.0;
    upset_step = 101, 0, 400, 15.0;
    upset_max = 1800, 0, 8000, 200.0;
    upset_from = 3, 1, 20, 1.0;
    order_check = 9295, 0, 24000, 800.0;
    order_threat = 971, 0, 2400, 90.0;
    order_attack = 2883, 0, 16000, 600.0;
    order_victim = 252, 100, 600, 22.0;
    order_good = 16, 0, 60, 2.5;
    corr_pawn = 228, 0, 600, 24.0;
    corr_nonpawn = 262, 0, 600, 24.0;
    corr_minor = 50, 0, 400, 20.0;
    corr_moves = 170, 0, 400, 20.0;
    corr_moves4 = 80, 0, 400, 20.0;
    corr_sum_gain = 56, 8, 160, 5.0;
    corr_sum_rate = 64, 8, 128, 5.0;
    corr_limit = 49, 12, 127, 4.0;
    corr_bits = 16, 12, 16;
    fade = 513, 0, 2048, 90.0;
    eff_quiet_base = 52, -120, 250, 9.0;
    eff_quiet_div = 251, 150, 400, 12.0;
    eff_noisy_base = -22, -150, 120, 9.0;
    eff_noisy_div = 336, 200, 550, 16.0;
    eff_cut = 2056, 0, 4096, 130.0;
    eff_cut_blind = 483, 0, 3072, 110.0;
    eff_all = 0, -1024, 2048, 100.0;
    eff_in_check = 426, -1000, 2048, 100.0;
    eff_pv = 994, 0, 6000, 160.0;
    eff_ttpv = 826, 0, 5000, 140.0;
    eff_ttpv_score = 376, -500, 4000, 100.0;
    eff_ttpv_depth = 327, -500, 4000, 100.0;
    eff_worse = 1202, 0, 3072, 110.0;
    mark_spread = 0, 0, 8;
    eff_trend = 187, -300, 1500, 70.0;
    eff_doubt = 235, -500, 2000, 90.0;
    eff_behind = 169, -500, 1500, 80.0;
    eff_hist_quiet = 11154, 3000, 20000, 600.0;
    eff_hist_noisy = 6478, 2500, 14000, 550.0;
    eff_tt_noisy = 905, 0, 3072, 110.0;
    eff_killer = 490, -500, 3072, 110.0;
    eff_check = 1020, 0, 3072, 110.0;
    eff_danger = 42, -100, 400, 20.0;
    eff_attack = 267, -500, 2048, 90.0;
    eff_recapture = 600, -500, 2500, 100.0;
    eff_cutoffs = 320, 0, 900, 40.0;
    eff_after = 477, -300, 1500, 70.0;
    eff_child_good = 983, -500, 3072, 110.0;
    eff_child_bad = 781, -500, 3072, 110.0;
    eff_gap = 262, -300, 2000, 80.0;
    eff_alone = -1, -1024, 2048, 100.0;
    eff_raised = 295, -500, 2048, 90.0;
    eff_over = 177, 0, 512, 100.0;
    eff_last = 16, 6, 255, 1.5;
    eff_many = 0, 0, 24, 2.0;
    eff_pv_share = 43, 0, 128, 8.0;
    eff_ttpv_share = 31, 0, 128, 8.0;
    eff_pv_first = 34, 0, 512, 40.0;
    eff_pv_after = 516, 0, 1024, 60.0;
    eff_first = 3400, 1500, 6000, 200.0;
    again_deeper = 42, 5, 150, 6.0;
    again_shallower = 8, 0, 60, 3.0;
    again_back = 2880, 1024, 8000, 300.0;
    again_drop = 122, 20, 500, 25.0;
    prune_depth = 60, 5, 60, 1.0;
    prune_node = 502, 0, 1200, 60.0;
    prune_mark = 444, -500, 2000, 60.0;
    lmp_mark = 100, 40, 150, 5.0;
    fut_base = 83, 0, 250, 12.0;
    fut_mult = 73, 15, 200, 6.0;
    fut_doubt = 40, 0, 512, 24.0;
    cfut_base = 251, 0, 600, 24.0;
    cfut_mult = 200, 30, 500, 18.0;
    lmp_base = 3, 0, 12, 0.7;
    lmp_mul = 136, 40, 250, 8.0;
    lmp_worse = 51, 25, 100, 4.0;
    hist_prune = 4456, 500, 10000, 350.0;
    hist_spare = 4840, 0, 20000, 700.0;
    see_quiet = 19, 3, 60, 2.2;
    see_noisy = 94, 15, 220, 8.0;
    see_hist = 16, 0, 64, 3.0;
    se_depth = 5, 3, 10, 0.5;
    se_share = 47, 30, 75, 2.5;
    se_margin = 11, 2, 48, 1.5;
    se_former = 8, 0, 48, 2.5;
    se_second = 35, 0, 120, 5.0;
    se_third = 148, 0, 600, 12.0;
    se_pv = 110, 0, 400, 16.0;
    se_doubt = 32, 0, 256, 12.0;
    se_most = 10, 4, 40, 2.0;
    se_neg_beta = 1985, 0, 4096, 150.0;
    se_neg_cut = 2073, 0, 4096, 150.0;
    se_neg_alpha = 1048, 0, 3072, 120.0;
    se_multi = 54, 0, 100, 6.0;
    f_told = 0, 0, 1;
    told_age = 1, 0, 3;
    told_cut = 0, 0, 3;
    rfp_margin = 45, 8, 150, 5.0;
    rfp_curve = 13, 0, 80, 4.0;
    rfp_better = 59, 0, 150, 7.0;
    rfp_swing = 20, 0, 100, 5.0;
    rfp_doubt = 40, 0, 512, 24.0;
    rfp_quiet = 20, 0, 120, 6.0;
    rfp_keep = 58, 0, 100, 6.0;
    razor_margin = 231, 30, 600, 20.0;
    razor_curve = 60, 0, 300, 12.0;
    nmp_base = 5094, 2048, 8192, 250.0;
    nmp_slope = 335, 100, 700, 25.0;
    nmp_eval_div = 192, 80, 500, 16.0;
    nmp_margin_base = 136, 0, 400, 20.0;
    nmp_margin_depth = 23, 0, 60, 2.5;
    probcut_depth = 4, 1, 8, 0.5;
    probcut_margin = 172, 40, 400, 14.0;
    probcut_better = 30, 0, 150, 8.0;
    hash_far = 271, 60, 900, 25.0;
    qs_fut = 154, 30, 450, 12.0;
    qs_victim = 100, 30, 140, 5.0;
    qs_see = 0, -150, 100, 9.0;
    qs_moves = 3, 1, 12, 0.6;
    qs_keep = 75, 0, 100, 6.0;
    path_one = 15, -64, 96, 16.0;
    path_two = -1, -64, 96, 16.0;
    eff_swing = 108, -2000, 2000, 140.0;
    eff_men = 41, -480, 640, 80.0;
    eff_ply = -248, -1000, 1000, 100.0;
    eff_place = 183, -1500, 1500, 150.0;
    eff_short = -273, -2000, 2000, 140.0;
    eff_settled = 58, -1500, 1500, 70.0;
    lmp_trend = -9, -100, 100, 6.0;
    fut_trend = 116, -300, 300, 30.0;
    fut_men = -16, -140, 200, 20.0;
    see_behind = -7, -128, 256, 20.0;
    rfp_trend = 7, -200, 200, 20.0;
    rfp_men = -15, -150, 150, 30.0;
    rfp_place = -5, -160, 160, 16.0;
    rfp_hung = 20, -150, 200, 20.0;
    nmp_trend = -14, -200, 200, 20.0;
    nmp_doubt = 41, -200, 256, 16.0;
    nmp_men = -11, -900, 900, 90.0;
    probcut_doubt = -10, -200, 256, 16.0;
    se_trust = -24, -100, 100, 14.0;
    se_lead = -6, -200, 200, 30.0;
    se_over = 191, -2000, 2000, 200.0;
    qs_doubt = 35, -300, 400, 30.0;
    qs_men = 2, -120, 120, 10.0;
    tm_soft = 82, 30, 120, 4.0;
    tm_share = 110, 101, 160, 3.0;
    tm_travel = 740, 150, 1500, 25.0;
    smp_late = 0, 0, 10000;
    f_killer = 1, 0, 1;
    f_blind_ply = 1, 0, 1;
    f_qs_recapture = 1, 0, 1;
    f_x_path = 0, 0, 1;
    f_x_qs_hash = 0, 0, 1;
    f_x_swing = 0, 0, 1;
    f_x_lead = 0, 0, 1;
    f_x_lead_near = 0, 0, 1;
    f_x_lead_check = 0, 0, 1;
    f_x_lead_high = 1, 0, 1;
    f_x_deep = 0, 0, 1;
    f_x_prune = 0, 0, 1;
    f_x_again = 0, 0, 1;
    f_x_praise = 0, 0, 1;
    f_x_surprise = 0, 0, 1;
    f_x_cfut_floor = 0, 0, 1;
    f_x_see_floor = 0, 0, 1;
    f_x_fut_attack = 1, 0, 1;
    f_x_line_taken = 0, 0, 1;
    f_x_line_alone = 0, 0, 1;
    f_x_line_far = 0, 0, 1;
    f_r_known_low = 0, 0, 1;
    f_r_few_men = 0, 0, 1;
    f_r_fell = 0, 0, 1;
    f_r_alarm = 0, 0, 1;
    f_r_answer = 0, 0, 1;
    f_r_far_best = 0, 0, 1;
    f_r_two_late = 1, 0, 1;
    f_r_back = 1, 0, 1;
    f_r_contested = 0, 0, 1;
    f_r_rescue = 0, 0, 1;
    f_r_expected = 1, 0, 1;
    f_r_halfway = 0, 0, 1;
    f_c_rfp_hang = 0, 0, 1;
    f_c_rfp_raw = 1, 0, 1;
    f_c_rfp_pawn = 0, 0, 1;
    f_c_hash_low = 0, 0, 1;
    f_c_razor_fall = 0, 0, 1;
    f_c_null_failed = 0, 0, 1;
    f_c_prob_all = 0, 0, 1;
    f_c_count_quiets = 1, 0, 1;
    f_c_count_check = 1, 0, 1;
    f_c_late_capture = 0, 0, 1;
    f_c_hist_agree = 0, 0, 1;
    f_c_see_lost = 1, 0, 1;
    f_o_loose = 0, 0, 1;
    f_o_hang = 0, 0, 1;
    f_o_uncover = 0, 0, 1;
    f_o_answer = 0, 0, 1;
    f_o_peek = 0, 0, 1;
    f_o_unplayed = 0, 0, 1;
    f_o_block = 0, 0, 1;
    f_o_urgent = 1, 0, 1;
    f_o_costly = 1, 0, 1;
    f_o_drawn = 0, 0, 1;
    f_o_late_capture = 0, 0, 1;
    f_o_untaught = 0, 0, 1;
    f_n_gap_void = 0, 0, 1;
    f_n_alone_earns = 0, 0, 1;
    f_n_pawn_end = 0, 0, 1;
    f_n_corr_exact = 0, 0, 1;
    f_n_half_trust = 1, 0, 1;
    f_n_known_pv = 0, 0, 1;
    f_n_null_half = 0, 0, 1;
    f_n_progress = 0, 0, 1;
    f_n_root_below = 0, 0, 1;
    f_n_root_effort = 0, 0, 1;
    f_t_doomed = 0, 0, 1;
    f_t_retake = 0, 0, 1;
    f_t_losing = 0, 0, 1;
    f_t_last_piece = 0, 0, 1;
    f_t_bite = 0, 0, 1;
    f_t_near_hash = 1, 0, 1;
    f_t_net_gain = 0, 0, 1;
    f_t_check = 1, 0, 1;
    f_t_push7 = 0, 0, 1;
    f_t_learn = 0, 0, 1;
    f_l_let_go = 0, 0, 1;
    f_l_flee = 0, 0, 1;
    f_l_chase = 0, 0, 1;
    f_l_guard = 0, 0, 1;
    f_l_aim = 0, 0, 1;
    f_l_storm = 0, 0, 1;
    f_l_break = 0, 0, 1;
    f_l_refute = 1, 0, 1;
    f_l_near_root = 0, 0, 1;
    f_l_close = 0, 0, 1;
    f_l_hist_keep = 0, 0, 1;
    f_l_null_thin = 0, 0, 1;
    f_l_multi_soft = 0, 0, 1;
    f_l_confirm = 1, 0, 1;
    f_s_threat = 1, 0, 1;
    f_s_locked = 0, 0, 1;
    f_s_trade = 0, 0, 1;
    f_s_draw = 1, 0, 1;
    f_s_race = 0, 0, 1;
    f_s_far = 0, 0, 1;
    f_s_shrink = 0, 0, 1;
    f_s_passed = 0, 0, 1;
    f_s_children = 0, 0, 1;
    f_s_unseen = 1, 0, 1;
    f_s_choices = 0, 0, 1;
    f_s_low = 0, 0, 1;
    f_s_self = 0, 0, 1;
    f_p_rfp_calm = 0, 0, 1;
    f_p_null_twice = 0, 0, 1;
    f_p_null_names = 0, 0, 1;
    f_p_prob_sure = 0, 0, 1;
    f_p_first_twice = 0, 0, 1;
    f_p_check_safe = 0, 0, 1;
    f_p_evasion = 0, 0, 1;
    f_p_count_good = 1, 0, 1;
    f_p_closest = 0, 0, 1;
    f_p_offer = 0, 0, 1;
    f_z_killer = 1, 0, 1;
    f_z_pawn_hist = 0, 0, 1;
    f_z_four = 0, 0, 1;
    f_z_low = 0, 0, 1;
    f_z_hash_lesson = 1, 0, 1;
    f_z_upset = 0, 0, 1;
    f_z_corr_minor = 0, 0, 1;
    f_z_corr_four = 0, 0, 1;
    f_z_doubt_margin = 0, 0, 1;
    f_z_doubt_depth = 0, 0, 1;
    f_z_trend = 1, 0, 1;
    f_z_child = 0, 0, 1;
    f_z_last = 1, 0, 1;
    f_z_cut_blind = 0, 0, 1;
    f_z_blind_ply = 0, 0, 1;
    f_z_mark = 0, 0, 1;
    f_z_round = 1, 0, 1;
    f_z_hindsight = 0, 0, 1;
    f_z_razor = 1, 0, 1;
    f_z_hash_far = 1, 0, 1;
    f_z_see_hist = 0, 0, 1;
    f_z_high_pull = 0, 0, 1;
    f_d_cannot_win = 0, 0, 1;
    f_d_idle_line = 1, 0, 1;
    f_d_free_road = 1, 0, 1;
    f_d_only_king = 0, 0, 1;
    f_v_confirm = 0, 0, 1;
    f_v_evade = 1, 0, 1;
    f_v_rival = 1, 0, 1;
    f_v_theirs = 0, 0, 1;
    f_v_restless = 0, 0, 1;
    f_g_past = 0, 0, 1;
    f_g_low = 0, 0, 1;
    f_g_plan = 1, 0, 1;
    f_g_new = 0, 0, 1;
    f_g_killer = 0, 0, 1;
    f_rqs_order = 0, 0, 1;
    f_rqs_idle = 0, 0, 1;
    f_rqs_evade = 1, 0, 1;
    f_rhash_type = 0, 0, 1;
    f_rhash_ask = 0, 0, 1;
    f_rhash_draw = 0, 0, 1;
    f_rhash_null = 1, 0, 1;
    f_rhash_sure = 0, 0, 1;
    f_rroot_deep = 0, 0, 1;
    f_rroot_displaced = 0, 0, 1;
    f_rroot_calm = 0, 0, 1;
    f_rroot_reply = 0, 0, 1;
    f_reval_swing = 0, 0, 1;
    f_reval_proof = 0, 0, 1;
    f_reval_trade = 0, 0, 1;
    f_reval_rise = 0, 0, 1;
    f_m_young = 0, 0, 1;
    f_m_stood = 0, 0, 1;
    f_promise = 1, 0, 1;
    f_y_called = 0, 0, 1;
    f_x_terms = 1, 0, 1;
    f_n_draw_corr = 0, 0, 1;
    f_reval_near = 0, 0, 1;
    f_o_loose_line = 0, 0, 1;
    f_o_answer_hit = 1, 0, 1;
    f_o_drawn_hash = 0, 0, 1;
    f_rroot_reply_known = 0, 0, 1;
    f_r_fell_move = 0, 0, 1;
    f_rroot_displaced_true = 0, 0, 1;
    f_p_closest_hint = 0, 0, 1;
    f_p_count_each = 0, 0, 1;
    f_b_store = 0, 0, 1;
    f_b_teach = 0, 0, 1;
    f_b_threat = 0, 0, 1;
    f_b_short = 0, 0, 1;
    f_b_again = 0, 0, 1;
    f_b_twice = 0, 0, 1;
    f_b_hash = 0, 0, 1;
    f_s_ahead = 0, 0, 1;
    f_s_vain_check = 0, 0, 1;
    f_s_no_flight = 0, 0, 1;
    f_s_path = 0, 0, 1;
    f_s_circle = 0, 0, 1;
    f_s_near = 0, 0, 1;
    f_s_mated = 0, 0, 1;
    f_s_null_sure = 0, 0, 1;
    f_s_many_failed = 0, 0, 1;
    f_s_high_calm = 1, 0, 1;
    f_fade = 0, 0, 1;
    f_men = 1, 0, 1;
    f_locked = 0, 0, 1;
    f_e_tempo = 0, 0, 1;
    f_e_exchange = 0, 0, 1;
    f_e_lead = 0, 0, 1;
    f_w_pawns = 0, 0, 1;
    f_w_seventh = 1, 0, 1;
    f_w_minors = 0, 0, 1;
    f_t_near_wide = 0, 0, 1;
    f_t_near_far = 0, 0, 1;
    f_t_near_shallow = 0, 0, 1;
    f_t_near_main = 0, 0, 1;
    f_qs_take_back = 0, 0, 1;
    f_c_take_back = 0, 0, 1;
    f_z_killer_taught = 0, 0, 1;
    f_t_pin_danger = 0, 0, 1;
    f_c_rfp_raw_half = 0, 0, 1;
    f_g_plan_full = 0, 0, 1;
    f_m_young_more = 0, 0, 1;
    f_rhash_null_deep = 1, 0, 1;
    f_o_costly_more = 0, 0, 1;
    f_o_hang_deep = 0, 0, 1;
    f_o_hang_late = 0, 0, 1;
    f_c_behind_even = 0, 0, 1;
    f_c_razor_shy = 0, 0, 1;
    f_x_lead_more = 0, 0, 1;
    f_x_lead_near_more = 0, 0, 1;
    f_x_lead_untested = 0, 0, 1;
    f_x_doubt_more = 0, 0, 1;
    f_x_doubt_wide = 0, 0, 1;
    f_x_upset_more = 0, 0, 1;
    f_x_corr_four_more = 0, 0, 1;
    f_c_forget = 0, 0, 1;
    f_l_let_go_only = 0, 0, 1;
    f_l_flee_new = 0, 0, 1;
    f_t_check_quiet = 0, 0, 1;
    f_z_blind_both = 0, 0, 1;
    f_z_lessons_both = 0, 0, 1;
    f_r2_picker = 0, 0, 1;
    f_r2_queen_line = 0, 0, 1;
    f_r2_futile_checks = 0, 0, 1;
    f_r2_singular_hash = 0, 0, 1;
    f_r2_swing_level = 0, 0, 1;
    f_r2_overtaken = 0, 0, 1;
    f_r2_test_cutoffs = 0, 0, 1;
    f_r2_evasion_captures = 0, 0, 1;
    f_r2_mated_beta = 0, 0, 1;
    f_d3_beside_best = 0, 0, 1;
    f_d3_far_below = 0, 0, 1;
    f_d3_next_in_line = 0, 0, 1;
    f_d3_hard_won = 0, 0, 1;
    f_d3_late_guest = 0, 0, 1;
    f_d3_raised = 0, 0, 1;
    f_d3_after_late = 0, 0, 1;
    f_c3_sunk = 0, 0, 1;
    f_c3_sunk_early = 0, 0, 1;
    f_v3_tip = 0, 0, 1;
    f_o4_noise_clock = 0, 0, 1;
    f_g3_order_signs = 0, 0, 1;
    f_h4_how_low = 0, 0, 1;
    f_h4_contested = 0, 0, 1;
    f_v4_stood = 0, 0, 1;
    f_v4_clock_level = 0, 0, 1;
    f_v4_clock_fall = 0, 0, 1;
}

params! {
    asp_delta = 9, 3, 40, 1.2;
    f_l3_quiet = 0, 0, 1;
    f_l3_quiet_point = 0, 0, 1;
    f_l3_quiet_proof = 0, 0, 1;
    f_l3_after_trade = 0, 0, 1;
    f_l3_even_trade = 0, 0, 1;
    f_l3_narrow_capture = 0, 0, 1;
    f_l3_near_doubt = 0, 0, 1;
    f_l3_late_threat = 0, 0, 1;
    f_l3_vain_quiets = 0, 0, 1;
    f_l3_won_piece = 0, 0, 1;
    f_l3_expected = 0, 0, 1;
    f_t3_beyond = 0, 0, 1;
    f_t3_near_sides = 0, 0, 1;
    f_t3_pat_place = 0, 0, 1;
    f_t3_rfp_expected = 0, 0, 1;
    f_t3_rfp_unexpected = 0, 0, 1;
    f_t3_null_raw = 0, 0, 1;
    f_t3_known_lost = 0, 0, 1;
    f_t3_hope_known = 0, 0, 1;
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
    f_m3_rival = 0, 0, 1;
    f_m3_fair_blame = 0, 0, 1;
    f_m3_unsaid = 0, 0, 1;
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
    f_h3_out = 0, 0, 1;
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
    f_x3_cut_good = 0, 0, 1;
    f_x3_won_history = 0, 0, 1;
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
    f_r3_by_effort = 0, 0, 1;
    f_r3_leader_fell = 0, 0, 1;
    f_r3_aftermath = 0, 0, 1;
    f_r3_stands = 0, 0, 1;
    f_r3_stride = 0, 0, 1;
    f_r3_width = 0, 0, 1;
    f_r3_low_shallow = 0, 0, 1;
    f_r3_sure = 0, 0, 1;
    f_r3_age_by_work = 0, 0, 1;
    f_r3_stop_high = 0, 0, 1;
    f_r3_last_asks = 0, 0, 1;
    f_r3_still = 0, 0, 1;
    f_o4_tide_lead = 0, 0, 1;
    f_o4_tide_proof = 0, 0, 1;
    f_o4_tide_depth = 0, 0, 1;
    f_o4_tide_hope = 0, 0, 1;
    f_o4_tide_leaf = 0, 0, 1;
    f_o4_band_count = 0, 0, 1;
    f_o4_band_capture = 0, 0, 1;
    f_o4_noise_lead = 0, 0, 1;
    f_o4_noise_count = 0, 0, 1;
    f_o4_noise_window = 0, 0, 1;
    f_o4_noise_corr = 0, 0, 1;
    f_o4_swing_unit = 0, 0, 1;
    f_o4_window_back = 0, 0, 1;
    f_g3_quiet_null = 0, 0, 1;
    f_g3_quiet_two = 0, 0, 1;
    f_c4_late_rising = 0, 0, 1;
    f_c4_near_line = 0, 0, 1;
    f_c4_capture_rising = 0, 0, 1;
    f_c4_known_quiet = 0, 0, 1;
    f_c4_first_eight = 0, 0, 1;
    f_c4_good_late = 0, 0, 1;
    f_c4_late_praised = 0, 0, 1;
    f_c4_short_near = 0, 0, 1;
    f_c4_deep_calm = 0, 0, 1;
    f_h4_ask_again = 0, 0, 1;
    f_h4_same_question = 0, 0, 1;
    f_h4_at_least = 0, 0, 1;
    f_h4_second_word = 0, 0, 1;
    f_h4_near_least = 0, 0, 1;
    f_h4_whole_least = 0, 0, 1;
    f_h4_broken_word = 0, 0, 1;
    f_v4_again = 0, 0, 1;
    f_v4_foreseen = 0, 0, 1;
    f_v4_riser = 0, 0, 1;
    f_v4_better = 0, 0, 1;
    f_v4_fresh_man = 0, 0, 1;
    f_v4_forget = 0, 0, 1;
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
