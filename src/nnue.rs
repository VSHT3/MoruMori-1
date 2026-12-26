//! Neural network evaluation.
//!
//! The network sees the board twice, once from each side's point of view.
//! Each view is a set of (piece, square) features, horizontally mirrored so
//! that the viewer's king is always on files a-d, and selected by which
//! bucket the viewer's king stands in. The features of a view are summed
//! into an "accumulator" of `HIDDEN` numbers, which changes by only a few
//! additions and subtractions per move; a single output layer, chosen by how
//! many pieces remain, turns the two accumulators into a score. Which bucket
//! and which output layer a board has, a network says itself (`Maps`).
//!
//! Accumulators live on a stack indexed by search ply and are brought up to
//! date lazily: a node that never asks for an evaluation never pays for one.
//! When a king move changes a view's orientation the accumulator cannot be
//! updated step by step; it is rebuilt from a cache holding, for every
//! orientation, the last accumulator computed and the board it belongs to,
//! so that only the pieces that differ have to be added or removed.
//!
//! That is file format 2. Format 3 (`nnue_sparse.rs`) keeps the views, the
//! accumulators and their bookkeeping, with input weights of 8 bits, and puts
//! a deeper output network behind them: pairs of accumulator values
//! multiplied, a first layer that only looks at the products that are not
//! zero, and two small layers. A binary is built for the format of the
//! network it bundles (build.rs).

use crate::position::Position;
use crate::types::*;
use std::sync::atomic::{AtomicPtr, Ordering::Relaxed};

// HIDDEN, INPUT_BUCKETS and OUTPUT_BUCKETS: the shape of the network this
// binary is built for, and PARTS and ANSWERS: how many of them the file holds
// and which one each board asks; read from the network file by build.rs.
include!(concat!(env!("OUT_DIR"), "/arch.rs"));

/// Accumulator values are stored in 255ths.
#[cfg(not(sparse_net))]
const QA: i32 = 255;
#[cfg(not(sparse_net))]
const SCALE: i64 = 400;

const MAGIC: &[u8; 4] = b"MGNA";
#[cfg(not(sparse_net))]
const VERSION: u32 = 2;
#[cfg(sparse_net)]
const VERSION: u32 = 3;
use crate::answers::{self, HEADER};
#[cfg(threats)]
use crate::answers::Heavy;
/// Header word 13 of a file with the threat inputs of docs/threats-v2.md.
const THREAT_SET: u32 = 2;
/// Bit 8 of header word 13: pawn-pair rows follow the threat rows. Bits
/// 9-11: their rank distance (1-5; 0 means 5, any two ranks of 2-7).
#[cfg_attr(not(pawn_pairs), allow(dead_code))]
const PAWN_PAIRS: u32 = 1 << 8;
/// Header word 13 with this build's pawn pairs.
#[cfg(all(pawn_pairs, test))]
const PAIR_WORD: u32 = THREAT_SET | PAWN_PAIRS | if PAIR_RANKS == 5 { 0 } else { (PAIR_RANKS as u32) << 9 };

/// One input weight: 16 bits in format 2, 8 in format 3.
#[cfg(not(sparse_net))]
type Weight = i16;
#[cfg(sparse_net)]
type Weight = i8;

#[cfg(sparse_net)]
#[path = "nnue_sparse.rs"]
mod sparse;

#[cfg(all(threats, not(sparse_net)))]
compile_error!("--features threats needs a format 3 network: build with MORUMORI_BUNDLE=<format 3 .nnue>");
#[cfg(all(pawn_pairs, not(threats)))]
compile_error!("pawn pairs need the threat build");

/// Threat inputs (docs/threats-v2.md): the accumulator stack's threat parts.
#[cfg(threats)]
#[path = "nnue_threats.rs"]
mod threat_acc;
#[cfg(feature = "threat-stats")]
pub use threat_acc::print_stats;
#[cfg(threats)]
use threat_acc::refresh;

/// Whether rooks have a say in which network answers where there is no queen,
/// and whether queens have one, or the men alone.
const ROOKS_ASK: bool = differ(0, 1);
const QUEENS_ASK: bool = ROOKS_ASK || differ(1, 2);

/// Whether two kinds of board (`answers::kind`) ever ask different networks.
const fn differ(a: usize, b: usize) -> bool {
    let mut men = 0;
    while men < 33 && ANSWERS[a][men] == ANSWERS[b][men] {
        men += 1;
    }
    men < 33
}

/// What a file holds.
#[repr(transparent)]
pub struct Network {
    parts: [Part; PARTS],
}

impl Network {
    /// Whether a move changes the same rows of both (`load_second`).
    #[cfg(threats)]
    pub fn alike(&self, other: &Network) -> bool {
        let alike = |(a, b): (&Part, &Part)| a.maps.king == b.maps.king && a.castles == b.castles;
        self.parts.iter().zip(&other.parts).all(alike)
    }

    /// The part asked about a board with `men`, with or without a `queen` and a `rook`.
    /// (Like idea: Triumviratus 8.0 chooses its input weights by the number of
    /// men, 8.1 and 9.0 by material; Stockfish 16.1 to 18 choose a whole network
    /// by the balance of material.)
    #[inline(always)]
    fn part(men: u32, queen: bool, rook: bool) -> usize {
        if PARTS == 1 { 0 } else { ANSWERS[answers::kind(QUEENS_ASK && queen, ROOKS_ASK && rook)][men as usize] as usize }
    }

    /// The part asked about `pos`.
    #[inline(always)]
    fn part_of(pos: &Position) -> usize {
        Self::part(pos.occ().count_ones(), pos.pieces[QUEEN] != 0, pos.pieces[ROOK] != 0)
    }
}

/// Which of its weights a network asks for a board. Header bytes 20..52 and the
/// table behind the header, so each network of a file has maps of its own
/// (docs/netformat.md).
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Maps {
    /// King bucket for each square of the queenside half (a1, b1, c1, d1, a2, ...).
    king: [u8; 32],
    /// Output layers by men, without a queen on the board and with one.
    head: answers::ByBoard,
}

impl Maps {
    /// The maps of the network at the front of `net`: its header, and what
    /// follows the header if there is a table.
    fn read(net: &[u8]) -> Maps {
        Maps { king: net[20..52].try_into().unwrap(), head: answers::heads(net, OUTPUT_BUCKETS) }
    }

    /// Whether the build has every bucket and every layer the maps name.
    fn fit(&self) -> bool {
        self.king.iter().all(|&b| (b as usize) < INPUT_BUCKETS) && self.head.iter().flatten().all(|&b| (b as usize) < OUTPUT_BUCKETS)
    }

    /// The output layers that answer for `pos`.
    #[inline(always)]
    fn head(&self, pos: &Position) -> usize {
        self.head[(pos.pieces[QUEEN] != 0) as usize][pos.occ().count_ones() as usize] as usize
    }
}

#[cfg(not(sparse_net))]
#[repr(C, align(64))]
struct Part {
    ft_weights: [[i16; HIDDEN]; INPUT_BUCKETS * 768],
    ft_bias: [i16; HIDDEN],
    /// At most 127 in magnitude, in `qb`-ths.
    out_weights: [[i16; 2 * HIDDEN]; OUTPUT_BUCKETS],
    out_bias: [i32; OUTPUT_BUCKETS],
    /// Scale of the output weights, chosen by the trainer to use their full range.
    qb: i32,
    /// For dividing by `QA * qb` with a multiplication (see `Divisor`).
    unscale: Divisor,
    maps: Maps,
}

/// Format 3: input weights of 8 bits, and one output network (`sparse::Head`)
/// per piece-count bucket.
#[cfg(sparse_net)]
#[repr(C, align(64))]
struct Part {
    ft_weights: [[i8; HIDDEN]; INPUT_BUCKETS * 768],
    ft_bias: [i16; HIDDEN],
    heads: [sparse::Head; OUTPUT_BUCKETS],
    /// One row of 8-bit weights per threat feature, added into the first
    /// `THREAT_HIDDEN` numbers of the same accumulator as the piece rows, in
    /// the order `threats::row` gives.
    #[cfg(threats)]
    threat_weights: [[i8; THREAT_HIDDEN]; crate::threats::ROWS],
    /// The same for each pawn-pair feature.
    #[cfg(pawn_pairs)]
    pair_weights: [[i8; THREAT_HIDDEN]; crate::pawn_pairs::FEATURES],
    /// Whether any row for a rook that may still castle is not zero
    /// (`threat_acc::castling_man`): files without them lose no time.
    #[cfg(threats)]
    castles: bool,
    /// Centipawns per unit of the network's output, in 1024ths.
    out_scale: i64,
    maps: Maps,
}

/// Division of a 64-bit value by a fixed positive number, done as a
/// multiplication by its rounded-up reciprocal and a shift. The output scale
/// is only known when a network is loaded, so the compiler cannot do this
/// itself, and a real division is one of the slowest instructions there is.
/// Exact, rounding toward zero like `/`, for |n| < 2^46 and divisors up to
/// 2^18 (the error of the reciprocal, at most d / 2^64, times n stays below
/// one unit).
#[cfg(not(sparse_net))]
#[derive(Clone, Copy)]
struct Divisor(u64);

#[cfg(not(sparse_net))]
impl Divisor {
    fn new(d: u64) -> Divisor {
        debug_assert!(d > 1 && d <= 1 << 18);
        Divisor((((1u128 << 64) / d as u128) + 1) as u64)
    }

    #[inline(always)]
    fn divide(self, n: i64) -> i64 {
        debug_assert!(n.unsigned_abs() < 1 << 46);
        let q = ((n.unsigned_abs() as u128 * self.0 as u128) >> 64) as i64;
        if n < 0 { -q } else { q }
    }
}

/// Bytes of weights in a network file.
#[cfg(not(sparse_net))]
const BODY: usize =
    2 * (INPUT_BUCKETS * 768 * HIDDEN + HIDDEN + OUTPUT_BUCKETS * 2 * HIDDEN) + 4 * OUTPUT_BUCKETS;
#[cfg(sparse_net)]
const BODY: usize = INPUT_BUCKETS * 768 * HIDDEN + 2 * HIDDEN + OUTPUT_BUCKETS * sparse::HEAD_BYTES;

/// Bytes of the threat rows and of the pawn-pair rows behind them, in a file
/// that has them.
#[cfg(threats)]
const THREAT_BYTES: usize = crate::threats::FEATURES * THREAT_HIDDEN;
#[cfg(not(threats))]
const THREAT_BYTES: usize = 0;
#[cfg(pawn_pairs)]
const PAIR_BYTES: usize = crate::pawn_pairs::FEATURES * THREAT_HIDDEN;
#[cfg(not(pawn_pairs))]
const PAIR_BYTES: usize = 0;

/// Bytes of the rows that the lean form leaves out of a network whose boards may
/// have these heavy pieces.
#[cfg(threats)]
const fn left_out(heavy: Heavy) -> usize {
    let heavy_rows = (!heavy.queens as usize + !heavy.rooks as usize) * 128 * INPUT_BUCKETS;
    (heavy_rows + 64 * INPUT_BUCKETS - 32) * HIDDEN + (crate::threats::FEATURES - crate::threats::count_asked(heavy)) * THREAT_HIDDEN
}

/// The build ends here if its network file is cut off or too long. The program
/// would refuse the file and play on with the hand-written evaluation.
const _: () = {
    if let Some((bytes, threats, pairs)) = BUNDLED {
        let whole = BODY + if threats { THREAT_BYTES } else { 0 } + if pairs { PAIR_BYTES } else { 0 };
        let mut part = 0;
        while part < PARTS {
            #[cfg(threats)]
            let whole = whole - if LEAN { left_out(heavy_of(part)) } else { 0 };
            assert!(bytes[part] == whole, "the network file to build with is not whole: its size is not what its header says");
            part += 1;
        }
    }
};

/// The heavy pieces that may stand on the boards of a `part` of the build.
#[cfg(threats)]
const fn heavy_of(part: usize) -> Heavy {
    let (mut kinds, mut i) = ([false; 3], 0);
    while i < 3 * 33 {
        kinds[i / 33] |= ANSWERS[i / 33][i % 33] as usize == part;
        i += 1;
    }
    Heavy::of(kinds)
}

/// The rule of the lean form for the piece rows (docs/netformat.md): whether some
/// board of a network with this map of king buckets has the row. Its own king
/// stands on files a to d and in the row's bucket. The pawns of the first and
/// the last rank stay: castling rights are there, and room for more.
#[cfg(threats)]
fn piece_asked(king: &[u8; 32], heavy: Heavy, row: usize) -> bool {
    let (bucket, own, sq) = (row / 768, row % 768 < 384, row % 64);
    match row % 384 / 64 {
        KING => !own || (sq & 7 < 4 && king[(sq >> 3) * 4 + (sq & 7)] as usize == bucket),
        QUEEN => heavy.queens,
        ROOK => heavy.rooks,
        _ => true,
    }
}

#[cfg(sparse_net)]
const PIECE_ROWS: usize = INPUT_BUCKETS * 768;

/// Where the rows of one kind stand in a file, one behind the other.
#[cfg(sparse_net)]
struct FileRows {
    width: usize,
    /// How many the file has.
    count: usize,
    /// In the lean form the place of each row, `MISSING` if the file has it not.
    places: Option<Vec<u32>>,
}

#[cfg(sparse_net)]
impl FileRows {
    const MISSING: u32 = u32::MAX;

    fn all(count: usize, width: usize) -> FileRows {
        FileRows { width, count, places: None }
    }

    /// Those of which `asked` says that some board has them.
    #[cfg(threats)]
    fn lean(asked: impl Iterator<Item = bool>, width: usize) -> FileRows {
        let mut count = 0;
        let place = |asked| {
            count += asked as u32;
            if asked { count - 1 } else { FileRows::MISSING }
        };
        let places = Some(asked.map(place).collect());
        FileRows { width, count: count as usize, places }
    }

    fn bytes(&self) -> usize {
        self.count * self.width
    }

    /// Row `i` of those in `file`; zeros for one that is not there.
    #[inline(always)]
    fn row<'a>(&self, file: &'a [u8], i: usize) -> &'a [u8] {
        static NOTHING: [u8; HIDDEN] = [0; HIDDEN];
        match self.places.as_ref().map_or(i as u32, |places| places[i]) {
            FileRows::MISSING => &NOTHING[..self.width],
            place => &file[place as usize * self.width..][..self.width],
        }
    }
}

static NETWORK: AtomicPtr<Network> = AtomicPtr::new(std::ptr::null_mut());
/// A whole second file of the same shape, if one is asked for a second
/// opinion (`load_second`): every answer is then the mean of both.
#[cfg(threats)]
static SECOND: AtomicPtr<Network> = AtomicPtr::new(std::ptr::null_mut());

#[cfg(embedded_net)]
static EMBEDDED: &[u8] = include_bytes!(env!("MORUMORI_BUNDLED_NET"));

#[cfg(test)]
thread_local! {
    /// A network for the test on this thread alone: the others go on without.
    pub static TEST_NETWORK: std::cell::Cell<Option<&'static Network>> = const { std::cell::Cell::new(None) };
    /// The same for `second`.
    #[cfg(threats)]
    pub static TEST_SECOND: std::cell::Cell<Option<&'static Network>> = const { std::cell::Cell::new(None) };
}

/// The active network, if one is loaded.
#[inline(always)]
pub fn network() -> Option<&'static Network> {
    #[cfg(test)]
    if let Some(net) = TEST_NETWORK.get() {
        return Some(net);
    }
    unsafe { NETWORK.load(Relaxed).as_ref() }
}

/// The second file's networks, if one is loaded.
#[cfg(threats)]
pub fn second() -> Option<&'static Network> {
    #[cfg(test)]
    if let Some(net) = TEST_SECOND.get() {
        return Some(net);
    }
    unsafe { SECOND.load(Relaxed).as_ref() }
}

/// The default of the option `SecondFile`.
#[cfg(threats)]
pub const DEFAULT_SECOND: &str = if cfg!(embedded_second) { "<built-in>" } else { "<none>" };

/// Ask the networks of the file `name` as well (`<built-in>`: of the one in the
/// program), or nobody else again (`<none>`).
/// The file must part the boards, choose king buckets and know castling rights as
/// the first does: then a move changes the same rows of both. The output layers
/// it chooses may be others.
/// As with `install`, the one before it is the caller's to `free`.
#[cfg(threats)]
pub fn load_second(name: &str) -> Result<(), String> {
    let net = match name {
        "<none>" | "" => {
            SECOND.store(std::ptr::null_mut(), Relaxed);
            return Ok(());
        }
        #[cfg(embedded_second)]
        "<built-in>" => make(include_bytes!(env!("MORUMORI_BUNDLED_SECOND")))?,
        path => make(&std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?)?,
    };
    let first = network().ok_or("a second network needs a first one")?;
    // SAFETY: `make` made it.
    let two = unsafe { &*net };
    if !first.alike(two) {
        // SAFETY: nobody has seen it yet.
        unsafe { free(two) };
        return Err("the second network file has other king buckets than the first, or one of them alone has castling rows".into());
    }
    SECOND.store(net, Relaxed);
    Ok(())
}

/// Checks one network of a file and lays it out at `net`.
///
/// # Safety
/// `net` has room for a part.
unsafe fn parse(bytes: &[u8], net: *mut Part) -> Result<(), String> {
    if bytes.len() < HEADER || &bytes[0..4] != MAGIC {
        return Err("not a MoruMori-1 network file".into());
    }
    let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap());
    if word(0) != VERSION {
        return Err(format!("network file version {} (this build reads {VERSION})", word(0)));
    }
    // The high half of word 3: the first layer's width after the products
    // (format 3), 0 for 16.
    let l1 = match word(3) >> 16 {
        0 => 16,
        n => n as usize,
    };
    let shape = (word(1) as usize, word(2) as usize, (word(3) & 0xffff) as usize, l1);
    if shape != (HIDDEN, INPUT_BUCKETS, OUTPUT_BUCKETS, L1) {
        return Err(format!(
            "network shape {shape:?} does not match this build ({HIDDEN}, {INPUT_BUCKETS}, {OUTPUT_BUCKETS}, {L1})"
        ));
    }
    let maps = Maps::read(bytes);
    if !maps.fit() {
        return Err("the maps of the network name a king bucket or output layer that it does not have".into());
    }
    let body = bytes.get(answers::front(bytes)..).unwrap_or_default();
    // Header word 13: the threat inputs whose rows follow the rest (format 3),
    // in bit 8 whether pawn-pair rows follow those, in bits 9-11 their rank
    // distance; bit 12 and the upper half are for `answers`. Bit 13: the lean form.
    let (threat_set, pairs, ranks) = (word(13) & 0xFF, word(13) & PAWN_PAIRS != 0, word(13) >> 9 & 7);
    let lean = answers::is_lean(bytes);
    if word(13) >> 14 & 3 != 0 || ((pairs || lean) && threat_set != THREAT_SET) || ranks > 5 || (!pairs && ranks != 0) {
        return Err(format!(
            "network header word 13 is {:#x} (this source reads 0, {THREAT_SET} and {:#x} with a rank distance 0-5 in bits 9-11)",
            word(13),
            THREAT_SET | PAWN_PAIRS
        ));
    }
    let threat_bytes = match threat_set {
        0 => 0,
        #[cfg(threats)]
        THREAT_SET => {
            // Header word 14: the width of the threat rows, 0 for HIDDEN.
            let width = match word(14) as usize {
                0 => HIDDEN,
                k => k,
            };
            if width != THREAT_HIDDEN {
                return Err(format!("network threat rows are {width} wide, this build reads {THREAT_HIDDEN}"));
            }
            THREAT_BYTES
        }
        #[cfg(not(threats))]
        THREAT_SET => {
            return Err("the network has threat inputs: build the engine with it bundled (MORUMORI_BUNDLE=<file>)".into());
        }
        n => return Err(format!("network threat input set {n} is unknown (this source reads 0 and {THREAT_SET})")),
    };
    // Pawn-pair rows, as wide as the threat rows.
    #[cfg(pawn_pairs)]
    let pair_bytes = if pairs {
        let ranks = if ranks == 0 { 5 } else { ranks as usize };
        if ranks != PAIR_RANKS {
            return Err(format!("network pawn pairs reach {ranks} ranks, this build reads {PAIR_RANKS}"));
        }
        PAIR_BYTES
    } else {
        0
    };
    #[cfg(not(pawn_pairs))]
    let pair_bytes = if pairs {
        return Err("the network has pawn-pair inputs: build the engine with it bundled (MORUMORI_BUNDLE=<file>)".into());
    } else {
        0
    };
    let whole = BODY + threat_bytes + pair_bytes;
    #[cfg(threats)]
    let heavy = lean.then(|| answers::heavy(bytes));
    #[cfg(threats)]
    let whole = whole - heavy.map_or(0, left_out);
    if body.len() != whole {
        return Err(format!("network file holds {} bytes of weights, expected {whole}", body.len()));
    }
    // SAFETY: the caller's room. The struct is plain arrays of numbers, for
    // which zeros are valid; any padding stays zero.
    let net = unsafe {
        net.write_bytes(0, 1);
        &mut *net
    };
    net.maps = maps;
    #[cfg(sparse_net)]
    {
        let rows = FileRows::all(PIECE_ROWS, HIDDEN);
        #[cfg(threats)]
        let rows = heavy.map_or(rows, |heavy| FileRows::lean((0..PIECE_ROWS).map(|row| piece_asked(&maps.king, heavy, row)), HIDDEN));
        let (pieces, body) = body.split_at(rows.bytes());
        // Biases and layers, then the threat rows, then the pawn-pair rows.
        #[cfg_attr(not(threats), allow(unused_variables))]
        let (layers, body) = body.split_at(BODY - PIECE_ROWS * HIDDEN);
        sparse::fill(net, |i| rows.row(pieces, i), layers, word(12))?;
        #[cfg(threats)]
        {
            let rows = heavy.map_or(FileRows::all(crate::threats::FEATURES, THREAT_HIDDEN), |heavy| {
                FileRows::lean(crate::threats::asked(heavy).into_iter(), THREAT_HIDDEN)
            });
            let threats = (threat_set != 0).then_some((&rows, body));
            #[cfg(not(pawn_pairs))]
            threat_acc::fill_rows(net, threats)?;
            #[cfg(pawn_pairs)]
            threat_acc::fill_rows(net, threats, pairs.then(|| &body[body.len() - pair_bytes..]))?;
        }
    }
    #[cfg(not(sparse_net))]
    fill(net, body, word(12) as i32)?;
    Ok(())
}

/// The weights of a format 2 file, in file order.
#[cfg(not(sparse_net))]
fn fill(net: &mut Part, body: &[u8], qb: i32) -> Result<(), String> {
    if !(1..=1024).contains(&qb) {
        return Err(format!("network output scale {qb} out of range"));
    }
    let (words, biases) = body.split_at(BODY - 4 * OUTPUT_BUCKETS);
    let mut values = words.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]));
    let mut fill = |dst: &mut [i16]| dst.iter_mut().for_each(|d| *d = values.next().unwrap());
    net.ft_weights.iter_mut().for_each(|row| fill(row));
    fill(&mut net.ft_bias);
    net.out_weights.iter_mut().for_each(|row| fill(row));
    for (dst, b) in net.out_bias.iter_mut().zip(biases.chunks_exact(4)) {
        *dst = i32::from_le_bytes(b.try_into().unwrap());
    }
    net.qb = qb;
    net.unscale = Divisor::new((QA * qb) as u64);
    if net.out_weights.iter().flatten().any(|w| w.unsigned_abs() > 127) {
        return Err("network output weight out of range".into());
    }
    // The evaluation adds up 16- and 32-bit numbers without checking, so a
    // file is only accepted if no position can make them overflow: at most
    // 32 pieces add their weights to an accumulator, and every activation
    // is at most QA.
    let largest = |values: &[i16]| values.iter().map(|w| w.unsigned_abs() as u64).max().unwrap_or(0);
    let input = net.ft_weights.iter().map(|row| largest(row)).max().unwrap_or(0);
    if 32 * input + largest(&net.ft_bias) > i16::MAX as u64 {
        return Err("network input weights could overflow an accumulator".into());
    }
    let heaviest =
        net.out_weights.iter().map(|row| row.iter().map(|w| w.unsigned_abs() as u64).sum::<u64>()).max().unwrap_or(0);
    if (QA as u64 * QA as u64) * heaviest > i32::MAX as u64 {
        return Err("network output weights could overflow the output sum".into());
    }
    Ok(())
}

/// The memory a network is kept in. On Linux it is aligned to 2 MiB and marked
/// for transparent huge pages, so that the input weights, read at random
/// rows, cost far fewer page-table misses.
fn room() -> std::alloc::Layout {
    let layout = std::alloc::Layout::new::<Network>();
    if cfg!(target_os = "linux") { layout.align_to(crate::tt::HUGE).unwrap().pad_to_align() } else { layout }
}

/// Memory for a network, or null if the system has no room for one.
fn place() -> *mut Network {
    // SAFETY: the layout is not empty.
    unsafe {
        let p = std::alloc::alloc(room());
        #[cfg(target_os = "linux")]
        if !p.is_null() {
            crate::tt::mark_huge(p, room().size());
        }
        p.cast()
    }
}

/// A copy of the network, or null if the system has no room for it.
fn copy(net: &Network) -> *mut Network {
    let p = place();
    if !p.is_null() {
        // SAFETY: the memory is new and large enough.
        unsafe { std::ptr::copy_nonoverlapping(net, p, 1) };
    }
    p
}

/// Make the network at `net`, from `place`, the active one. The one before it
/// stays in memory, as a search may still hold it, until somebody who knows
/// better calls `free`.
fn install(net: *mut Network) {
    NETWORK.store(net, Relaxed);
}

/// Give back the memory of a network that is no longer the active one.
///
/// # Safety
/// `net` came from `network()` and nothing uses it any more.
pub unsafe fn free(net: &'static Network) {
    let net = std::ptr::from_ref(net).cast_mut();
    // SAFETY: made by `install`, with this layout (which is a box's where
    // it was one).
    unsafe { std::alloc::dealloc(net.cast(), room()) };
}

/// What a second file's accumulators need beside `Memory`: the numbers alone.
/// Which plies are computed and which rows a move changes is the same for both.
#[cfg(threats)]
#[cfg_attr(target_os = "linux", repr(C, align(0x20_0000)))]
#[cfg_attr(not(target_os = "linux"), repr(C, align(64)))]
struct Beside {
    cache: [Cached; 4 * INPUT_BUCKETS * PARTS],
    vals: [[[i16; HIDDEN]; 2 * PARTS]; MAX_PLY + 8],
}

/// The second file as one thread sees it.
#[cfg(threats)]
struct Second {
    memory: Box<Beside>,
    /// The file the cache was filled from.
    net: *const Network,
}

/// The active network once more, in the memory next to the thread that made
/// the copy: a machine with several memories reads its own much faster.
#[derive(Default)]
pub struct Nearby(Option<(*const Network, *mut Network)>);

// SAFETY: the pointers are to weights that nobody changes.
unsafe impl Send for Nearby {}

impl Nearby {
    /// The copy, made or renewed if it is not one of the active network; that
    /// network itself if there is no room for one.
    pub fn network(&mut self) -> Option<&'static Network> {
        network().map(|net| self.of(net))
    }

    fn of(&mut self, net: &'static Network) -> &'static Network {
        if self.0.is_none_or(|(of, _)| !std::ptr::eq(of, net)) {
            self.forget();
            let own = copy(net);
            if own.is_null() {
                return net;
            }
            self.0 = Some((net, own));
        }
        // SAFETY: whoever gets it stops using it before `forget`, as with
        // `free`.
        self.0.map_or(net, |(_, own)| unsafe { &*own })
    }

    /// Give the copy back. No search may be using it.
    pub fn forget(&mut self) {
        if let Some((_, own)) = self.0.take() {
            // SAFETY: made by `copy`, with this layout.
            unsafe { std::alloc::dealloc(own.cast(), room()) };
        }
    }
}

impl Drop for Nearby {
    fn drop(&mut self) {
        self.forget();
    }
}

/// Load the network named by the MORUMORI_NET environment variable
/// ("none" for the hand-written evaluation), or else the one built into
/// the binary, if there is one.
pub fn init() {
    match std::env::var("MORUMORI_NET") {
        Ok(path) if path == "none" => return unload(),
        Ok(path) => match load_file(&path) {
            Ok(()) => return,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        Err(_) => {}
    }
    #[cfg(embedded_net)]
    let bundled = load(EMBEDDED);
    #[cfg(feature = "hosted")]
    let bundled = read(crate::single::host::NetworkFile::open());
    #[cfg(any(embedded_net, feature = "hosted"))]
    if let Err(e) = bundled {
        eprintln!("built-in network rejected: {e}");
    }
}

/// The second file named by the MORUMORI_SECOND environment variable, or the one
/// in the program.
#[cfg(threats)]
pub fn init_second() {
    if let Err(e) = load_second(std::env::var("MORUMORI_SECOND").as_deref().unwrap_or(DEFAULT_SECOND)) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

pub fn load_file(path: &str) -> Result<(), String> {
    load(&std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?)
}

/// The network of a file whose bytes are here already.
pub fn load(bytes: &[u8]) -> Result<(), String> {
    install(make(bytes)?);
    Ok(())
}

/// The same, not yet the active one.
fn make(bytes: &[u8]) -> Result<*mut Network, String> {
    let net = place();
    if net.is_null() {
        std::alloc::handle_alloc_error(room());
    }
    // SAFETY: the memory is `place`'s, and given back if nothing came of it.
    unsafe {
        if let Err(e) = write(bytes, net) {
            std::alloc::dealloc(net.cast(), room());
            return Err(e);
        }
    }
    Ok(net)
}

/// Every part of a file, one after the other, to where the network is to be.
/// A build for several networks also takes a file with a single one, so that a
/// network fresh from the trainer can be checked and played by it, and any file
/// in which one network answers for the boards of several of the build's.
///
/// # Safety
/// `net` has room for a network.
unsafe fn write(bytes: &[u8], net: *mut Network) -> Result<(), String> {
    let (nets, who) = answers::networks(bytes)?;
    // Which network of the file takes the place of each of the build's.
    let mut own = [None; PARTS];
    for (&place, &answers) in ANSWERS.as_flattened().iter().zip(who.as_flattened()) {
        if *own[place as usize].get_or_insert(answers) != answers {
            return Err(format!("the file's {} networks part the boards in another way than this build's {PARTS}", nets.len()));
        }
    }
    for (i, own) in own.into_iter().enumerate() {
        let own = nets[own.unwrap() as usize];
        // SAFETY: a `Network` is its parts, one behind the other.
        unsafe { parse(own, net.cast::<Part>().add(i))? };
    }
    Ok(())
}

/// The bundled network from a file beside the program or packed into it: a
/// console or an old PC has no room for the file and the network at once, so
/// the bytes go straight to their places, and only the small layers after the
/// accumulators, whose order in memory is another, by way of a buffer.
/// `parse` checks what a stranger's file could break; this one belongs to the
/// program, so what stands in front of each network and the length are enough.
#[cfg(any(feature = "console", feature = "hosted"))]
pub fn read(file: impl std::io::Read) -> Result<(), String> {
    let place = place();
    if place.is_null() {
        return Err("no memory for the network".into());
    }
    // SAFETY: plain arrays of numbers; zeros are valid. The memory is
    // `place`'s, and given back if nothing came of it.
    unsafe {
        place.write_bytes(0, 1);
        if let Err(e) = read_to(file, &mut *place) {
            std::alloc::dealloc(place.cast(), room());
            return Err(e);
        }
    }
    install(place);
    Ok(())
}

#[cfg(any(feature = "console", feature = "hosted", all(test, pawn_pairs, not(target_feature = "avx2"))))]
fn read_to(file: impl std::io::Read, net: &mut Network) -> Result<(), String> {
    use std::io::Read;
    const { assert!(cfg!(all(sparse_net, threats, pawn_pairs)) && !cfg!(target_feature = "avx2")) };
    /// What stands in front of each network this program was built for: its
    /// header, and the table if it has one (else the first weights). The
    /// boards and maps of the later ones are not in the first header.
    const EXPECTED: [[u8; HEADER + answers::TABLE]; PARTS] = {
        let file = include_bytes!(env!("MORUMORI_BUNDLED_NET"));
        let (mut fronts, mut i, mut at) = ([[0; HEADER + answers::TABLE]; PARTS], 0, 0);
        while i < PARTS {
            fronts[i] = *file.split_at(at).1.first_chunk().unwrap();
            at += match answers::length(&fronts[i]) {
                Some(length) => length,
                None => file.len() / PARTS,
            };
            i += 1;
        }
        fronts
    };

    fn bytes<const N: usize>(rows: &mut [[i8; N]]) -> &mut [u8] {
        // SAFETY: rows of i8 have no padding, and any byte is an i8.
        unsafe { std::slice::from_raw_parts_mut(rows.as_mut_ptr().cast(), std::mem::size_of_val(rows)) }
    }
    /// Rows from the file to their places. Those that the lean form leaves out
    /// are zero.
    fn fill<const N: usize>(file: &mut impl Read, rows: &mut [[i8; N]], asked: impl FnOnce() -> Vec<bool>) -> std::io::Result<()> {
        if !LEAN {
            return file.read_exact(bytes(rows));
        }
        let mut at = 0;
        for run in asked().chunk_by(|a, b| a == b) {
            let rows = bytes(&mut rows[at..at + run.len()]);
            if run[0] { file.read_exact(rows)? } else { rows.fill(0) }
            at += run.len();
        }
        Ok(())
    }
    let failed = |e: std::io::Error| format!("cannot read the network: {e}");
    // The lean form has thousands of short runs of rows; without a buffer each
    // of them would be a call to the system. What is longer goes past it.
    let mut file = std::io::BufReader::with_capacity(if LEAN { 1 << 16 } else { 0 }, file);
    // With room for the table behind it.
    let mut header = [0; HEADER + answers::TABLE];
    for (part, expected) in net.parts.iter_mut().zip(&EXPECTED) {
        file.read_exact(&mut header[..HEADER]).map_err(failed)?;
        let front = answers::front(&header);
        file.read_exact(&mut header[HEADER..front]).map_err(failed)?;
        if header[..front] != expected[..front] {
            return Err("this is another network than the program was built for".into());
        }
        part.maps = Maps::read(&header);
        let heavy = answers::heavy(&header);
        fill(&mut file, &mut part.ft_weights, || (0..PIECE_ROWS).map(|row| piece_asked(&part.maps.king, heavy, row)).collect()).map_err(failed)?;
        let mut rest = vec![0; BODY - std::mem::size_of_val(&part.ft_weights)];
        file.read_exact(&mut rest).map_err(failed)?;
        for (d, b) in part.ft_bias.iter_mut().zip(rest.chunks_exact(2)) {
            *d = i16::from_le_bytes([b[0], b[1]]);
        }
        let mut at = 2 * HIDDEN;
        for head in part.heads.iter_mut() {
            sparse::read_head(head, &rest, &mut at);
        }
        fill(&mut file, &mut part.threat_weights, || crate::threats::asked(heavy)).map_err(failed)?;
        file.read_exact(bytes(&mut part.pair_weights)).map_err(failed)?;
        part.out_scale = u32::from_le_bytes(*header[52..].first_chunk().unwrap()) as i64;
        part.castles = threat_acc::castling_rows(&part.ft_weights);
    }
    // In all these programs the network is the end of what they read.
    match file.read_exact(&mut [0]) {
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(()),
        Err(e) => Err(failed(e)),
        Ok(()) => Err("the file goes on behind the network that the program was built for".into()),
    }
}

/// Switch back to the hand-written evaluation.
pub fn unload() {
    NETWORK.store(std::ptr::null_mut(), Relaxed);
}

/// Orientation of one view: vertical flip for Black, horizontal mirror when
/// the king is on files e-h, and the king's bucket.
#[derive(Clone, Copy, PartialEq, Eq)]
struct View {
    flip: usize,
    bucket: usize,
}

impl View {
    /// Index into the refresh cache: one slot per side, mirror state and bucket.
    #[inline(always)]
    fn slot(self, persp: usize) -> usize {
        (persp * 2 + (self.flip & 1)) * INPUT_BUCKETS + self.bucket
    }
}

/// The view of `persp` with its king on `ksq`, in the buckets of `maps`.
#[inline(always)]
fn view(maps: &Maps, persp: usize, ksq: usize) -> View {
    let k = ksq ^ (persp * 56);
    let mirror = if k & 7 >= 4 { 7 } else { 0 };
    let k = k ^ mirror;
    View { flip: (persp * 56) ^ mirror, bucket: maps.king[(k >> 3) * 4 + (k & 7)] as usize }
}

/// Feature offset of each piece code as seen by each side: own pieces
/// first, then the opponent's, 64 squares per piece type.
/// (Sixteen entries, so that the code for an empty square may be looked up
/// before it is thrown away.)
const PIECE_OFFSET: [[usize; 16]; 2] = {
    let mut t = [[0; 16]; 2];
    let mut persp = 0;
    while persp < 2 {
        let mut piece = 0;
        while piece < 12 {
            t[persp][piece] = ((piece / 6) ^ persp) * 384 + (piece % 6) * 64;
            piece += 1;
        }
        persp += 1;
    }
    t
};

#[inline(always)]
fn feature(persp: usize, v: View, piece: usize, sq: usize) -> usize {
    debug_assert!(persp < 2 && piece < 16 && sq < 64);
    v.bucket * 768 + unsafe { *PIECE_OFFSET.get_unchecked(persp).get_unchecked(piece) } + (sq ^ v.flip)
}

/// The input weights of one feature. Features are made by `feature` from
/// pieces and squares of real boards, so the index is always in range.
#[inline(always)]
fn row(net: &Part, feature: usize) -> &[Weight; HIDDEN] {
    debug_assert!(feature < INPUT_BUCKETS * 768);
    unsafe { net.ft_weights.get_unchecked(feature) }
}

#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Entry {
    /// Both views for each network of the file, one after the other.
    vals: [[i16; HIDDEN]; 2 * PARTS],
    computed: [bool; 2 * PARTS],
    /// A king move changed this view's orientation: rebuild rather than update.
    refresh: [bool; 2],
    /// The first board after a border: another network answers from here on.
    hand: bool,
    n_add: u8,
    n_sub: u8,
    add: [(u8, u8); 2],
    sub: [(u8, u8); 2],
    #[cfg(threats)]
    th: threat_acc::Ply,
}

/// The accumulator of one view orientation and the board it was built for.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Cached {
    vals: [i16; HIDDEN],
    #[cfg(not(threats))]
    pieces: [u64; 6],
    #[cfg(not(threats))]
    colors: [u64; 2],
    #[cfg(threats)]
    board: [u8; 64],
    /// The rooks that may still castle (none if `Part::castles` says no).
    #[cfg(threats)]
    rooks: u64,
}

impl Cached {
    /// An empty board, whose accumulator is just the biases.
    fn empty(bias: [i16; HIDDEN]) -> Cached {
        Cached {
            vals: bias,
            #[cfg(not(threats))]
            pieces: [0; 6],
            #[cfg(not(threats))]
            colors: [0; 2],
            #[cfg(threats)]
            board: [NO_PIECE; 64],
            #[cfg(threats)]
            rooks: 0,
        }
    }
}

/// What every evaluation reads and writes, in one piece on huge pages
/// (`tt::zeroed`: the alignment is `tt::HUGE`). Zeros are a valid beginning.
#[cfg_attr(target_os = "linux", repr(C, align(0x20_0000)))]
#[cfg_attr(not(target_os = "linux"), repr(C, align(64)))]
struct Memory {
    /// Filled when the first network comes (`Accumulators::reset`).
    cache: [Cached; 4 * INPUT_BUCKETS * PARTS],
    stack: [Entry; MAX_PLY + 8],
}

impl Memory {
    fn new() -> Box<Memory> {
        // SAFETY: all fields are numbers and truth values, for which zero bytes
        // are valid, or not yet anything.
        unsafe { zeros() }
    }
}

/// A box full of zeros, made where it is to be.
///
/// # Safety
/// Zeros are a valid `T`.
unsafe fn zeros<T>() -> Box<T> {
    let layout = std::alloc::Layout::new::<T>();
    // SAFETY: the memory is the global allocator's, with the type's own layout.
    unsafe {
        let p = crate::tt::zeroed(layout).cast::<T>();
        if p.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        Box::from_raw(p)
    }
}

pub struct Accumulators {
    memory: Box<Memory>,
    /// The part of the network asked last.
    part: usize,
    /// The network the cache was filled from.
    cache_net: *const Network,
    #[cfg(threats)]
    second: Option<Second>,
    /// Its maps, for `push`, which does not see it.
    #[cfg(not(threats))]
    maps: Maps,
}

// The raw pointer is only compared, never dereferenced.
unsafe impl Send for Accumulators {}

#[cfg_attr(threats, allow(dead_code))]
#[inline(always)]
fn add_sub(out: &mut [i16; HIDDEN], src: &[i16; HIDDEN], a: &[Weight; HIDDEN], s: &[Weight; HIDDEN]) {
    for i in 0..HIDDEN {
        out[i] = src[i] + a[i] as i16 - s[i] as i16;
    }
}

#[cfg_attr(threats, allow(dead_code))]
#[inline(always)]
fn add_sub2(out: &mut [i16; HIDDEN], src: &[i16; HIDDEN], a: &[Weight; HIDDEN], s1: &[Weight; HIDDEN], s2: &[Weight; HIDDEN]) {
    for i in 0..HIDDEN {
        out[i] = src[i] + a[i] as i16 - s1[i] as i16 - s2[i] as i16;
    }
}

#[cfg_attr(threats, allow(dead_code))]
#[inline(always)]
fn add2_sub2(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    a1: &[Weight; HIDDEN],
    a2: &[Weight; HIDDEN],
    s1: &[Weight; HIDDEN],
    s2: &[Weight; HIDDEN],
) {
    for i in 0..HIDDEN {
        out[i] = src[i] + a1[i] as i16 + a2[i] as i16 - s1[i] as i16 - s2[i] as i16;
    }
}

/// Bring the cached accumulator for this view's orientation in line with
/// `pos` and copy it out.
#[cfg(not(threats))]
fn refresh(net: &Part, cache: &mut [Cached], out: &mut [i16; HIDDEN], pos: &Position, persp: usize) {
    let v = view(&net.maps, persp, pos.king_sq(persp));
    let c = &mut cache[v.slot(persp)];
    // A board has at most 32 pieces, so at most 32 are added and 32 removed.
    let (mut added, mut removed) = ([0usize; 32], [0usize; 32]);
    let (mut n_add, mut n_sub) = (0, 0);
    for colour in [WHITE, BLACK] {
        for pt in PAWN..=KING {
            let now = pos.pieces[pt] & pos.colors[colour];
            let was = c.pieces[pt] & c.colors[colour];
            let piece = colour * 6 + pt;
            let mut bits = now & !was;
            while bits != 0 {
                added[n_add] = feature(persp, v, piece, pop_lsb(&mut bits));
                n_add += 1;
            }
            let mut bits = was & !now;
            while bits != 0 {
                removed[n_sub] = feature(persp, v, piece, pop_lsb(&mut bits));
                n_sub += 1;
            }
        }
    }
    c.pieces = pos.pieces;
    c.colors = pos.colors;
    // A slice of the accumulator at a time, small enough to stay in
    // registers while every changed piece is added or removed: each value is
    // read and written once instead of once per piece.
    const TILE: usize = if HIDDEN % 128 == 0 {
        128
    } else if HIDDEN % 64 == 0 {
        64
    } else if HIDDEN % 32 == 0 {
        32
    } else {
        16
    };
    let mut t = 0;
    while t < HIDDEN {
        let mut tile: [i16; TILE] = c.vals[t..t + TILE].try_into().unwrap();
        for &f in &added[..n_add] {
            let w = &row(net, f)[t..t + TILE];
            for i in 0..TILE {
                tile[i] = tile[i].wrapping_add(w[i] as i16);
            }
        }
        for &f in &removed[..n_sub] {
            let w = &row(net, f)[t..t + TILE];
            for i in 0..TILE {
                tile[i] = tile[i].wrapping_sub(w[i] as i16);
            }
        }
        c.vals[t..t + TILE].copy_from_slice(&tile);
        out[t..t + TILE].copy_from_slice(&tile);
        t += TILE;
    }
}

/// The output layer on x86-64: clamping by saturation, and several sums so
/// that the multiply-adds do not wait on each other.
#[cfg(all(target_feature = "avx2", not(sparse_net)))]
mod avx2 {
    use super::{HIDDEN, QA};
    use core::arch::x86_64::*;

    #[inline(always)]
    pub unsafe fn load(p: *const i16) -> __m256i {
        unsafe { _mm256_loadu_si256(p.cast()) }
    }

    /// clamp(x, 0, QA) of two vectors in three instructions instead of
    /// four: packing to bytes saturates to 0..=255, and unpacking each half
    /// with zeros puts the lanes back in their original order.
    #[inline(always)]
    unsafe fn clamp2(a: __m256i, b: __m256i) -> (__m256i, __m256i) {
        const { assert!(QA == 255) };
        unsafe {
            let p = _mm256_packus_epi16(a, b);
            let zero = _mm256_setzero_si256();
            (_mm256_unpacklo_epi8(p, zero), _mm256_unpackhi_epi8(p, zero))
        }
    }

    /// `sum` plus x^2 * w summed in pairs, given y = x * w, which fits in 16
    /// bits because |w| <= 127.
    #[inline(always)]
    unsafe fn dot(sum: __m256i, y: __m256i, x: __m256i) -> __m256i {
        #[cfg(target_feature = "avxvnni")]
        unsafe {
            _mm256_dpwssd_avx_epi32(sum, y, x)
        }
        #[cfg(not(target_feature = "avxvnni"))]
        unsafe {
            _mm256_add_epi32(sum, _mm256_madd_epi16(y, x))
        }
    }

    #[inline(always)]
    unsafe fn term(sum: __m256i, x: __m256i, w: *const i16) -> __m256i {
        unsafe { dot(sum, _mm256_mullo_epi16(x, load(w)), x) }
    }

    /// Σ clamp(x, 0, QA)^2 * w over the accumulator whose 16 values at `i`
    /// are `acc(i)`, called once for each `i` in increasing order.
    #[inline(always)]
    pub unsafe fn output_sum(w: *const i16, mut acc: impl FnMut(usize) -> __m256i) -> i32 {
        unsafe {
            let mut s = [_mm256_setzero_si256(); 4];
            let mut i = 0;
            while i + 64 <= HIDDEN {
                let (x0, x1) = clamp2(acc(i), acc(i + 16));
                let (x2, x3) = clamp2(acc(i + 32), acc(i + 48));
                s[0] = term(s[0], x0, w.add(i));
                s[1] = term(s[1], x1, w.add(i + 16));
                s[2] = term(s[2], x2, w.add(i + 32));
                s[3] = term(s[3], x3, w.add(i + 48));
                i += 64;
            }
            if HIDDEN % 64 >= 32 {
                let (x0, x1) = clamp2(acc(i), acc(i + 16));
                s[0] = term(s[0], x0, w.add(i));
                s[1] = term(s[1], x1, w.add(i + 16));
                i += 32;
            }
            if HIDDEN % 32 == 16 {
                let x = _mm256_min_epi16(_mm256_max_epi16(acc(i), _mm256_setzero_si256()), _mm256_set1_epi16(QA as i16));
                s[2] = term(s[2], x, w.add(i));
            }
            let sum = _mm256_add_epi32(_mm256_add_epi32(s[0], s[1]), _mm256_add_epi32(s[2], s[3]));
            let s = _mm_add_epi32(_mm256_castsi256_si128(sum), _mm256_extracti128_si256::<1>(sum));
            let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b01_00_11_10>(s));
            let s = _mm_add_epi32(s, _mm_shuffle_epi32::<0b00_00_00_01>(s));
            _mm_cvtsi128_si32(s)
        }
    }
}

/// Sum over one accumulator of clamp(x, 0, QA)^2 * weight. Every version
/// computes exactly the same integer, so the bench node count is the same
/// on every machine.
#[cfg(not(sparse_net))]
#[inline(always)]
fn activate(acc: &[i16; HIDDEN], weights: &[i16]) -> i32 {
    debug_assert!(weights.len() == HIDDEN);
    const { assert!(HIDDEN % 16 == 0) };
    #[cfg(target_feature = "avx2")]
    unsafe {
        avx2::output_sum(weights.as_ptr(), |i| avx2::load(acc.as_ptr().add(i)))
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        use core::arch::aarch64::*;
        let zero = vdupq_n_s16(0);
        let qa = vdupq_n_s16(QA as i16);
        let (mut s0, mut s1, mut s2, mut s3) = (vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0));
        let mut i = 0;
        while i < HIDDEN {
            let x0 = vminq_s16(vmaxq_s16(vld1q_s16(acc.as_ptr().add(i)), zero), qa);
            let x1 = vminq_s16(vmaxq_s16(vld1q_s16(acc.as_ptr().add(i + 8)), zero), qa);
            // x * w fits in 16 bits because |w| <= 127; the widening
            // multiply-add by x again gives x^2 * w exactly.
            let y0 = vmulq_s16(x0, vld1q_s16(weights.as_ptr().add(i)));
            let y1 = vmulq_s16(x1, vld1q_s16(weights.as_ptr().add(i + 8)));
            s0 = vmlal_s16(s0, vget_low_s16(y0), vget_low_s16(x0));
            s1 = vmlal_high_s16(s1, y0, x0);
            s2 = vmlal_s16(s2, vget_low_s16(y1), vget_low_s16(x1));
            s3 = vmlal_high_s16(s3, y1, x1);
            i += 16;
        }
        vaddvq_s32(vaddq_s32(vaddq_s32(s0, s1), vaddq_s32(s2, s3)))
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    {
        let mut sum = 0i32;
        for i in 0..HIDDEN {
            let x = (acc[i] as i32).clamp(0, QA);
            sum += x * weights[i] as i32 * x;
        }
        sum
    }
}

/// `out = src + Σadd - Σsub`, and over the result the same sum as `activate`
/// with `weights`: one pass over the accumulator instead of two. The integers
/// are those of `update` followed by `activate`, so the bench count is the
/// same.
#[cfg(not(sparse_net))]
#[inline(always)]
fn update_and_activate<const A: usize, const S: usize>(
    out: &mut [i16; HIDDEN],
    src: &[i16; HIDDEN],
    add: [&[i16; HIDDEN]; A],
    sub: [&[i16; HIDDEN]; S],
    weights: &[i16],
) -> i32 {
    debug_assert!(weights.len() == HIDDEN);
    const { assert!(HIDDEN % 16 == 0) };
    #[cfg(target_feature = "avx2")]
    unsafe {
        use core::arch::x86_64::*;
        avx2::output_sum(weights.as_ptr(), |i| {
            let mut v = avx2::load(src.as_ptr().add(i));
            for a in add {
                v = _mm256_add_epi16(v, avx2::load(a.as_ptr().add(i)));
            }
            for s in sub {
                v = _mm256_sub_epi16(v, avx2::load(s.as_ptr().add(i)));
            }
            _mm256_storeu_si256(out.as_mut_ptr().add(i).cast(), v);
            v
        })
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        use core::arch::aarch64::*;
        let zero = vdupq_n_s16(0);
        let qa = vdupq_n_s16(QA as i16);
        let (mut s0, mut s1, mut s2, mut s3) = (vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0), vdupq_n_s32(0));
        let mut i = 0;
        while i < HIDDEN {
            let mut v0 = vld1q_s16(src.as_ptr().add(i));
            let mut v1 = vld1q_s16(src.as_ptr().add(i + 8));
            for a in add {
                v0 = vaddq_s16(v0, vld1q_s16(a.as_ptr().add(i)));
                v1 = vaddq_s16(v1, vld1q_s16(a.as_ptr().add(i + 8)));
            }
            for s in sub {
                v0 = vsubq_s16(v0, vld1q_s16(s.as_ptr().add(i)));
                v1 = vsubq_s16(v1, vld1q_s16(s.as_ptr().add(i + 8)));
            }
            vst1q_s16(out.as_mut_ptr().add(i), v0);
            vst1q_s16(out.as_mut_ptr().add(i + 8), v1);
            let x0 = vminq_s16(vmaxq_s16(v0, zero), qa);
            let x1 = vminq_s16(vmaxq_s16(v1, zero), qa);
            let y0 = vmulq_s16(x0, vld1q_s16(weights.as_ptr().add(i)));
            let y1 = vmulq_s16(x1, vld1q_s16(weights.as_ptr().add(i + 8)));
            s0 = vmlal_s16(s0, vget_low_s16(y0), vget_low_s16(x0));
            s1 = vmlal_high_s16(s1, y0, x0);
            s2 = vmlal_s16(s2, vget_low_s16(y1), vget_low_s16(x1));
            s3 = vmlal_high_s16(s3, y1, x1);
            i += 16;
        }
        vaddvq_s32(vaddq_s32(vaddq_s32(s0, s1), vaddq_s32(s2, s3)))
    }
    #[cfg(not(any(target_feature = "avx2", target_arch = "aarch64")))]
    {
        let mut sum = 0i32;
        for i in 0..HIDDEN {
            let mut v = src[i];
            for a in add {
                v += a[i];
            }
            for s in sub {
                v -= s[i];
            }
            out[i] = v;
            let x = (v as i32).clamp(0, QA);
            sum += x * weights[i] as i32 * x;
        }
        sum
    }
}

impl Accumulators {
    pub fn new() -> Accumulators {
        Accumulators {
            memory: Memory::new(),
            part: 0,
            cache_net: std::ptr::null(),
            #[cfg(threats)]
            second: None,
            #[cfg(not(threats))]
            maps: Maps::read(&[0; HEADER]),
        }
    }

    /// The next network may lie where the last one did: do not take it for
    /// the one the cache was filled from.
    pub fn forget_network(&mut self) {
        self.cache_net = std::ptr::null();
        #[cfg(threats)]
        {
            self.second = None;
        }
    }

    /// Start a search: compute both views of the root position.
    pub fn reset(&mut self, net: &Network, pos: &Position) {
        // `sparse::listed` makes pointers to its rows from numbers.
        #[cfg(all(threats, target_feature = "avx2"))]
        let _ = std::ptr::from_ref(net).expose_provenance();
        if !std::ptr::eq(self.cache_net, net) {
            for (cache, part) in self.memory.cache.chunks_exact_mut(4 * INPUT_BUCKETS).zip(&net.parts) {
                cache.fill(Cached::empty(part.ft_bias));
            }
            self.cache_net = net;
            #[cfg(not(threats))]
            {
                self.maps = net.parts[0].maps;
            }
        }
        let part = Network::part_of(pos);
        let cache = &mut self.memory.cache[part * 4 * INPUT_BUCKETS..];
        let e = &mut self.memory.stack[0];
        for persp in [WHITE, BLACK] {
            refresh(&net.parts[part], cache, &mut e.vals[2 * part + persp], pos, persp);
        }
        e.computed = [false; 2 * PARTS];
        e.computed[2 * part..2 * part + 2].fill(true);
        e.refresh = [false; 2];
        e.hand = false;
        #[cfg(threats)]
        {
            e.th.reset(pos);
            self.reset_second(pos, part);
        }
    }

    /// Record how `mv`, played in `prev`, changes the features. `ply` is the
    /// ply of the position after the move.
    #[inline]
    pub fn push(&mut self, ply: usize, prev: &Position, mv: Move) {
        let e = &mut self.memory.stack[ply];
        e.computed = [false; 2 * PARTS];
        e.refresh = [false; 2];
        e.hand = false;
        let us = prev.stm;
        let (from, to) = (mv.from(), mv.to());
        let piece = prev.piece_on(from);
        e.sub[0] = (piece as u8, from as u8);
        e.n_sub = 1;
        let placed = if mv.is_promo() { make_piece(us, mv.promo_type()) } else { piece as u8 };
        e.add[0] = (placed, to as u8);
        e.n_add = 1;
        if mv.is_en_passant() {
            e.sub[1] = (make_piece(us ^ 1, PAWN), (to ^ 8) as u8);
            e.n_sub = 2;
        } else if mv.is_capture() {
            e.sub[1] = (prev.piece_on(to) as u8, to as u8);
            e.n_sub = 2;
        } else if mv.is_castle() {
            let (rook_from, rook_to) = prev.castling_rook(mv);
            let rook = make_piece(us, ROOK);
            e.sub[1] = (rook, rook_from as u8);
            e.add[1] = (rook, rook_to as u8);
            e.n_sub = 2;
            e.n_add = 2;
        }
        #[cfg(not(threats))]
        if type_of(piece) == KING {
            e.refresh[us] = view(&self.maps, us, from) != view(&self.maps, us, to);
        }
        #[cfg(threats)]
        self.push_threats(ply, prev, mv);
    }

    /// A null move changes no features.
    #[inline]
    pub fn push_null(&mut self, ply: usize) {
        let e = &mut self.memory.stack[ply];
        e.computed = [false; 2 * PARTS];
        e.refresh = [false; 2];
        e.hand = false;
        e.n_add = 0;
        e.n_sub = 0;
        #[cfg(threats)]
        self.push_null_threats(ply);
    }

    #[cfg(not(threats))]
    fn update(&mut self, net: &Part, ply: usize, persp: usize, v: View) {
        let (before, after) = self.memory.stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize));
        let out = &mut e.vals[persp];
        match (e.n_add, e.n_sub) {
            (1, 1) => add_sub(out, src, w(e.add[0]), w(e.sub[0])),
            (1, 2) => add_sub2(out, src, w(e.add[0]), w(e.sub[0]), w(e.sub[1])),
            (2, 2) => add2_sub2(out, src, w(e.add[0]), w(e.add[1]), w(e.sub[0]), w(e.sub[1])),
            _ => *out = *src,
        }
        e.computed[persp] = true;
    }

    /// The last step of `update`, fused with the output layer's sum over the
    /// result for `weights`.
    #[cfg(not(sparse_net))]
    fn update_activate(&mut self, net: &Part, ply: usize, persp: usize, v: View, weights: &[i16]) -> i32 {
        let (before, after) = self.memory.stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize));
        let out = &mut e.vals[persp];
        let sum = match (e.n_add, e.n_sub) {
            (1, 1) => update_and_activate(out, src, [w(e.add[0])], [w(e.sub[0])], weights),
            (1, 2) => update_and_activate(out, src, [w(e.add[0])], [w(e.sub[0]), w(e.sub[1])], weights),
            (2, 2) => update_and_activate(out, src, [w(e.add[0]), w(e.add[1])], [w(e.sub[0]), w(e.sub[1])], weights),
            _ => update_and_activate::<0, 0>(out, src, [], [], weights),
        };
        e.computed[persp] = true;
        sum
    }

    /// The last step of `update`, fused with the pairwise products of the
    /// result, which go to `l1` from `base` on (format 3).
    #[cfg(all(sparse_net, not(threats)))]
    fn update_transform(&mut self, net: &Part, ply: usize, persp: usize, v: View, l1: &mut sparse::Input, base: usize) {
        let (before, after) = self.memory.stack.split_at_mut(ply);
        let (src, e) = (&before[ply - 1].vals[persp], &mut after[0]);
        let w = |(piece, sq): (u8, u8)| row(net, feature(persp, v, piece as usize, sq as usize));
        let out = &mut e.vals[persp];
        match (e.n_add, e.n_sub) {
            (1, 1) => sparse::update_transform(out, src, [w(e.add[0])], [w(e.sub[0])], l1, base),
            (1, 2) => sparse::update_transform(out, src, [w(e.add[0])], [w(e.sub[0]), w(e.sub[1])], l1, base),
            (2, 2) => sparse::update_transform(out, src, [w(e.add[0]), w(e.add[1])], [w(e.sub[0]), w(e.sub[1])], l1, base),
            _ => sparse::update_transform::<0, 0>(out, src, [], [], l1, base),
        }
        e.computed[persp] = true;
    }

    /// Score of `pos`, which is the position at `ply`, for the side to move
    /// (format 3).
    #[cfg(all(sparse_net, not(threats)))]
    pub fn evaluate(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        let net = &net.parts[0];
        let bucket = net.maps.head(pos);
        let mut l1 = sparse::Input::new();
        for persp in [WHITE, BLACK] {
            // The side to move's products come first.
            let base = if persp == pos.stm { 0 } else { HIDDEN / 2 };
            if self.memory.stack[ply].computed[persp] {
                sparse::transform(&self.memory.stack[ply].vals[persp], &mut l1, base);
                continue;
            }
            let mut j = ply;
            let incremental = loop {
                if self.memory.stack[j].refresh[persp] {
                    break false;
                }
                j -= 1;
                if self.memory.stack[j].computed[persp] {
                    break true;
                }
            };
            if incremental {
                let v = view(&net.maps, persp, pos.king_sq(persp));
                for i in j + 1..ply {
                    self.update(net, i, persp, v);
                }
                self.update_transform(net, ply, persp, v, &mut l1, base);
            } else {
                let e = &mut self.memory.stack[ply];
                refresh(net, &mut self.memory.cache, &mut e.vals[persp], pos, persp);
                e.computed[persp] = true;
                sparse::transform(&e.vals[persp], &mut l1, base);
            }
        }
        let cp = sparse::output(&net.heads[bucket], &l1) * net.out_scale / (sparse::UNIT << 10);
        // Never a score the search could mistake for a forced mate.
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }

    /// Score of `pos`, which is the position at `ply`, for the side to move.
    #[cfg(not(sparse_net))]
    pub fn evaluate(&mut self, net: &Network, pos: &Position, ply: usize) -> i32 {
        let net = &net.parts[0];
        let bucket = net.maps.head(pos);
        let weights = &net.out_weights[bucket];
        let mut sum = 0;
        for persp in [WHITE, BLACK] {
            // The side to move's view meets the first half of the output weights.
            let half = if persp == pos.stm { &weights[..HIDDEN] } else { &weights[HIDDEN..] };
            if self.memory.stack[ply].computed[persp] {
                sum += activate(&self.memory.stack[ply].vals[persp], half);
                continue;
            }
            // Walk back to the nearest computed ancestor; a refresh on the
            // way means updating step by step is not possible.
            let mut j = ply;
            let incremental = loop {
                if self.memory.stack[j].refresh[persp] {
                    break false;
                }
                j -= 1;
                if self.memory.stack[j].computed[persp] {
                    break true;
                }
            };
            if incremental {
                let v = view(&net.maps, persp, pos.king_sq(persp));
                for i in j + 1..ply {
                    self.update(net, i, persp, v);
                }
                sum += self.update_activate(net, ply, persp, v, half);
            } else {
                let e = &mut self.memory.stack[ply];
                refresh(net, &mut self.memory.cache, &mut e.vals[persp], pos, persp);
                e.computed[persp] = true;
                sum += activate(&e.vals[persp], half);
            }
        }
        let cp = net.unscale.divide((sum / QA + net.out_bias[bucket]) as i64 * SCALE);
        // Never a score the search could mistake for a forced mate.
        cp.clamp(-(MATE_IN_MAX as i64 - 1), MATE_IN_MAX as i64 - 1) as i32
    }
}

/// Evaluate a position on its own, without any search state.
pub fn evaluate_fresh(net: &Network, pos: &Position) -> i32 {
    let mut acc = Accumulators::new();
    acc.reset(net, pos);
    acc.evaluate(net, pos, 0)
}

/// A network of small random weights, for testing the bookkeeping.
#[cfg(all(test, not(sparse_net)))]
pub fn random_network(mut seed: u64) -> Box<Network> {
    let mut bytes = vec![0u8; HEADER + BODY];
    bytes[0..4].copy_from_slice(MAGIC);
    for (i, word) in [VERSION, HIDDEN as u32, INPUT_BUCKETS as u32, OUTPUT_BUCKETS as u32].iter().enumerate() {
        bytes[4 + 4 * i..8 + 4 * i].copy_from_slice(&word.to_le_bytes());
    }
    bytes[52..56].copy_from_slice(&64u32.to_le_bytes());
    // Output weights are kept small enough for any hidden size to pass the
    // overflow checks in `parse`.
    let inputs = INPUT_BUCKETS * 768 * HIDDEN + HIDDEN;
    let outputs = inputs..inputs + OUTPUT_BUCKETS * 2 * HIDDEN;
    let small = (16_000 / HIDDEN as u64).clamp(1, 63);
    for (i, pair) in bytes[HEADER..].chunks_exact_mut(2).enumerate() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let reach = if outputs.contains(&i) { small } else { 63 };
        pair.copy_from_slice(&((seed % (2 * reach + 1)) as i16 - reach as i16).to_le_bytes());
    }
    let bytes = with_random_maps(bytes, seed, Some(0));
    let mut net = Box::<Network>::new_uninit();
    // SAFETY: `write` fills it or fails.
    unsafe {
        write(&bytes, net.as_mut_ptr()).unwrap();
        net.assume_init()
    }
}

#[cfg(all(test, sparse_net))]
pub use sparse::random_network;

/// The file `net` of one network, given maps that follow no order at all: king
/// buckets in its header and a table behind it. It answers for the boards of
/// that `part` of the build, or for all.
#[cfg(test)]
fn with_random_maps(mut net: Vec<u8>, mut seed: u64, part: Option<usize>) -> Vec<u8> {
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed >> 20) % n as u64) as u8
    };
    net[20..52].iter_mut().for_each(|b| *b = below(INPUT_BUCKETS));
    net[57] |= (answers::HAS_TABLE >> 8) as u8;
    let mut table = [0; answers::TABLE];
    table[..4].copy_from_slice(&[2, 1, 2, 32]);
    if let Some(part) = part {
        let own = ANSWERS.map(|row| (2..33).filter(|&men| row[men] as usize == part).collect::<Vec<_>>());
        let men = own.iter().find(|men| !men.is_empty()).unwrap();
        let kinds = answers::KINDS.iter().position(|kinds| *kinds == own.each_ref().map(|men| !men.is_empty())).unwrap();
        table[1..5].copy_from_slice(&[PARTS as u8, men[0] as u8, men[men.len() - 1] as u8, kinds as u8]);
    }
    table[8..41].iter_mut().for_each(|b| *b = below(OUTPUT_BUCKETS.min(16)) | below(OUTPUT_BUCKETS.min(16)) << 4);
    net.splice(HEADER..HEADER, table);
    net
}

#[cfg(test)]
mod maps_tests {
    use super::*;

    /// A file without a table asks the layers it always asked; one with a table
    /// asks those that stand there, by men and by queens; and a bucket or
    /// layers that the network does not have are refused.
    #[test]
    fn a_network_says_which_of_its_weights_answer() {
        crate::attacks::init();
        let mut own = with_random_maps(vec![0; HEADER], 0xD4A3, None);
        let (new, (king, table)) = (Maps::read(&own), own.split_at(HEADER));
        let mut old = [0; HEADER];
        old[20..52].copy_from_slice(&king[20..52]);
        let old = Maps::read(&old);
        let mut board = crate::slow::Board { rights: 0, ..crate::slow::Board::of(&Position::startpos()) };
        let mut queens = 0;
        loop {
            let pos = board.position();
            let men = pos.occ().count_ones() as usize;
            queens += (pos.pieces[QUEEN] != 0) as usize;
            assert_eq!(old.head(&pos), ((men - 2) / 4).min(OUTPUT_BUCKETS - 1), "{men} men");
            let both = table[8 + men] as usize;
            assert_eq!(new.head(&pos), if pos.pieces[QUEEN] != 0 { both >> 4 } else { both & 15 }, "{men} men");
            // The queens go last but for the kings, then again without them.
            let man = |queen: bool| board.at.iter().position(|&p| p != NO_PIECE && p as usize % 6 != KING && (p as usize % 6 == QUEEN) == queen);
            match man(false).or(man(true)) {
                Some(sq) => board.at[sq] = NO_PIECE,
                None => break,
            }
        }
        assert_eq!(queens, 30);
        for sq in 0..64 {
            let mirrored = if sq & 7 > 3 { sq ^ 7 } else { sq };
            assert_eq!(view(&new, WHITE, sq).bucket, king[20 + (mirrored >> 3) * 4 + (mirrored & 7)] as usize);
            assert!(view(&new, WHITE, sq) == view(&old, WHITE, sq) && view(&new, WHITE, sq).bucket == view(&new, BLACK, sq ^ 56).bucket);
        }
        assert!(old.fit() && new.fit());
        for (at, missing) in [(20, INPUT_BUCKETS as u8), (HEADER + 40, OUTPUT_BUCKETS as u8), (HEADER + 8, (OUTPUT_BUCKETS as u8) << 4)] {
            let good = std::mem::replace(&mut own[at], missing);
            assert!(!Maps::read(&own).fit(), "byte {at}");
            own[at] = good;
        }
    }
}

#[cfg(all(test, not(sparse_net)))]
mod activate_tests {
    use super::*;

    /// Every vector version of the output layer gives the integer of the
    /// plain formula, for any accumulator and any weights a network may have.
    #[test]
    fn activate_matches_formula() {
        #[repr(align(64))]
        struct Aligned([i16; HIDDEN]);
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let edges = [i16::MIN, -1, 0, 1, 127, 254, 255, 256, i16::MAX];
        let mut acc = Aligned([0; HIDDEN]);
        let mut weights = vec![0i16; HIDDEN];
        for round in 0..300 {
            for i in 0..HIDDEN {
                let r = next();
                acc.0[i] = if r % 4 == 0 { edges[(r >> 8) as usize % edges.len()] } else { ((r >> 16) % 400) as i16 - 100 };
                weights[i] = match r % 64 {
                    0 => 127,
                    1 => -127,
                    _ => ((r >> 32) % 129) as i16 - 64,
                };
            }
            let expected: i64 = (0..HIDDEN)
                .map(|i| {
                    let x = (acc.0[i] as i64).clamp(0, QA as i64);
                    x * x * weights[i] as i64
                })
                .sum();
            assert_eq!(activate(&acc.0, &weights) as i64, expected, "round {round}");
        }
    }

    /// The fused update gives the accumulator of the plain update and the
    /// output sum of `activate` over it, for every move shape.
    #[test]
    fn update_and_activate_matches_update_then_activate() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut row = || -> Box<[i16; HIDDEN]> {
            let mut r = Box::new([0i16; HIDDEN]);
            r.iter_mut().for_each(|x| *x = (next() % 401) as i16 - 200);
            r
        };
        let (src, a1, a2, s1, s2) = (row(), row(), row(), row(), row());
        let weights: Vec<i16> = row().iter().map(|w| w % 128).collect();
        let check = |out: &[i16; HIDDEN], sum: i32, adds: &[&[i16; HIDDEN]], subs: &[&[i16; HIDDEN]]| {
            let mut plain = *src;
            for i in 0..HIDDEN {
                plain[i] += adds.iter().map(|a| a[i]).sum::<i16>() - subs.iter().map(|s| s[i]).sum::<i16>();
            }
            assert!(out == &plain);
            assert_eq!(sum, activate(&plain, &weights));
        };
        let mut out = [0i16; HIDDEN];
        let sum = update_and_activate(&mut out, &src, [&*a1], [&*s1], &weights);
        check(&out, sum, &[&*a1], &[&*s1]);
        let sum = update_and_activate(&mut out, &src, [&*a1], [&*s1, &*s2], &weights);
        check(&out, sum, &[&*a1], &[&*s1, &*s2]);
        let sum = update_and_activate(&mut out, &src, [&*a1, &*a2], [&*s1, &*s2], &weights);
        check(&out, sum, &[&*a1, &*a2], &[&*s1, &*s2]);
        let sum = update_and_activate::<0, 0>(&mut out, &src, [], [], &weights);
        check(&out, sum, &[], &[]);
    }
}

#[cfg(all(test, not(sparse_net)))]
mod divisor_tests {
    use super::Divisor;

    #[test]
    fn divisor_matches_division() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for qb in (1..=1024u64).chain([1 << 18].map(|d| d / 255)) {
            let d = 255 * qb;
            let divisor = Divisor::new(d);
            let edge = (1i64 << 46) - 1;
            for n in [0, 1, -1, d as i64, -(d as i64), d as i64 - 1, d as i64 + 1, edge, -edge] {
                assert_eq!(divisor.divide(n), n / d as i64, "{n} / {d}");
            }
            for _ in 0..200 {
                let n = (next() >> 18) as i64 - (1 << 45);
                assert_eq!(divisor.divide(n), n / d as i64, "{n} / {d}");
                let small = (next() % (4 * d)) as i64 - 2 * d as i64;
                assert_eq!(divisor.divide(small), small / d as i64, "{small} / {d}");
            }
        }
    }
}

#[cfg(test)]
mod nearby_tests {
    use super::*;

    /// A copy holds the same weights in another place, stays while the network
    /// does, and is replaced with it.
    #[test]
    fn a_copy_follows_its_network() {
        let bytes = |net: &Network| unsafe {
            std::slice::from_raw_parts(std::ptr::from_ref(net).cast::<u8>(), std::mem::size_of::<Network>())
        };
        let nets = [1, 2].map(|seed| &*Box::leak(random_network(seed)));
        assert!(bytes(nets[0]) != bytes(nets[1]));
        let mut near = Nearby::default();
        for net in nets {
            let own = near.of(net);
            assert!(!std::ptr::eq(own, net) && bytes(own) == bytes(net));
            assert!(std::ptr::eq(near.of(net), own));
        }
        near.forget();
        assert!(near.0.is_none());
    }

    /// A single network takes the place of all in a build whose file holds
    /// several; borders that are not the build's are refused.
    #[cfg(sparse_net)]
    #[test]
    fn one_network_answers_for_all() {
        let one = sparse::random_file(3, None);
        let mut net = Box::<Network>::new_uninit();
        // SAFETY: `write` fills it or fails.
        let net = unsafe {
            write(&one, net.as_mut_ptr()).unwrap();
            net.assume_init()
        };
        let bytes = |part: &Part| unsafe { std::slice::from_raw_parts(std::ptr::from_ref(part).cast::<u8>(), std::mem::size_of::<Part>()) };
        assert!(net.parts.iter().all(|part| bytes(part) == bytes(&net.parts[0])));
        let refused = |file: &[u8]| {
            let mut net = Box::<Network>::new_uninit();
            unsafe { write(file, net.as_mut_ptr()) }.is_err()
        };
        let mut two = [&one[..], &one[..]].concat();
        assert!(refused(&two) && refused(&[]) && refused(&one[..one.len() - 1]));
        two[58..60].copy_from_slice(&(7u16 | 9 << 5).to_le_bytes());
        assert!(refused(&two));
    }
}

#[cfg(all(test, threats))]
mod lean_tests {
    use super::*;

    /// The lean form of a file that has all rows and tables.
    fn lean(file: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for net in answers::networks(file).unwrap().0 {
            let (start, heavy, king) = (out.len(), answers::heavy(net), net[20..52].try_into().unwrap());
            let (front, body) = net.split_at(answers::front(net));
            let (pieces, body) = body.split_at(PIECE_ROWS * HIDDEN);
            let (layers, body) = body.split_at(BODY - PIECE_ROWS * HIDDEN);
            let (threats, pairs) = body.split_at(THREAT_BYTES);
            out.extend_from_slice(front);
            for (row, _) in pieces.chunks_exact(HIDDEN).zip(0..).filter(|(_, i)| piece_asked(king, heavy, *i)) {
                out.extend_from_slice(row);
            }
            out.extend_from_slice(layers);
            for (row, _) in threats.chunks_exact(THREAT_HIDDEN).zip(crate::threats::asked(heavy)).filter(|(_, asked)| *asked) {
                out.extend_from_slice(row);
            }
            out.extend_from_slice(pairs);
            out[start + 57] |= (answers::IS_LEAN >> 8) as u8;
            let length = (out.len() - start) as u32;
            out[start + answers::LENGTH..][..4].copy_from_slice(&length.to_le_bytes());
        }
        out
    }

    fn made(file: &[u8]) -> Result<Box<Network>, String> {
        let mut net = Box::<Network>::new_uninit();
        // SAFETY: `write` fills it or fails.
        unsafe { write(file, net.as_mut_ptr()).map(|_| net.assume_init()) }
    }

    /// Without the rows that no board can ask, a file says what it says with
    /// them, on the boards of random games, move by move as in a search and anew.
    /// In the full file those rows are random numbers like all others.
    #[test]
    fn a_lean_file_answers_like_the_full_one() {
        crate::attacks::init();
        let mut seed = 0x1EA4u64;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 20) as usize % n
        };
        let mut checked = [0; PARTS];
        for net in 0..3 {
            let full: Vec<u8> = (0..PARTS).flat_map(|i| sparse::random_file(0x7E57 + 16 * net + i as u64, Some(i))).collect();
            let small = lean(&full);
            assert_eq!(full.len() - small.len(), (0..PARTS).map(|i| left_out(heavy_of(i))).sum());
            let nets = [made(&full).unwrap(), made(&small).unwrap()];
            let mut accs = [Accumulators::new(), Accumulators::new()];
            for game in 0..300 {
                let starts = crate::threats::tests::STARTS;
                let mut pos = Position::from_fen(starts[game % starts.len()]).unwrap();
                (0..2).for_each(|i| accs[i].reset(&nets[i], &pos));
                for ply in 1..=110 {
                    let legal = pos.legal_moves();
                    if legal.len == 0 {
                        break;
                    }
                    let mv = legal.get(next(legal.len));
                    (0..2).for_each(|i| accs[i].push(ply, &pos, mv));
                    pos.make(mv);
                    if next(3) == 0 {
                        let [a, b] = [0, 1].map(|i| accs[i].evaluate(&nets[i], &pos, ply));
                        assert!(a == b && b == evaluate_fresh(&nets[1], &pos), "{}", pos.fen());
                        checked[Network::part_of(&pos)] += 1;
                    }
                }
            }
            // Cut off, too long, another length in the table, the form without its rows gone.
            assert!(made(&small[..small.len() - 1]).is_err() && made(&[&small[..], &[0]].concat()).is_err());
            let mut bad = small.clone();
            bad[answers::LENGTH] ^= 1;
            assert!(made(&bad).is_err());
            let mut bad = full.clone();
            bad[57] |= (answers::IS_LEAN >> 8) as u8;
            assert!(made(&bad).is_err());
        }
        eprintln!("{checked:?} boards for each network");
        assert!(checked.iter().all(|&n| n > 200), "{checked:?}");
    }

    /// How many rows the rule leaves: counted as by hand, and the same number
    /// wherever it is asked.
    #[test]
    fn rows_that_a_board_can_ask() {
        crate::attacks::init();
        for (queens, rooks, threats) in [(true, true, Some(50_416)), (false, true, Some(24_208)), (false, false, None), (true, false, None)] {
            let heavy = Heavy { queens, rooks };
            let asked = crate::threats::asked(heavy).into_iter().filter(|&asked| asked).count();
            assert_eq!(asked, crate::threats::count_asked(heavy));
            assert!(threats.is_none_or(|n| n == asked), "{asked}");
            let king: [u8; 32] = std::array::from_fn(|i| (i % INPUT_BUCKETS) as u8);
            let pieces = (0..PIECE_ROWS).filter(|&row| piece_asked(&king, heavy, row)).count();
            assert_eq!(left_out(heavy), (PIECE_ROWS - pieces) * HIDDEN + (crate::threats::FEATURES - asked) * THREAT_HIDDEN);
        }
    }
}

#[cfg(all(test, pawn_pairs, not(target_feature = "avx2")))]
mod read_tests {
    use super::*;

    /// A program without the network in it reads what `load` would, and takes
    /// no other file than its own: every header and table is compared, not the
    /// first header alone.
    #[test]
    fn every_front_of_the_file_is_compared() {
        crate::attacks::init();
        let mut file = std::fs::read(env!("MORUMORI_BUNDLED_NET")).unwrap();
        let mut net = Box::<Network>::new_uninit();
        // SAFETY: plain arrays of numbers; zeros are valid.
        let mut net = unsafe {
            net.as_mut_ptr().write_bytes(0, 1);
            net.assume_init()
        };
        assert_eq!(read_to(&file[..], &mut net), Ok(()));
        {
            let mut loaded = Box::<Network>::new_uninit();
            // SAFETY: `write` fills it or fails.
            let loaded = unsafe {
                write(&file, loaded.as_mut_ptr()).unwrap();
                loaded.assume_init()
            };
            for (a, b) in net.parts.iter().zip(&loaded.parts) {
                assert!(a.ft_weights == b.ft_weights && a.ft_bias == b.ft_bias && a.threat_weights == b.threat_weights && a.pair_weights == b.pair_weights);
                assert!((a.out_scale, a.maps.king, a.maps.head, a.castles) == (b.out_scale, b.maps.king, b.maps.head, b.castles));
            }
            for fen in crate::threats::tests::STARTS {
                let pos = Position::from_fen(fen).unwrap();
                assert_eq!(evaluate_fresh(&net, &pos), evaluate_fresh(&loaded, &pos), "{fen}");
            }
        }
        for part in 0..PARTS {
            let at: usize = answers::networks(&file).unwrap().0[..part].iter().map(|net| net.len()).sum();
            // Scale and king buckets; in a table men, heavy pieces and output layers.
            let front = answers::front(&file[at..]);
            for byte in [52, 20, 51, 66, 68, 104].into_iter().filter(|&b| b < front) {
                file[at + byte] ^= 1;
                assert!(read_to(&file[..], &mut net).is_err(), "byte {byte} of network {part}");
                file[at + byte] ^= 1;
            }
        }
    }

    /// Hands out at most `most` bytes at a time, as a console's system may.
    struct Pieces<'a>(&'a [u8], usize);

    impl std::io::Read for Pieces<'_> {
        fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
            let n = to.len().min(self.1);
            self.0.read(&mut to[..n])
        }
    }

    /// The file has to have its length, whether the system hands it out whole or
    /// in pieces: nothing may be missing and nothing may follow, however much.
    #[test]
    fn a_file_of_another_length_is_refused() {
        let file = std::fs::read(env!("MORUMORI_BUNDLED_NET")).unwrap();
        // SAFETY: plain arrays of numbers; zeros are valid.
        let mut net = unsafe { Box::<Network>::new_zeroed().assume_init() };
        let mut read = |bytes: &[u8]| {
            let whole = read_to(bytes, &mut net);
            let pieces = read_to(Pieces(bytes, 4093), &mut net);
            assert_eq!(whole.is_ok(), pieces.is_ok());
            whole.is_ok()
        };
        assert!(read(&file));
        // Up to a second file behind the first, by way of the lengths of the
        // headers and of the reader's buffer, in zeros and in more of the same.
        let (one, buffer) = (file.len() / PARTS, 1 << 16);
        let mut longer = file.repeat(2);
        for zeros in [false, true] {
            if zeros {
                longer[file.len()..].fill(0);
            }
            for more in [1, 2, 3, 4, 63, 64, 65, 127, 128, 129, 4093, buffer - 1, buffer, buffer + 1, 2 * buffer, one - 1, one, one + 1, file.len()] {
                assert!(!read(&longer[..file.len() + more]), "{more} bytes more");
            }
        }
        let mut ends = vec![0, 1, 63, 64, 65, 127, 128, 129, one, file.len() - buffer, file.len() - 128, file.len() - 2, file.len() - 1];
        let mut at = 0;
        for net in answers::networks(&file).unwrap().0 {
            ends.extend([at, at + 64, at + 128, at + net.len() / 2, at + net.len() - 1]);
            at += net.len();
        }
        for end in ends {
            assert!(!read(&file[..end]), "only {end} bytes");
        }
    }
}
