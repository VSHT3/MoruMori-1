#!/usr/bin/env bash
# Lend a computer to MoruMori-1: it plays games against itself and keeps the
# positions, which is what the network learns from.
#
#   bash volunteer.sh setup NAME         download, build and check the engine (a few minutes, once)
#   bash ~/morumori-volunteer/volunteer.sh start [TIME] [THREADS]
#                                        play in the background for TIME: 8h (the default), 45m,
#                                        or 0 for until `stop`; THREADS defaults to all cores but two
#                                        (all, if there are four or fewer)
#   bash ~/morumori-volunteer/volunteer.sh status   is it running, how much is made
#   bash ~/morumori-volunteer/volunteer.sh stop     end after the games in progress (seconds)
#   bash ~/morumori-volunteer/volunteer.sh pack     put the finished data in one file to send us
#   scripts/volunteer.sh check FILE...   (developers, in the repository) verify packs, unpack into data/volunteer/
#
# Runs on macOS and Linux; for Windows there is volunteer.ps1, which makes the
# same packs. Needs git, a C linker (macOS: xcode-select --install; Linux:
# build-essential) and Rust, which setup offers to install in your home folder,
# no admin needed.
#
# Everything lives in ~/morumori-volunteer (or $VOLUNTEER_DIR); deleting that
# folder removes all of it. The games run at the lowest priority, so anything
# you do comes first. They pause while a laptop runs on battery and stop when
# less than 5 GB of disk is left. Nothing is sent anywhere by itself: `pack`
# makes one file and you send it to Damián or Alexander however you like.
set -euo pipefail
export LC_ALL=C   # a letter is a to z in every language

# The generation everybody plays: the engine of this tag or commit with its own
# network, at the settings of our own machines. A new generation changes these
# four lines, here and in volunteer.ps1; volunteers then run `setup` again.
# v031d is the engine meant for 0.3.1 with a network one training stage newer.
TAG=393ccefa720dacab032e7ac40fa78230bdb824d8
GEN=v031d
BENCH=1250777
DATAGEN="nodes 3600 sibmen 250 600 1000 sibnodes 1800 win 600 moves"
CHUNK=2000000          # positions per file: about 64 MB
MIN_FREE_GB=5
REPO=https://github.com/VSHT3/MoruMori-1.git
NODES=${DATAGEN#nodes }; NODES=${NODES%% *}   # they are in the files' names
FILE_RE="vol-[a-z0-9-]+-n$NODES-v[0-9]{3}[a-z]?-[0-9]{8}T[0-9]{6}Z\.bin(\.moves)?"

dir=${VOLUNTEER_DIR:-$HOME/morumori-volunteer}
bin=$dir/MoruMori-1-$GEN

usage() { sed -n '4,13p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
die() { echo "volunteer: $*" | tr -d '\000-\010\013-\037\177' >&2; exit 1; }   # a pack may hold anything
say() { echo "[$(date -u +%FT%TZ)] $*" >> "$dir/run.log"; }
size() { wc -c < "$1" | tr -d ' '; }
cores() { getconf _NPROCESSORS_ONLN 2>/dev/null || nproc; }
free_gb() { df -Pk "$dir" | awk 'NR == 2 { print int($4 / 1048576) }'; }
sha() { if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
# Not more threads than cores: a slip like 1000 would bring the computer to its knees.
threads_ok() { [[ $1 =~ ^[1-9][0-9]{0,3}$ ]] && (( $1 <= $(cores) )); }
at() { date -d "@$1" '+%a %H:%M' 2> /dev/null || date -r "$1" '+%a %H:%M'; }
cpu() {
  sysctl -n machdep.cpu.brand_string 2> /dev/null ||
    sed -n 's/^model name[[:space:]]*: //p' /proc/cpuinfo 2> /dev/null | head -1
}
on_battery() {
  if command -v pmset > /dev/null; then
    pmset -g batt | grep -q "Battery Power"
  else
    grep -qx Discharging /sys/class/power_supply/*/status 2> /dev/null
  fi
}
running() {
  local pid
  pid=$(cat "$dir/run.pid" 2> /dev/null) && kill -0 "$pid" 2> /dev/null &&
    ps -p "$pid" -o command= | grep -q "volunteer.sh _run"
}
# A file cut off by a crash or a power cut may end inside a record, or in
# zeros the system never got to fill. Keep the records whole and the moves file
# (two bytes a record) the same length.
tidy() {
  local f=$1 records
  records=$(perl -e '
    open(my $r, "+<", $ARGV[0]) && open(my $m, "+>>", "$ARGV[0].moves") or die "$ARGV[0]: $!\n";
    my $n = int((-s $r) / 32);
    my $moves = int((-s $m) / 2);
    $n = $moves if $moves < $n;
    for (; $n > 0; $n--) {
      seek($r, ($n - 1) * 32, 0); read($r, my $board, 8);
      seek($m, ($n - 1) * 2, 0); read($m, my $move, 2);
      last if $board =~ /[^\0]/ && $move =~ /[^\0]/;
    }
    truncate($r, $n * 32) && truncate($m, $n * 2) or die "$ARGV[0]: $!\n";
    print $n' "$f")
  # The moves first: pack looks for the .bin.
  if (( records > 0 )); then mv "$f.moves" "$f" "$dir/data/done/"; else rm -f "$f" "$f.moves"; fi
}
# What a run that was cut off left behind: an engine that plays on alone, and
# its file. Only for when nothing is running.
leftovers() {
  local pid f
  if pid=$(cat "$dir/engine.pid" 2> /dev/null) &&
    ps -p "$pid" -o command= 2> /dev/null | grep -qF "$dir/MoruMori-1-"; then
    kill -9 "$pid"
    while kill -0 "$pid" 2> /dev/null; do sleep 1; done
  fi
  rm -f "$dir/engine.pid" "$dir"/data/current/*.stop
  for f in "$dir"/data/current/*.bin; do
    if [ -f "$f" ]; then tidy "$f"; fi
  done
}
# Keep the computer awake while it plays (it still sleeps when a lid closes),
# but not while the games are paused: that would empty the battery.
awake=
keep_awake() {
  if command -v caffeinate > /dev/null; then caffeinate -i -w "$1" &
  elif command -v systemd-inhibit > /dev/null; then
    systemd-inhibit --what=idle:sleep --who=MoruMori-1 --why="self-play for MoruMori-1" \
      tail --pid="$1" -f /dev/null > /dev/null 2>&1 &
  else return 0; fi
  awake=$!
  disown "$awake"   # or bash reports its end in run.log
}
let_sleep() {
  if [ -n "$awake" ]; then kill "$awake" 2> /dev/null || true; fi
  awake=
}

setup() {
  local name
  name=$(printf '%s' "${1:-}" | tr 'A-Z' 'a-z')
  [[ $name =~ ^[a-z0-9][a-z0-9-]{1,23}$ ]] ||
    die "setup needs a name for your data: 2-24 letters (without accents), digits or dashes, e.g. setup peter"
  [[ $name != yourname ]] || die "put a name of your own in place of yourname, e.g. setup peter"
  running && die "it is running; stop it first"
  [ -f "$0" ] || die "download the script first, then run: bash volunteer.sh setup NAME"
  # A pack is of one engine and one name.
  leftovers
  local f
  for f in "$dir"/data/done/*.bin; do
    [[ ! -f $f || ${f##*/} == vol-$name-n$NODES-$GEN-* ]] ||
      die "you have finished data of an older engine or under another name: pack it and send it first, with: bash $dir/volunteer.sh pack"
  done
  command -v git > /dev/null || die "git is missing (macOS: xcode-select --install; Linux: sudo apt install git)"
  if [[ $(uname) == Darwin ]]; then
    xcode-select -p > /dev/null 2>&1 || die "the compiler tools are missing: run xcode-select --install, then setup again"
  else
    command -v cc > /dev/null || die "a C linker is missing: sudo apt install build-essential (or your system's equivalent)"
  fi
  [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
  if ! command -v cargo > /dev/null; then
    local answer=n
    [ -t 0 ] && read -r -p "Rust is not installed. Install it into ~/.cargo (no admin needed)? [y/N] " answer
    [[ $answer == [yY]* ]] || die "Rust is needed: run setup again and answer y, or install it yourself from https://rustup.rs"
    curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
    . "$HOME/.cargo/env"
  fi
  mkdir -p "$dir/data/current" "$dir/data/done" "$dir/out"
  echo "$name" > "$dir/name"
  [[ $0 -ef $dir/volunteer.sh ]] || cp "$0" "$dir/volunteer.sh"

  local src=$dir/src-$GEN log=$dir/build.log
  rm -rf "$src"
  echo "downloading MoruMori-1 $GEN"
  git init -q "$src"
  git -C "$src" fetch -q --depth 1 "$REPO" "$TAG" ||
    die "could not download it: check the internet connection, then run setup again"
  git -C "$src" -c advice.detachedHead=false checkout -q FETCH_HEAD
  echo "building it for this computer (a few minutes; log in $log)"
  # The profile-guided build is faster; without LLVM's tools, the plain one.
  command -v rustup > /dev/null && rustup component add llvm-tools-preview > /dev/null 2>&1 || true
  if (cd "$src" && scripts/pgo.sh) > "$log" 2>&1; then
    cp "$src/target/pgo/release/MoruMori-1" "$bin.new"
  elif (cd "$src" && cargo build --release) >> "$log" 2>&1; then
    cp "$src/target/release/MoruMori-1" "$bin.new"
  else
    tail -15 "$log"
    die "the build failed. If your Rust is more than a year old ($(rustc --version)), run: rustup update, then setup again. Otherwise send $log to Damián or Alexander"
  fi
  # The node count of `bench` is the engine's fingerprint: any other number
  # means another engine or network, and its games would be no use.
  local line
  line=$("$bin.new" bench | tail -1)
  [[ ${line%% *} == "$BENCH" ]] || die "the engine benches '$line', not $BENCH: send $log to Damián or Alexander"
  mv "$bin.new" "$bin"
  rm -rf "$src"
  for old in "$dir"/MoruMori-1-v*; do [[ $old == "$bin" ]] || rm -f "$old"; done
  echo "ready: $(echo "$line" | cut -d' ' -f3) nodes/s on one core, bench $BENCH."
  echo "start with: bash $dir/volunteer.sh start"
}

start() {
  [ -x "$bin" ] && [ -f "$dir/name" ] || die "run setup first (bash volunteer.sh setup NAME)"
  running && die "already running; see status"
  local time=${1:-8h} threads=${2:-} seconds
  [[ $time =~ ^(0|[0-9]{1,5}[hm])$ ]] || die "TIME is like 8h, 45m or 0 (until stop), not '$time'"
  case $time in
    0) seconds=0 ;;
    *h) seconds=$(( 10#${time%h} * 3600 )) ;;
    *m) seconds=$(( 10#${time%m} * 60 )) ;;
  esac
  if [ -z "$threads" ]; then threads=$(cores); (( threads > 4 )) && threads=$(( threads - 2 )); fi
  threads_ok "$threads" || die "THREADS is a number from 1 to $(cores), the cores of this computer, not '$threads'"
  rm -f "$dir/STOP"
  local end=0
  (( seconds > 0 )) && end=$(( $(date +%s) + seconds ))
  nohup bash "$dir/volunteer.sh" _run "$end" "$threads" > /dev/null 2>> "$dir/run.log" < /dev/null &
  echo $! > "$dir/run.pid"
  echo "running on $threads thread$( (( threads > 1 )) && echo s), $( (( end )) && echo "until $(at $end)" || echo "until stop")."
  echo "close this window if you like. status: bash $dir/volunteer.sh status"
}

# The background loop: one file of CHUNK positions after another.
run() {
  local end=$1 threads=$2 name f pid paused halt failed
  # What status says of an end that is none of those below; errors are in run.log.
  reason="cut off, perhaps by a restart; nothing is lost"
  trap 'say "end: $reason"; rm -f "$dir/run.pid" "$dir/STOP"' EXIT
  name=$(cat "$dir/name")
  cd "$dir"
  echo "$end $threads" > run.info
  say "start: $threads threads, until $( (( end )) && at "$end" || echo stop)"
  leftovers
  while :; do
    [ -e STOP ] && { reason="stop asked"; break; }
    (( end && $(date +%s) >= end )) && { reason="time is up"; break; }
    (( $(free_gb) < MIN_FREE_GB )) && { reason="less than $MIN_FREE_GB GB of disk left"; break; }
    if on_battery; then
      [[ $(tail -1 run.log) == *": paused" ]] || say "on battery: paused"
      sleep 10; continue
    fi
    f=data/current/vol-$name-n$NODES-$GEN-$(date -u +%Y%m%dT%H%M%SZ).bin
    nice -n 19 "$bin" datagen "$f" threads "$threads" $DATAGEN positions "$CHUNK" >> datagen.log 2>&1 &
    pid=$!; paused=0; halt=0; failed=0
    echo "$pid" > engine.pid
    say "file $f$([[ $(tail -1 run.log) == *": paused" ]] && echo ", on power again")"
    keep_awake "$pid"
    while kill -0 "$pid" 2> /dev/null; do
      if (( !halt )) && { [ -e STOP ] || (( end && $(date +%s) >= end )) || (( $(free_gb) < MIN_FREE_GB )); }; then
        # The engine's own stop: it ends after the games in progress.
        (( paused )) && kill -CONT "$pid"
        paused=0; halt=1; touch "$f.stop"
      elif (( !halt )) && on_battery; then
        (( paused )) || { kill -STOP "$pid"; let_sleep; paused=1; say "on battery: paused"; }
      elif (( paused )); then
        kill -CONT "$pid"; keep_awake "$pid"; paused=0; say "on power again: resumed"
      fi
      sleep 10
    done
    wait "$pid" || failed=1
    rm -f "$f.stop" engine.pid
    if [ -f "$f" ]; then tidy "$dir/$f"; fi
    f=data/done/${f##*/}
    say "file done: $( [ -f "$f" ] && echo $(( $(size "$f") / 32 )) || echo 0) positions"
    if (( failed )); then
      say "the engine ended with an error, see datagen.log"
      [ -f "$f" ] || { reason="the engine does not work, see datagen.log"; break; }
    fi
  done
}

status() {
  [ -d "$dir/data" ] || die "nothing here yet; run setup first"
  local done=0 now=0 f end threads
  for f in "$dir"/data/done/*.bin "$dir"/data/pack-*/*.bin; do [ -f "$f" ] && done=$(( done + $(size "$f") / 32 )); done
  for f in "$dir"/data/current/*.bin; do [ -f "$f" ] && now=$(( now + $(size "$f") / 32 )); done
  if running; then
    read -r end threads < "$dir/run.info"
    echo "running on $threads thread$( (( threads > 1 )) && echo s), $( (( end )) && echo "until $(at "$end")" || echo "until stop")$(
      tail -1 "$dir/run.log" | grep -q ": paused$" && echo ", paused (on battery)")"
    grep "positions/s" "$dir/datagen.log" 2> /dev/null | tail -1 |
      sed -n 's/.* \([0-9]*\) positions\/s.*/speed: \1 positions a second/p' || true
  else
    local last=
    [ -f "$dir/run.log" ] && last=$(tail -1 "$dir/run.log")
    case $last in
      '') echo "not running" ;;
      *" end: "*) echo "not running (last run: ${last#* end: })" ;;
      *) echo "not running (the last run was cut off, perhaps by a restart; nothing is lost: start goes on, pack takes what there is)" ;;
    esac
  fi
  echo "$(( done + now )) positions made, $done of them ready to pack"
  ls "$dir"/out/*.tar.gz > /dev/null 2>&1 && echo "packed, waiting to be sent: $(ls "$dir"/out/*.tar.gz)"
  return 0
}

stop() {
  running || { leftovers; echo "not running"; return 0; }
  touch "$dir/STOP"
  echo "stopping after the games in progress"
}

# What a pack that did not get to its end had taken goes back.
unpack() {
  local stage f
  for stage in "$dir"/data/pack-*; do
    [ -d "$stage" ] || continue
    for f in "$stage"/vol-*.moves "$stage"/vol-*.bin; do
      if [ -f "$f" ]; then mv "$f" "$dir/data/done/"; fi
    done
    rm -rf "$stage"
  done
  rm -f "$dir"/out/*.part "$dir/pack.pid"
}

pack() {
  local name files records=0 f n stamp out stage pid
  [ -x "$bin" ] && [ -f "$dir/name" ] || die "run setup first"
  name=$(cat "$dir/name")
  if pid=$(cat "$dir/pack.pid" 2> /dev/null) && ps -p "$pid" -o command= | grep -q "volunteer.sh pack"; then
    die "pack is already running in another window"
  fi
  trap unpack EXIT
  unpack
  echo $$ > "$dir/pack.pid"
  running || leftovers
  files=$(cd "$dir/data/done" && ls *.bin 2> /dev/null) || true
  [ -n "$files" ] || die "nothing finished yet: a file is ready every $CHUNK positions, or after stop"
  stamp=$(date -u +%Y%m%dT%H%M%SZ)
  out=$dir/out/morumori-$name-$GEN-$stamp.tar.gz
  stage=$dir/data/pack-$stamp
  mkdir -p "$stage"
  {
    echo "name $name"
    echo "generation $GEN"
    echo "tag $TAG"
    echo "bench $("$bin" bench | tail -1 | cut -d' ' -f1)"
    echo "datagen $DATAGEN"
    echo "cpu $(cpu)"
    echo "system $(uname -sm)"
    for f in $files; do
      mv "$dir/data/done/$f" "$dir/data/done/$f.moves" "$stage/"
      n=$(( $(size "$stage/$f") / 32 )); records=$(( records + n ))
      echo "file $f $n $(sha "$stage/$f") $(sha "$stage/$f.moves")"
    done
  } > "$stage/MANIFEST"
  if (cd "$stage" && COPYFILE_DISABLE=1 tar -czf "$out.part" MANIFEST $(for f in $files; do echo "$f $f.moves"; done)) &&
    tar -tzf "$out.part" > /dev/null; then
    mv "$out.part" "$out"
    rm -rf "$stage"
  else
    die "packing failed; your data is untouched in $dir/data/done"
  fi
  echo "$records positions in $out ($(du -h "$out" | cut -f1 | tr -d ' '))"
  echo "send that file to Damián or Alexander (Google Drive, WeTransfer, ...); after that you can delete it."
}

# Developers: the first record that no game of ours can have written, if any.
# Every record has 2 to 32 men, both kings where it says, a result, known flags
# (datagen.rs, `pack`) and a move from a square with a man on it.
# Bits 4 to 7 of the flags are castling rights. Generations up to v031d wrote
# none. Later ones need the king at home and a rook of his on that side of him
# (on e1 and in the corner, unless some games are Chess960), and a right that a
# game has lost comes back neither in it nor in the positions beside it.
broken_record() {
  local rights=none
  if [[ $GEN > v031d ]]; then
    rights=standard
    if [[ " $DATAGEN " == *" dfrc "* ]]; then rights=chess960; fi
  fi
  local leaves=
  if [[ " $DATAGEN " == *" leafstart "* ]]; then leaves=1; fi
  perl -e '
    open(my $r, "<:raw", $ARGV[0]) && open(my $m, "<:raw", "$ARGV[0].moves") or die "$!\n";
    my ($rights, $leaves) = @ARGV[1, 2];
    # The game so far: the rights by ply, those of its last record, its ply, and whether positions beside it have begun.
    my ($i, @had, $have, $last, $beside) = (0);
    while (read($r, my $record, 32)) {
      read($m, my $move, 2);
      my ($men, $codes, $result, $flags, $white, $black, $ply) = unpack("a8 h32 x2 C4 v", $record);
      my $n = unpack("%32b*", $men);
      my $from = unpack("v", $move) & 63;
      my $bad = $n < 2 || $n > 32 || $result > 2 || $white > 63 || $black > 63 || $white == $black || $ply > 600 ||
          $move eq "\0\0" || grep { !vec($men, $_, 1) } $white, $black, $from;
      my $castle = $flags >> 4;
      if ($castle && !$bad) {
        $bad = $rights eq "none";
        my $bits = unpack("b64", $men);
        my $man = sub { vec($men, $_[0], 1) ? substr($codes, substr($bits, 0, $_[0]) =~ tr/1//, 1) : "" };
        for my $right (grep { $castle >> $_ & 1 } 0 .. 3) {   # White short and long, Black short and long
          my ($home, $king, $k, $rook) = $right < 2 ? (0, $white, "5", "3") : (56, $black, "b", "9");
          my @squares = $right & 1 ? ($home .. $king - 1) : ($king + 1 .. $home + 7);
          @squares = $king == $home + 4 ? $squares[$right & 1 ? 0 : -1] : () if $rights eq "standard";
          $bad ||= $king < $home || $king > $home + 7 || $man->($king) ne $k || !grep { $man->($_) eq $rook } @squares;
        }
      }
      # Bit 3 without bit 2: a game that began at a leaf of our search (datagen leafstart).
      if (($flags & 12) == 8) { $bad ||= !$leaves; (@had, $have, $last, $beside) = () }
      if (($flags & 12) == 12) {
        $beside = 1;
        my $from = $ply < 3 ? 0 : $ply - 3;   # it left the game one to three plies before
        $bad ||= $castle & ~(($from > $last ? $have : $had[$from]) // 15);
      } else {
        # A new game; its first ply can also be above the last one of a game that ended at once.
        if (!defined $last || $beside || $ply <= $last || $ply < 13 && $castle & ~$have) {
          (@had, $have, $last, $beside) = ();
        }
        $bad ||= $castle & ~($have // 15);
        if (defined $last) { $had[$_] = $have for $last + 1 .. $ply - 1 }
        ($had[$ply], $have, $last) = ($castle, $castle, $ply);
      }
      if ($bad) { print $i; last }
      $i++;
    }' "$1" "$rights" "$leaves"
}

# Developers: a pack comes from outside, so check every byte before it gets
# near the training data, and never let it write outside data/volunteer/.
check() {
  (( $# )) || die "check FILE.tar.gz ..."
  cd "$(dirname "$0")/.."
  [ -f Cargo.toml ] || die "check runs from the repository's scripts/"
  mkdir -p data/volunteer
  local pack member members key a b c d e name total seen files f
  tmp=
  trap 'rm -rf "$tmp"' EXIT
  for pack in "$@"; do
    case $pack in /*) ;; *) pack=$OLDPWD/$pack ;; esac
    rm -rf "$tmp"; tmp=$(mktemp -d)
    [ -f "$pack" ] || die "${pack##*/}: no such file"
    # gzip compares its checksum over everything; the tar of macOS does not.
    gzip -t < "$pack" 2> /dev/null && members=$(tar -tzf "$pack" 2> /dev/null) && [ -n "$members" ] ||
      die "${pack##*/}: cut short or damaged on the way, or not a pack at all (.tar.gz): ask for it again"
    while read -r member; do
      [[ $member == MANIFEST || $member =~ ^$FILE_RE$ ]] || die "${pack##*/}: unexpected member '$member'"
    done <<< "$members"
    tar -xzf "$pack" -C "$tmp" 2> /dev/null || die "${pack##*/}: cannot be unpacked"
    [ -f "$tmp/MANIFEST" ] && [ ! -L "$tmp/MANIFEST" ] || die "${pack##*/}: no manifest"
    # Every file is checked before any of them moves.
    name= seen= files= total=0
    while read -r key a b c d e || [ -n "$key" ]; do
      case $key in
        name) [[ $a =~ ^[a-z0-9][a-z0-9-]{1,23}$ ]] || die "${pack##*/}: '$a' is not a volunteer's name"; name=$a ;;
        generation) [[ $a == "$GEN" ]] || die "${pack##*/}: generation $a, this script takes $GEN"; seen=g$seen ;;
        tag) [[ $a == "$TAG" ]] || die "${pack##*/}: made by the engine $a, not $TAG"; seen=t$seen ;;
        bench) [[ $a == "$BENCH" ]] || die "${pack##*/}: bench $a, not $BENCH (another engine or network)"; seen=b$seen ;;
        datagen) [[ "$a $b $c $d $e" == "$DATAGEN" ]] ||
          die "${pack##*/}: played with the settings '$a $b $c $d $e', not '$DATAGEN'"; seen=d$seen ;;
        file)
          [[ -n $name && $a == vol-$name-n$NODES-$GEN-*.bin ]] || die "${pack##*/}: $a is not $name's $GEN file"
          [[ $b =~ ^[0-9]{1,12}$ && $c =~ ^[0-9a-f]{64}$ && $d =~ ^[0-9a-f]{64}$ ]] || die "${pack##*/}: bad line for $a"
          for f in "$a" "$a.moves"; do
            [ -f "$tmp/$f" ] && [ ! -L "$tmp/$f" ] || die "${pack##*/}: $f missing"
            [[ $'\n'$members$'\n' == *$'\n'$f$'\n'* ]] || die "${pack##*/}: $f listed twice"
            members=$(grep -vxF -- "$f" <<< "$members") || true
          done
          [[ $(sha "$tmp/$a") == "$c" && $(sha "$tmp/$a.moves") == "$d" ]] || die "${pack##*/}: $a damaged (checksum)"
          [[ $(size "$tmp/$a") == $(( b * 32 )) && $(size "$tmp/$a.moves") == $(( b * 2 )) ]] ||
            die "${pack##*/}: $a is not $b whole records"
          f=$(broken_record "$tmp/$a")
          [ -z "$f" ] || die "${pack##*/}: $a: record $f is not a position from our games"
          if [ -e "data/volunteer/$a" ]; then echo "$a: already here, skipped"
          else files="$files $a"; total=$(( total + b )); fi
          ;;
      esac
    done < "$tmp/MANIFEST"
    [[ $seen == *g* && $seen == *t* && $seen == *b* && $seen == *d* ]] || die "${pack##*/}: manifest incomplete"
    [[ $members == MANIFEST ]] || die "${pack##*/}: the manifest says nothing of $(grep -vxF -m 1 MANIFEST <<< "$members")"
    for f in $files; do mv "$tmp/$f" "$tmp/$f.moves" data/volunteer/; done
    echo "$(date -u +%FT%TZ) ${pack##*/} $name $total" >> data/volunteer/received.log
    echo "${pack##*/}: $total positions from $name into data/volunteer/"
  done
}

case ${1:-} in
  setup) setup "${2:-}" ;;
  start) start "${2:-}" "${3:-}" ;;
  _run) run "$2" "$3" ;;
  status) status ;;
  stop) stop ;;
  pack) pack ;;
  check) shift; check "$@" ;;
  *) usage ;;
esac
