# scan.sh FILE THREADS: every rule moved far, one at a time, on top of the cure
cd ~/v5b; mkdir -p scan; F=$1; T=$2
B="lic_count=25 lic_hist=200 lic_most=8 lic_check=1 lic_qs=50"
run() { n=$1; shift; [ -s scan/$n.txt ] || { ./bin/exam7 exam $F $T $B "$@" > scan/$n.tmp && mv scan/$n.tmp scan/$n.txt; }; }
run 0base
run nmp_deeper nmp_base=4000
run nmp_shallower nmp_base=6200
run nmp_off nmp_margin_base=0 nmp_margin_depth=0 nmp_base=2048 nmp_slope=100
run hashfar_off hash_far=900
run hashfar_120 hash_far=120
run probcut_off probcut_depth=8 probcut_margin=400
run probcut_90 probcut_margin=90
run se8 se_depth=8
run se4 se_depth=4
run back_off again_back=8000
run back_easy again_back=1800
run drop_off again_drop=500
run drop_60 again_drop=60
run blind_off f_blind_ply=0
run blindcut_off eff_cut_blind=0
run worse_off eff_worse=0
run worse_2x eff_worse=2200
run behind_off eff_behind=0
run behind_3x eff_behind=600
run doubt_off eff_doubt=0
run doubt_3x eff_doubt=700
run after_off eff_after=0
run after_2x eff_after=1000
run child_off eff_child_good=0 eff_child_bad=0
run child_2x eff_child_good=2000 eff_child_bad=1600
run cutoffs_off eff_cutoffs=0
run hist_half eff_hist_quiet=20000
run hist_2x eff_hist_quiet=6000
run check_0 eff_check=0
run check_2 eff_check=2000
run rfpkeep_0 rfp_keep=0
run rfpkeep_100 rfp_keep=100
run qskeep_0 qs_keep=0
run qskeep_100 qs_keep=100
run deeper_10 again_deeper=10
run deeper_120 again_deeper=120
run shallower_0 again_shallower=0
run qbase_0 eff_quiet_base=0
run qbase_110 eff_quiet_base=110
run nbase_60 eff_noisy_base=60
run nbase_m90 eff_noisy_base=-90
run pvshare_90 eff_pv_share=90
run pvshare_0 eff_pv_share=0
run pvafter_0 eff_pv_after=0
run pvafter_1 eff_pv_after=1024
run all_600 eff_all=600
run all_m600 eff_all=-600
run cut_1200 eff_cut=1200
run cut_2900 eff_cut=2900
run lmpworse_100 lmp_worse=100
run rfpbetter_0 rfp_better=0
run rfpbetter_120 rfp_better=120
run rfpcurve_40 rfp_curve=40
run qsvictim_70 qs_victim=70
run swing_0 hist_swing=0
run swing_20 hist_swing=20
run ahead_3 ahead_depth=3
run failed_100 eff_failed=100
run eff4 lic_eff=4 lic_eff_max=1024
run store left_store=1
run hist400 lic_hist=400
run count10 lic_count=10
