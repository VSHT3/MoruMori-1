# job-three.sh NODES GAMES SEED : this job's share of three matches
A="f_learn_sum=1 learn_scale=146 learn_shift=-8805"
B="f_learn_sum=1 f_learn_passed=1 learn_scale=134 learn_shift=-10660"
C="f_learn_sum=1 f_learn_passed=1 f_learn_vain=1 learn_scale=134 learn_shift=-4930"
bash job-match.sh $1 $2 $3 sum "$A"
bash job-match.sh $1 $2 $3 passed "$B"
bash job-match.sh $1 $2 $3 vain "$C"
