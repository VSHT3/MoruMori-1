//! Which network of a file answers for a board, and with which of its output
//! layers (docs/netformat.md, "Who answers"). `build.rs` asks the file it
//! bundles and `nnue.rs` the file it loads, both through this one reading.

/// Bytes of a network's header.
pub const HEADER: usize = 64;
/// Bit 12 of header word 13: a table of `TABLE` bytes stands behind the header.
pub const HAS_TABLE: u32 = 1 << 12;
pub const TABLE: usize = 64;
/// Bit 13, only together with bit 12: the lean form. The rows of weights that no
/// board can ask of a network are not in the file (`Heavy`, `nnue::piece_asked`,
/// `threats::asked`), and bytes 44 to 47 of its table say how long it is.
pub const IS_LEAN: u32 = 1 << 13;
pub(crate) const LENGTH: usize = HEADER + 44;
/// The most networks in one file.
const MOST: usize = 8;

/// A number for each count of men, 0 to 32: on a board without a queen, and on
/// one with at least one, no matter whose.
pub type ByBoard = [[u8; 33]; 2];
/// A network for each count of men on each `kind` of board.
pub type Who = [[u8; 33]; 3];

/// Boards by their heavy pieces, no matter whose: neither queen nor rook, a
/// rook but no queen, a queen.
#[inline(always)]
pub const fn kind(queen: bool, rook: bool) -> usize {
    if queen { 2 } else { rook as usize }
}

/// The kinds a network answers for, by byte 4 of its table: all, only with a
/// queen, only without, neither queen nor rook, a rook but no queen.
pub const KINDS: [[bool; 3]; 5] = [[true; 3], [false, false, true], [true, true, false], [true, false, false], [false, true, false]];

/// Which heavy pieces may stand on the boards that a network is asked about.
/// (Without threat rows there is no lean form, and nobody asks.)
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Heavy {
    pub queens: bool,
    pub rooks: bool,
}

#[allow(dead_code)]
impl Heavy {
    /// By the kinds of board, in the order of `kind`.
    pub const fn of(kinds: [bool; 3]) -> Heavy {
        Heavy { queens: kinds[2], rooks: kinds[1] || kinds[2] }
    }
}

/// Those of the network at the front of `net`, by its table.
#[allow(dead_code)]
pub fn heavy(net: &[u8]) -> Heavy {
    Heavy::of(table(net).map_or([true; 3], |t| KINDS[t[4] as usize]))
}

/// The four bytes of `net` from `at` on.
const fn number(net: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([net[at], net[at + 1], net[at + 2], net[at + 3]])
}

/// Word `i` of the header at the front of `net`.
const fn word(net: &[u8], i: usize) -> u32 {
    number(net, 4 + 4 * i)
}

pub const fn is_lean(net: &[u8]) -> bool {
    word(net, 13) & IS_LEAN != 0
}

/// Bytes of the network that begins with `net`, if its table says so: always in
/// the lean form, and where networks with rows for the material (`material.rs`) stand
/// beside others. Else the file is as long as all its networks, which have one size.
pub const fn length(net: &[u8]) -> Option<usize> {
    if word(net, 13) & HAS_TABLE == 0 || net.len() < HEADER + TABLE {
        return None;
    }
    match number(net, LENGTH) as usize {
        0 if !is_lean(net) => None,
        length => Some(length),
    }
}

/// The table of the network at the front of `net`, if it has one: 0 its
/// version, 1 how many networks the file holds, 2 and 3 the least and the most
/// men this one answers for, 4 on which kinds of board (`KINDS`), from 8 on the output layers for each number of men.
fn table(net: &[u8]) -> Option<&[u8]> {
    if word(net, 13) & HAS_TABLE == 0 { None } else { net.get(HEADER..HEADER + TABLE) }
}

/// Bytes in front of the weights of the network at the front of `net`.
pub fn front(net: &[u8]) -> usize {
    if word(net, 13) & HAS_TABLE == 0 { HEADER } else { HEADER + TABLE }
}

/// The networks of a file, and which of them each board asks. Every board has
/// exactly one, or the file is refused.
pub fn networks(file: &[u8]) -> Result<(Vec<&[u8]>, Who), String> {
    if file.len() < HEADER {
        return Err("a network file without a header".into());
    }
    let mut answers = [[0; 33]; 3];
    if word(file, 13) & HAS_TABLE == 0 {
        // Without tables: bits 16 to 30 of word 13 are the least men of the
        // second network, the third and the fourth.
        let borders = [16, 21, 26].map(|at| word(file, 13) >> at & 31);
        let more = borders.iter().take_while(|&&men| men > 0).count();
        let (used, rest) = borders.split_at(more);
        let size = file.len() / (more + 1);
        let whole = file.len() % (more + 1) == 0 && size >= HEADER;
        if word(file, 13) >> 31 != 0
            || is_lean(file)
            || rest.iter().any(|&men| men > 0)
            || !used.is_sorted_by(|a, b| a < b)
            || !whole
            || file.chunks_exact(size).skip(1).any(|net| word(net, 13) >> 16 != 0 || word(net, 13) & HAS_TABLE != 0)
        {
            return Err(format!("the file promises networks with borders at {borders:?} men, which are not there"));
        }
        for row in &mut answers {
            for (men, part) in row.iter_mut().enumerate() {
                *part = used.iter().filter(|&&least| men as u32 >= least).count() as u8;
            }
        }
        return Ok((file.chunks_exact(size).collect(), answers));
    }
    let parts = table(file).map_or(0, |t| t[1] as usize);
    if !(1..=MOST).contains(&parts) || (length(file).is_none() && file.len() % parts != 0) {
        return Err(format!("the file's table speaks of {parts} networks, which cannot be"));
    }
    let (mut nets, mut rest) = (Vec::with_capacity(parts), file);
    for i in 0..parts {
        let front = rest.len() >= HEADER + TABLE && is_lean(rest) == is_lean(file);
        let size = if front { length(rest).unwrap_or(file.len() / parts) } else { 0 };
        let Some((net, behind)) = rest.split_at_checked(size).filter(|(net, _)| net.len() >= HEADER + TABLE) else {
            return Err(format!("network {} of the file is cut off, or not of one form with the first", i + 1));
        };
        nets.push(net);
        rest = behind;
    }
    if !rest.is_empty() {
        return Err(format!("{} bytes behind the last network of the file", rest.len()));
    }
    const NONE: u8 = u8::MAX;
    answers = [[NONE; 33]; 3];
    for (i, net) in nets.iter().enumerate() {
        let table = table(net).ok_or(format!("network {} of the file has no table, the first has one", i + 1))?;
        let (least, most, kinds) = (table[2] as usize, table[3] as usize, KINDS.get(table[4] as usize));
        let known = matches!(table[0], 1 | 2) && table[1] as usize == parts && least >= 2 && least <= most && most <= 32 && kinds.is_some();
        if !known || word(net, 13) >> 16 != 0 || table[5..8].iter().chain(&table[41..44]).chain(&table[48..]).any(|&b| b != 0) {
            return Err(format!("the table of network {} of the file cannot be read: {:?}", i + 1, &table[..8]));
        }
        for (row, _) in answers.iter_mut().zip(kinds.unwrap()).filter(|(_, answers)| **answers) {
            for part in &mut row[least..=most] {
                if std::mem::replace(part, i as u8) != NONE {
                    return Err("two networks of the file answer for the same board".into());
                }
            }
        }
    }
    for row in &mut answers {
        if row[2..].contains(&NONE) {
            return Err("for some boards no network of the file answers".into());
        }
        // (No board has fewer men than the kings.)
        row.copy_within(2..4, 0);
        row[1] = row[0];
    }
    Ok((nets, answers))
}

/// The output layers that the network at the front of `net` asks for each
/// board. Without a table four numbers of men share one of the `layers`.
pub fn heads(net: &[u8], layers: usize) -> ByBoard {
    let table = table(net);
    std::array::from_fn(|queen| {
        std::array::from_fn(|men| match table {
            None => (men.saturating_sub(2) / 4).min(layers - 1) as u8,
            // Version 1 has a number for both kinds of board, version 2 the one
            // without a queen in the low four bits and with one in the high.
            Some(t) if t[0] == 1 => t[8 + men],
            Some(t) => t[8 + men] >> (4 * queen) & 15,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Networks of nothing but a header and a table: least men, most men, kinds of board.
    fn file(nets: &[[u8; 3]]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for &[least, most, kinds] in nets {
            let mut net = [0; HEADER + TABLE];
            net[56..60].copy_from_slice(&HAS_TABLE.to_le_bytes());
            net[64..69].copy_from_slice(&[1, nets.len() as u8, least, most, kinds]);
            for men in 0..33 {
                net[72 + men] = (men / 5) as u8;
            }
            bytes.extend_from_slice(&net);
        }
        bytes
    }

    #[test]
    fn every_board_has_one_network() {
        // By queens below 22 men, in any order.
        let bytes = file(&[[22, 32, 0], [2, 21, 1], [2, 21, 2]]);
        let (parts, who) = networks(&bytes).unwrap();
        assert_eq!(parts.len(), 3);
        for men in 2..33 {
            assert_eq!(who.map(|row| row[men]), if men < 22 { [2, 2, 1] } else { [0; 3] });
        }
        // By rooks too where there is no queen, up to another number of men.
        let bytes = file(&[[2, 21, 1], [2, 15, 3], [2, 15, 4], [16, 21, 2], [22, 32, 0]]);
        let (parts, who) = networks(&bytes).unwrap();
        assert_eq!(parts.len(), 5);
        for men in 2..33 {
            let expected = [(2, [1, 2, 0]), (16, [3, 3, 0]), (22, [4; 3])].iter().rfind(|(least, _)| men >= *least).unwrap().1;
            assert_eq!(who.map(|row| row[men]), expected);
        }
        let one = file(&[[2, 32, 0]]);
        assert_eq!(networks(&one).unwrap(), (vec![&one[..]], [[0; 33]; 3]));
        // Two for a board, none for a board, more men than there are, no such kind.
        for bad in [
            &[[2, 22, 0], [22, 32, 0]][..],
            &[[2, 20, 0], [22, 32, 0]],
            &[[2, 21, 1], [22, 32, 0]],
            &[[2, 32, 1], [2, 32, 3]],
            &[[2, 32, 1], [2, 32, 4]],
            &[[2, 32, 1], [2, 32, 2], [2, 32, 3]],
            &[[2, 32, 5]],
            &[[2, 33, 0]],
            &[[1, 32, 0]],
        ] {
            assert!(networks(&file(bad)).is_err(), "{bad:?}");
        }
        // Each byte that has to be what it is: version, count, zeros, borders.
        for (at, value) in [(64, 0), (64, 3), (65, 1), (65, 3), (69, 1), (105, 1), (127, 1), (58, 22)] {
            for net in 0..2 {
                let mut bytes = file(&[[2, 21, 0], [22, 32, 0]]);
                bytes[128 * net + at] = value;
                assert!(networks(&bytes).is_err(), "byte {at} of network {net}: {value}");
            }
        }
        assert!(networks(&file(&[[2, 32, 0]])[..100]).is_err());
        let mut bytes = file(&[[2, 21, 0], [22, 32, 0]]);
        bytes[128 + 57] = 0;
        assert!(networks(&bytes).is_err(), "a second network without a table");
    }

    /// In the lean form every network has a length of its own, which its table
    /// says; in the full form it may. All have the form or none, and no byte is left over.
    #[test]
    fn networks_of_different_lengths() {
        let lean = |lengths: &[usize]| {
            let mut bytes = Vec::new();
            for (net, &length) in file(&[[2, 21, 1], [2, 21, 2], [22, 32, 0]]).chunks_exact_mut(HEADER + TABLE).zip(lengths) {
                net[57] |= (IS_LEAN >> 8) as u8;
                net[LENGTH..LENGTH + 4].copy_from_slice(&(length as u32).to_le_bytes());
                bytes.extend_from_slice(net);
                bytes.resize(bytes.len() + length.saturating_sub(HEADER + TABLE), 7);
            }
            bytes
        };
        let mut bytes = lean(&[200, 129, 300]);
        let (nets, _) = networks(&bytes).unwrap();
        assert_eq!(nets.iter().map(|net| net.len()).collect::<Vec<_>>(), [200, 129, 300]);
        assert_eq!([0, 1, 2].map(|i| heavy(nets[i])), [true, false, true].map(|queens| Heavy { queens, rooks: true }));
        assert_eq!(Heavy::of(KINDS[3]), Heavy { queens: false, rooks: false });
        assert!(networks(&bytes[..628]).is_err() && networks(&bytes[..200]).is_err());
        assert!(networks(&lean(&[200, 127, 300])).is_err() && networks(&lean(&[200, 130])).is_err());
        bytes.push(0);
        assert!(networks(&bytes).is_err(), "a byte behind the last");
        bytes.pop();
        // Another form than the others, the form without a table, wrong lengths.
        for (at, value) in [(57, 0x10), (57, 0x20), (200 + 57, 0x10), (LENGTH, 201), (LENGTH + 3, 255)] {
            let mut bytes = bytes.clone();
            bytes[at] = value;
            assert!(networks(&bytes).is_err(), "byte {at}: {value}");
        }
        let mut full = bytes.clone();
        for at in [0, 200, 329] {
            full[at + 57] = (HAS_TABLE >> 8) as u8;
        }
        assert_eq!(networks(&full).unwrap().0.iter().map(|net| net.len()).collect::<Vec<_>>(), [200, 129, 300]);
        full[200 + LENGTH] = 0;
        assert!(networks(&full).is_err(), "a network that does not say its length beside others that do");
    }

    /// The older form: least men of the networks after the first in word 13.
    #[test]
    fn borders_in_the_header_still_count() {
        let mut bytes = vec![0; 4 * HEADER];
        assert_eq!(networks(&bytes).unwrap(), (vec![&bytes[..]], [[0; 33]; 3]));
        bytes[56..60].copy_from_slice(&(14u32 << 16 | 22 << 21).to_le_bytes());
        assert!(networks(&bytes).is_err(), "four networks' bytes, three networks");
        let (parts, who) = networks(&bytes[..3 * HEADER]).unwrap();
        assert_eq!(parts.len(), 3);
        for men in 0..33 {
            assert_eq!(who.map(|row| row[men]), [(men >= 14) as u8 + (men >= 22) as u8; 3]);
        }
        bytes[56..60].copy_from_slice(&(22u32 << 16 | 14 << 21).to_le_bytes());
        assert!(networks(&bytes[..3 * HEADER]).is_err());
    }

    #[test]
    fn the_output_layers_of_a_board() {
        let old = heads(&[0; HEADER], 8);
        let mut net = file(&[[2, 32, 0]]);
        let one = heads(&net, 8);
        net[64] = 2;
        net[72..105].iter_mut().enumerate().for_each(|(men, b)| *b |= (men as u8 % 8) << 4);
        let two = heads(&net, 8);
        for men in 0..33 {
            assert_eq!([old[0][men], old[1][men]], [(men.max(2) as u8 - 2) / 4; 2]);
            assert_eq!([one[0][men], one[1][men]], [men as u8 / 5; 2]);
            assert_eq!([two[0][men], two[1][men]], [men as u8 / 5, men as u8 % 8]);
        }
    }
}
