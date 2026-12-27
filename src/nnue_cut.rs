//! A network cut to its tree (`cut_width`, off by default). In any one search
//! a quarter of the first layer's products says next to nothing, but in
//! another search it is another quarter. So the first thread watches which of
//! them the answers hang on in the tree at hand, and the others are left out,
//! each replaced by its mean in that tree. (Idea and counts are our own:
//! RoomMind, 26 December 2026.)
//!
//! This is the form that measures what the cut costs in strength: the sums are
//! still kept whole, so it saves no time. What is left out has weight zero in
//! a copy of the first layer, and its mean goes into the biases.
//!
//! The choice hangs on counts of evaluations, never on time, and changes only
//! between two iterations. Each colour's view chooses for itself, and so does
//! each network of the file, which answers whole until it has a choice. The
//! search after takes the choice over; a new game starts without one.

use super::*;
use crate::nnue::PARTS;
use crate::params::*;
use std::sync::{Arc, Mutex};

/// Products of one view.
const VIEW: usize = HIDDEN / 2;
/// The first of them that the threat rows do not reach. Those rows are far more
/// than the piece rows, so a build that copies rows wants them whole.
const FREE: usize = if THREAT_HIDDEN < VIEW { THREAT_HIDDEN } else { 0 };

/// For each network of the file its output layers without the products left
/// out, two for each bucket: White to move and Black to move.
pub type Choice = [Option<Arc<[Head]>>; PARTS];

pub fn on() -> bool {
    (cut_width() as usize) < HIDDEN
}

/// What was seen of one network's products, by side to move, view and product.
struct Count {
    /// Evaluations in this search, and how many bring the next choice.
    asked: u64,
    due: u64,
    /// Evaluations looked at, by side to move; older searches count for less.
    seen: [f32; 2],
    value: [[f32; HIDDEN]; 2],
    /// How steeply the answer follows the product, squared; that times the
    /// product, and times its square.
    steep: [[f32; HIDDEN]; 2],
    steep_value: [[f32; HIDDEN]; 2],
    steep_square: [[f32; HIDDEN]; 2],
}

pub struct Cut {
    pub choice: Choice,
    counts: Vec<Count>,
}

impl Count {
    const NEW: Count = Count {
        asked: 0,
        due: 0,
        seen: [0.0; 2],
        value: [[0.0; HIDDEN]; 2],
        steep: [[0.0; HIDDEN]; 2],
        steep_value: [[0.0; HIDDEN]; 2],
        steep_square: [[0.0; HIDDEN]; 2],
    };

    #[inline(never)]
    fn look(&mut self, head: &Head, l1: &Input, stm: usize, scale: i64, stands_for: f32) {
        // SAFETY: an evaluation has just written it.
        let x = unsafe { l1.bytes.assume_init_ref() };
        let y1 = layer1::<false>(head, l1);
        let mut x2 = [0u8; 2 * L1];
        for i in 0..L1 {
            let y = y1[i].clamp(-16383, 16383);
            x2[i] = ((y * y + (1 << (SQUARE_SHIFT - 1))) >> SQUARE_SHIFT).min(127) as u8;
            x2[L1 + i] = ((y1[i] + 32) >> 6).clamp(0, 127) as u8;
        }
        // Back through the layers: what one unit more of each number would
        // change in the answer, nothing where a number stands at its limit.
        let mut back = [0f32; L1];
        back[L1 - 1] = 16.0;
        let mut out = head.l3_b as i64 + 16 * y1[L1 - 1] as i64;
        for j in 0..L2 {
            let mut y = head.l2_b[j];
            for i in 0..2 * L1 {
                y += x2[i] as i32 * head.l2_w[i / 4][weight::<L2>(j, i % 4)] as i32;
            }
            let z = (y + 32) >> 6;
            out += (z.clamp(0, 127) * head.l3_w[j]) as i64;
            if z <= 0 || z >= 127 {
                continue;
            }
            let last = head.l3_w[j] as f32 / 64.0;
            for i in 0..L1 {
                if x2[i] < 127 {
                    let slope = 2.0 * y1[i] as f32 / (1 << SQUARE_SHIFT) as f32;
                    back[i] += last * slope * head.l2_w[i / 4][weight::<L2>(j, i % 4)] as f32;
                }
                if x2[L1 + i] > 0 && x2[L1 + i] < 127 {
                    back[i] += last / 64.0 * head.l2_w[(L1 + i) / 4][weight::<L2>(j, (L1 + i) % 4)] as f32;
                }
            }
        }
        // A centipawn in a decided position matters less than in a level one.
        let cp = (out * scale / (UNIT << 10)) as f32 / 300.0;
        let matter = 1.0 / (1.0 + cp * cp);
        self.seen[stm] += stands_for;
        for view in 0..2 {
            for p in 0..VIEW {
                let s = slot((view ^ stm) * VIEW + p);
                let mut steep = 0f32;
                for o in 0..L1 {
                    steep += back[o] * head.l1_w[s / 4][weight::<L1>(o, s % 4)] as f32;
                }
                let steep = stands_for * (steep * matter) * (steep * matter);
                let (v, j) = (x[s] as f32, view * VIEW + p);
                self.value[stm][j] += stands_for * v;
                self.steep[stm][j] += steep;
                self.steep_value[stm][j] += steep * v;
                self.steep_square[stm][j] += steep * v * v;
            }
        }
    }

    /// The mean of product `j` with `stm` to move.
    fn mean(&self, stm: usize, j: usize) -> f32 {
        if self.seen[stm] >= 1000.0 {
            self.value[stm][j] / self.seen[stm]
        } else {
            (self.value[0][j] + self.value[1][j]) / (self.seen[0] + self.seen[1]).max(1.0)
        }
    }

    /// What the answers lose (squared, summed) if product `j` always has its mean.
    fn loss(&self, j: usize) -> f32 {
        (0..2)
            .map(|stm| {
                let m = self.mean(stm, j);
                self.steep_square[stm][j] - 2.0 * m * self.steep_value[stm][j] + m * m * self.steep[stm][j]
            })
            .sum()
    }

    /// The products left out, by view and product.
    fn left_out(&self) -> [bool; HIDDEN] {
        let mut out = [false; HIDDEN];
        for view in 0..2 {
            let mut losses: Vec<(f32, usize)> = (FREE..VIEW).map(|p| view * VIEW + p).map(|j| (self.loss(j), j)).collect();
            losses.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
            for &(_, j) in &losses[..(HIDDEN - cut_width() as usize) / 2] {
                out[j] = true;
            }
        }
        out
    }

    /// The network's output layers `heads`, each for both sides to move, with
    /// means in place of what is left out.
    fn choose(&self, heads: &[Head]) -> Arc<[Head]> {
        let out = self.left_out();
        let cut = |i: usize| {
            let (head, stm) = (&heads[i / 2], i % 2);
            // SAFETY: a head is numbers only.
            let mut head: Head = unsafe { std::ptr::read(head) };
            let mut means = [0f32; L1];
            for j in (0..HIDDEN).filter(|&j| out[j]) {
                let mean = self.mean(stm, j);
                let s = slot((j / VIEW ^ stm) * VIEW + j % VIEW);
                for o in 0..L1 {
                    let w = &mut head.l1_w[s / 4][weight::<L1>(o, s % 4)];
                    means[o] += mean * *w as f32;
                    *w = 0;
                }
            }
            for o in 0..L1 {
                head.l1_b[o] += means[o].round() as i32;
            }
            head
        };
        (0..2 * heads.len()).map(cut).collect()
    }

    fn age(&mut self) {
        let keep = cut_carry() as f32 / 100.0;
        self.asked = 0;
        self.due = cut_first() as u64;
        self.seen.iter_mut().for_each(|n| *n *= keep);
        for table in [&mut self.value, &mut self.steep, &mut self.steep_value, &mut self.steep_square] {
            table.iter_mut().flatten().for_each(|n| *n *= keep);
        }
    }

    /// Whether enough was seen for a choice, in this search or before.
    fn ready(&self) -> bool {
        self.seen[0] + self.seen[1] >= cut_first() as f32
    }
}

impl Cut {
    pub fn new() -> Cut {
        Cut { choice: Default::default(), counts: Vec::new() }
    }

    /// The output layers that answer now. The first thread also counts.
    #[inline(always)]
    pub fn head<'a>(&'a mut self, part: usize, heads: &'a [Head], bucket: usize, stm: usize, l1: &Input, scale: i64) -> &'a Head {
        if !on() {
            return &heads[bucket];
        }
        if let Some(count) = self.counts.get_mut(part) {
            count.asked += 1;
            let every = if self.choice[part].is_none() { cut_every() } else { cut_rare() };
            if count.asked % every as u64 == 0 {
                count.look(&heads[bucket], l1, stm, scale, every as f32);
            }
        }
        match &self.choice[part] {
            Some(cut) => &cut[2 * bucket + stm],
            None => &heads[bucket],
        }
    }

    /// A search begins. The first thread chooses from all that the last one
    /// saw; the others will take that over (`renew`).
    pub fn begin<'a>(&mut self, first: bool, heads: impl Fn(usize) -> &'a [Head], shared: &Mutex<Choice>) {
        if !first {
            self.counts = Vec::new();
            return self.choice.clone_from(&shared.lock().unwrap());
        }
        if self.counts.is_empty() {
            self.counts.resize_with(PARTS, || Count::NEW);
        }
        for (part, count) in self.counts.iter_mut().enumerate() {
            if count.asked > 0 && count.ready() {
                self.choice[part] = Some(count.choose(heads(part)));
            }
            count.age();
        }
        shared.lock().unwrap().clone_from(&self.choice);
    }

    /// An iteration begins: the first thread chooses anew where this search has
    /// asked a network often enough, and each time four times as often as
    /// before; the others take over what it chose.
    pub fn renew<'a>(&mut self, first: bool, heads: impl Fn(usize) -> &'a [Head], shared: &Mutex<Choice>) {
        if !first {
            return self.choice.clone_from(&shared.lock().unwrap());
        }
        for (part, count) in self.counts.iter_mut().enumerate() {
            if count.asked >= count.due && count.ready() {
                self.choice[part] = Some(count.choose(heads(part)));
                while count.due <= count.asked {
                    count.due *= 4;
                }
                shared.lock().unwrap()[part].clone_from(&self.choice[part]);
            }
        }
    }
}
