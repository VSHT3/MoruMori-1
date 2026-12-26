"""gate.py FILE: the eight rules of a lean search.rs behind LE_ON / LE_SH (bits), for prices rule by rule"""
import sys
p=sys.argv[1]; s=open(p).read()
def r(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a); s=s.replace(a,b)
r('const ST_HASH: u8 = 0;\n','''const fn mask(s: Option<&str>, other: u32) -> u32 {
    let Some(s) = s else { return other };
    let (b, mut i, mut n) = (s.as_bytes(), 0, 0);
    while i < b.len() { n = n * 10 + (b[i] - b'0') as u32; i += 1; }
    n
}
const LE_ON: u32 = mask(option_env!("LE_ON"), 255);
const LE_SH: u32 = mask(option_env!("LE_SH"), 0);
const OUT: u32 = 1; const ANSW: u32 = 2; const BAND: u32 = 4; const NOISE: u32 = 8;
const HOPE: u32 = 16; const TWO: u32 = 32; const SUNK: u32 = 64; const LATE: u32 = 128;
const fn on(rule: u32) -> bool { LE_ON & rule != 0 }
const fn has(rule: u32) -> bool { (LE_ON | LE_SH) & rule != 0 }
use std::hint::black_box;
const ST_HASH: u8 = 0;
''')
r('        self.hoping = if cut_node { ply } else { usize::MAX };','        if has(TWO) { self.hoping = if cut_node { ply } else { usize::MAX }; }')
r('            self.hoping == ply && !in_check','            has(TWO) && self.hoping == ply && !in_check')
r('let tries = tries.get_or_insert_with(|| self.quiet_tries(pos, ply));','let tries = tries.get_or_insert_with(|| { let two = self.quiet_tries(pos, ply); if on(TWO) { two } else { black_box(two); [Move::NONE; 2] } });')
r('                    self.hoping = usize::MAX;','                    if has(TWO) { self.hoping = usize::MAX; }')
r('self.counts.wary((margin + more).max(depth * 4));','{ let m = (margin + more).max(depth * 4); if on(NOISE) { self.counts.wary(m) } else { if has(NOISE) { black_box(self.counts.wary(m)); } m } };')
r('self.counts.roomy(few, pos.stm).max(1);','if on(BAND) { self.counts.roomy(few, pos.stm).max(1) } else { if has(BAND) { black_box(self.counts.roomy(few, pos.stm).max(1)); } few };')
r('let acquainted = if !pv_node && entry','let acquainted = if on(HOPE) && !pv_node && entry')
r('            if sunk >= 4\n','            if has(SUNK) && sunk >= 4\n')
r('                asked += 1;\n                continue;\n','                if on(SUNK) { asked += 1; continue; }\n                black_box(mv);\n')
i=s.index('if menace.leaves('); a=s.rindex('if !in_check && reach <= 4',0,i); s=s[:a]+'if has(OUT) && !in_check && reach <= 4'+s[a+len('if !in_check && reach <= 4'):]
i=s.index('if menace.leaves('); j=s.index('continue;',i); s=s[:j]+'if on(OUT) { continue; } black_box(mv);'+s[j+9:]
i=s.index('if menace.answered('); a=s.rindex('if quiet && !in_check {',0,i); s=s[:a]+'if has(ANSW) && '+s[a+3:]
i=s.index('if menace.answered('); j=s.index('spared -= PLY / 2;',i); s=s[:j]+'if on(ANSW) { spared -= PLY / 2; } else { black_box(spared); }'+s[j+18:]
r('if quiet && !pv_node && !testing && depth <= 8 && stands != -INF {','if has(SUNK) && quiet && !pv_node && !testing && depth <= 8 && stands != -INF {')
i=s.index('previous.number >= 4 && hist > 6000'); a=s.rindex('if quiet',0,i); s=s[:a]+'if has(LATE) && '+s[a+3:]
i=s.index('previous.number >= 4 && hist > 6000'); j=s.index('spared -= PLY;',i); s=s[:j]+'if on(LATE) { spared -= PLY; } else { black_box(spared); }'+s[j+14:]
r('if tells_late && quiet','if has(BAND) && tells_late && quiet')
i=s.index('self.counts.note_result('); a=s.rindex('        if !testing',0,i); s=s[:a]+'        if has(NOISE) && !testing'+s[a+len('        if !testing'):]
open(p,'w').write(s)
