//! Single-worker research build. TRACE_CUTS=1 writes one account per root.
//! Every event is either a search node or the interval that produced a
//! table answer. All such dependencies point backward, including a change
//! of move on a retained bound. A reverse pass therefore suffices.

use crate::{position::Position, tt::*, types::*};
use std::{cell::RefCell, collections::HashMap};

#[derive(Clone, Copy, Default)]
struct Span { start: u32, end: u32 }
const NODE: Span = Span { start:u32::MAX, end:0 };

#[derive(Clone, Copy, Default)]
struct Visit {
    start: u32,
    key: u64,
    parent: u64,
    clock: u8,
    depth: i32,
    ply: usize,
    context: u64,
    repeated: bool,
}

#[derive(Clone, Copy)]
struct Claim { at: Visit, child: Visit, end:u32, bar: i32, mv: Move }
#[derive(Clone, Copy)]
struct Update { at: Visit, depth: i32, score: i32, bound: u8 }

impl Claim {
    // The earlier proof of P >= bar rested on Q <= -bar. A LOWER bound
    // in Q can undermine that witness. It can never disprove P by itself.
    fn challenge(self, change: Update, beta: i32) -> bool {
        let c = self.child;
        c.key == change.at.key && c.clock == change.at.clock && !c.repeated && !change.at.repeated
            && change.at.start >= self.end && change.at.parent != self.at.key
            && c.depth > 0 && change.depth >= c.depth && change.bound & BOUND_LOWER != 0
            && change.score.abs() < MATE_IN_MAX && change.score > -beta && change.score > -self.bar
    }
}

#[derive(Default)]
struct Book {
    live: bool,
    events: Vec<Span>,
    owner: Vec<Span>,
    ranges: Vec<(Span, u16)>,
    here: Visit,
    path: Vec<u64>,
    last: Visit,
    pending: Option<Claim>,
    proof: HashMap<u64,Claim>,
    news: HashMap<u64,Option<Update>>,
    // Table cuts, move cuts tracked, late changes, actual contradiction,
    // same reversible history on both visits and no path duplication.
    hits: [[u64;5];3],
}

thread_local!(static BOOK:RefCell<Book>=RefCell::new(Book::default()));

pub fn begin() {
    BOOK.with_borrow_mut(|b| {
        b.live=std::env::var_os("TRACE_CUTS").is_some();
        if !b.live {return}
        b.events.clear(); b.ranges.clear(); b.owner.fill(Span::default());
        b.proof.clear(); b.news.clear(); b.path.clear(); b.hits=[[0;5];3];
        b.here=Visit::default(); b.last=Visit::default(); b.pending=None;
    });
}

pub struct Frame(Option<Visit>);

pub fn enter(p:&Position, depth:i32, ply:usize) -> Frame {
    BOOK.with_borrow_mut(|b| {
        if !b.live {return Frame(None)}
        let parent=b.here;
        let context=if p.halfmove==0 || ply==0 {0} else {parent.context.rotate_left(11)^parent.key};
        let key=p.table_key();
        let repeated=b.path.iter().rev().take(p.halfmove as usize).any(|&v|v==key);
        b.here=Visit { start:b.events.len() as u32, key, parent:parent.key, clock:p.halfmove, depth, ply, context, repeated };
        b.path.push(key); b.events.push(NODE);
        Frame(Some(parent))
    })
}
impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(parent)=self.0 {
            BOOK.with_borrow_mut(|b| { b.path.pop(); b.last=b.here; b.here=parent; b.pending=None; });
        }
    }
}

pub fn mark() -> u32 {BOOK.with_borrow(|b|b.events.len() as u32)}

pub fn remember(before:u32, last:u32, tag:u16) {
    if before<last {
        BOOK.with_borrow_mut(|b|b.ranges.push((Span{start:before,end:last},tag)));
    }
}

pub fn link(mv:Move, bar:i32) {
    BOOK.with_borrow_mut(|b| {
        if b.live {b.pending=Some(Claim{at:b.here,child:b.last,end:b.events.len() as u32,bar,mv});}
    });
}

pub fn hit(slot:usize) {
    BOOK.with_borrow_mut(|b| {
        if b.live && let Some(s)=b.owner.get(slot).copied() && s.start<s.end {
            b.events.push(s);
        }
    });
}

pub fn write(slot:usize, slots:usize, key:u64, mv:Move, score:i32, depth:i32, bound:u8, keep:bool) {
    BOOK.with_borrow_mut(|b| {
        if !b.live {return}
        if b.owner.len()!=slots {b.owner.resize(slots,Span::default())}
        if keep && b.owner[slot].end>0 {b.events.push(b.owner[slot]);}
        b.owner[slot]=if bound==BOUND_NONE && !keep {Span::default()} else {Span{start:b.here.start,end:b.events.len() as u32}};
        let claim=b.pending.take();
        if bound==BOUND_NONE { b.proof.remove(&key); return; }
        assert_eq!(key,b.here.key);
        if let Some(slot)=b.news.get_mut(&key) {
            *slot=Some(Update {at:b.here,score,depth:depth & (LENT-1),bound});
        }
        if let Some(proof)=claim && proof.mv==mv && bound==BOUND_LOWER && proof.child.ply==proof.at.ply+1
            && proof.child.depth>0 && !proof.at.repeated && !proof.child.repeated && proof.bar.abs()<MATE_IN_MAX {
            b.news.entry(proof.child.key).or_default();
            b.proof.insert(key,proof);
        } else {
            b.proof.remove(&key);
        }
    });
}

pub fn answered(e:TTEntry, beta:i32, depth:i32) {
    BOOK.with_borrow_mut(|b| {
        if !b.live || e.score<beta || beta.abs()>=MATE_IN_MAX {return}
        let counts=&mut b.hits[band(depth)];counts[0]+=1;
        let Some(&c)=b.proof.get(&b.here.key) else {return};
        if c.mv!=e.mv || c.at.clock!=b.here.clock || b.here.repeated {return}
        counts[1]+=1;
        let Some(&Some(u))=b.news.get(&c.child.key) else {return};
        if u.at.start<c.end {return}
        counts[2]+=1;
        if c.challenge(u,beta) {
            counts[3]+=1;
            counts[4]+=(c.at.context==b.here.context && c.child.context==u.at.context) as u64;
        }
    });
}

pub fn band(depth:i32)->usize { if depth<5 {0}else if depth<10 {1}else{2} }

// A later outer interval replaces its nested intervals. A kept read of
// a discarded result pays back the entire span of the result's producer,
// including further reads inside it. A read of an ancestor whose own start
// is not discarded is not a read of every unsuccessful sibling below it.
fn account(events:&[Span], ranges:&[(Span,u16)]) -> (u64,Vec<[u64;2]>) {
    let mut tag=vec![0u16;events.len()];
    let mut earliest=vec![u32::MAX;events.len()];
    let mut count=vec![[0,0];1+ranges.iter().map(|r|r.1 as usize).max().unwrap_or(0)];
    for &(s,k) in ranges {tag[s.start as usize..s.end as usize].fill(k);}
    let (mut alive,mut nodes)=(u32::MAX,0u64);
    for (i,s) in events.iter().enumerate().rev() {
        alive=alive.min(earliest[i]);
        let k=tag[i] as usize;
        let keep=k==0 || alive<=i as u32;
        if s.start==u32::MAX {
            nodes+=1;
            count[k][0]+=1;
            count[k][1]+=(!keep) as u64;
        } else if keep && tag[s.start as usize]!=0 {
            assert!(s.start<s.end && s.end<=i as u32);
            let start=&mut earliest[s.end as usize-1];
            *start=(*start).min(s.start);
        }
    }
    (nodes,count)
}

pub fn finish(searched:u64) {
    BOOK.with_borrow_mut(|b| {
        if !b.live {return}
        b.live=false;
        let (n,c)=account(&b.events,&b.ranges);
        assert_eq!(n,searched);
        for (i,[raw,left]) in c.iter().copied().enumerate().skip(1) {
            if raw!=0 {println!("lost {i} {raw} {left}");}
        }
        for (i,[hits,old,new,broke,strict]) in b.hits.iter().copied().enumerate() {
            println!("hits {i} {hits} {old} {new} {broke} {strict}");
        }
        println!("total {n}");
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_waste_and_transitive_reads_are_charged_once() {
        // Node 4 needs the producer at 2; that producer itself uses 0.
        let stream=[NODE,NODE,NODE,Span{start:0,end:1},NODE,Span{start:2,end:4}];
        let (n,groups)=account(&stream,&[(Span{start:0,end:1},1),(Span{start:0,end:4},2)]);
        assert_eq!(n,4);
        assert_eq!(groups[1],[0,0]);
        assert_eq!(groups[2],[3,1]);
        // When the reader goes away as well, none of its inputs are owed.
        let (_,groups)=account(&stream,&[(Span{start:0,end:6},1)]);
        assert_eq!(groups[1],[4,4]);
    }

    #[test]
    fn a_new_answer_is_not_necessarily_an_objection() {
        let at=Visit{key:24,..Visit::default()};
        let child=Visit{key:25,start:20,depth:8,parent:24,..Visit::default()};
        let c=Claim{at,child,end:32,bar:30,mv:Move::new(1,18,QUIET)};
        let x=Update{at:Visit{start:60,parent:32,..child},depth:8,bound:BOUND_LOWER,score:-29};
        assert!(c.challenge(x,31));
        assert!(!c.challenge(Update{depth:7,..x},31));
        assert!(!c.challenge(Update{bound:BOUND_UPPER,..x},31));
        assert!(!c.challenge(Update{at:Visit{start:20,..x.at},..x},31));
        assert!(!c.challenge(Update{at:Visit{start:31,..x.at},..x},31));
        assert!(!c.challenge(Update{at:Visit{repeated:true,..x.at},..x},31));
        assert!(!c.challenge(Update{at:Visit{clock:2,..x.at},..x},31));
        assert!(!c.challenge(Update{at:Visit{parent:24,..x.at},..x},31));
        assert!(!c.challenge(x,29));
        assert!(!c.challenge(Update{score:-30,..x},31));
    }
}
