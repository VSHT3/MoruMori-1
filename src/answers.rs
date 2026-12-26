//! Which network of a file answers for a board, and with which of its output
//! layers (docs/netformat.md, "Who answers"). `build.rs` asks the file it
//! bundles and `nnue.rs` the file it loads, both through this one reading.

/// Bytes of a network's header.
pub const HEADER: usize = 64;
/// Bit 12 of header word 13: a table of `TABLE` bytes stands behind the header.
pub const HAS_TABLE: u32 = 1 << 12;
pub const TABLE: usize = 64;
/// The most networks in one file.
const MOST: usize = 8;

/// A number for each count of men, 0 to 32: on a board without a queen, and on
/// one with at least one, no matter whose.
pub type ByBoard = [[u8; 33]; 2];
/// A network for each count of men on each `kind` of board.
pub type Who = [[u8; 33]; 3];
/// The same for a tree whose root is a board like any other, and for one whose
/// root is a board of a network that only the root may call.
pub type ByRoot = [Who; 2];

/// Boards by their heavy pieces, no matter whose: neither queen nor rook, a
/// rook but no queen, a queen.
#[inline(always)]
pub const fn kind(queen: bool, rook: bool) -> usize {
    if queen { 2 } else { rook as usize }
}

/// The kinds a network answers for, by byte 4 of its table: all, only with a
/// queen, only without, neither queen nor rook, a rook but no queen.
pub const KINDS: [[bool; 3]; 5] = [[true; 3], [false, false, true], [true, true, false], [true, false, false], [false, true, false]];

/// Word `i` of the header at the front of `net`.
fn word(net: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(net[4 + 4 * i..8 + 4 * i].try_into().unwrap())
}

/// The table of the network at the front of `net`, if it has one: 0 its
/// version, 1 how many networks the file holds, 2 and 3 the least and the most
/// men this one answers for, 4 on which kinds of board (`KINDS`), 5 whether
/// only if the root is such a board too, from 8 on the output layers for each
/// number of men.
fn table(net: &[u8]) -> Option<&[u8]> {
    if word(net, 13) & HAS_TABLE == 0 { None } else { net.get(HEADER..HEADER + TABLE) }
}

/// Bytes in front of the weights of the network at the front of `net`.
pub fn front(net: &[u8]) -> usize {
    if word(net, 13) & HAS_TABLE == 0 { HEADER } else { HEADER + TABLE }
}

/// How many networks a file holds and which of them each board asks. Every
/// board has exactly one, or the file is refused, and may have one more that
/// only the root calls.
pub fn networks(file: &[u8]) -> Result<(usize, ByRoot), String> {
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
        return Ok((more + 1, [answers; 2]));
    }
    let parts = table(file).map_or(0, |t| t[1] as usize);
    if !(1..=MOST).contains(&parts) || file.len() % parts != 0 {
        return Err(format!("the file's table speaks of {parts} networks, which cannot be"));
    }
    const NONE: u8 = u8::MAX;
    answers = [[NONE; 33]; 3];
    let mut called = answers;
    for (i, net) in file.chunks_exact(file.len() / parts).enumerate() {
        let table = (net.len() >= HEADER).then(|| table(net)).flatten().ok_or(format!("network {} of the file has no table, the first has one", i + 1))?;
        let (least, most, kinds) = (table[2] as usize, table[3] as usize, KINDS.get(table[4] as usize));
        let known = matches!(table[0], 1 | 2) && table[1] as usize == parts && least >= 2 && least <= most && most <= 32 && kinds.is_some() && table[5] < 2;
        if !known || word(net, 13) >> 16 != 0 || table[6..8].iter().chain(&table[41..]).any(|&b| b != 0) {
            return Err(format!("the table of network {} of the file cannot be read: {:?}", i + 1, &table[..8]));
        }
        let answers = if table[5] == 1 { &mut called } else { &mut answers };
        for (row, _) in answers.iter_mut().zip(kinds.unwrap()).filter(|(_, answers)| **answers) {
            for part in &mut row[least..=most] {
                if std::mem::replace(part, i as u8) != NONE {
                    return Err("two networks of the file answer for the same board".into());
                }
            }
        }
    }
    for (row, called) in answers.iter_mut().zip(&mut called) {
        if row[2..].contains(&NONE) {
            return Err("for some boards no network of the file answers".into());
        }
        // (No board has fewer men than the kings.)
        row.copy_within(2..4, 0);
        row[1] = row[0];
        for (called, &usual) in called.iter_mut().zip(&*row).filter(|(called, _)| **called == NONE) {
            *called = usual;
        }
    }
    Ok((parts, [answers, called]))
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
        // Without a network that only the root calls both tables are the same.
        let networks = |file: &[u8]| {
            networks(file).map(|(parts, [who, called])| {
                assert_eq!(who, called);
                (parts, who)
            })
        };
        // By queens below 22 men, in any order.
        let (parts, who) = networks(&file(&[[22, 32, 0], [2, 21, 1], [2, 21, 2]])).unwrap();
        assert_eq!(parts, 3);
        for men in 2..33 {
            assert_eq!(who.map(|row| row[men]), if men < 22 { [2, 2, 1] } else { [0; 3] });
        }
        // By rooks too where there is no queen, up to another number of men.
        let (parts, who) = networks(&file(&[[2, 21, 1], [2, 15, 3], [2, 15, 4], [16, 21, 2], [22, 32, 0]])).unwrap();
        assert_eq!(parts, 5);
        for men in 2..33 {
            let expected = [(2, [1, 2, 0]), (16, [3, 3, 0]), (22, [4; 3])].iter().rfind(|(least, _)| men >= *least).unwrap().1;
            assert_eq!(who.map(|row| row[men]), expected);
        }
        assert_eq!(networks(&file(&[[2, 32, 0]])).unwrap(), (1, [[0; 33]; 3]));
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
        // A fourth network that only the root calls, up to 17 men and without
        // queen and rook; the third answers there for everybody else.
        let mut bytes = file(&[[2, 21, 1], [22, 32, 0], [2, 21, 2], [2, 17, 3]]);
        bytes[3 * 128 + 69] = 1;
        let (parts, [who, called]) = super::networks(&bytes).unwrap();
        assert_eq!(parts, 4);
        for men in 2..33 {
            let usual = if men < 22 { [2, 2, 0] } else { [1; 3] };
            assert_eq!(who.map(|row| row[men]), usual);
            assert_eq!(called.map(|row| row[men]), if men < 18 { [3, 2, 0] } else { usual });
        }
        bytes[3 * 128 + 69] = 0;
        assert!(networks(&bytes).is_err(), "a fourth network that always answers");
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

    /// The older form: least men of the networks after the first in word 13.
    #[test]
    fn borders_in_the_header_still_count() {
        let mut bytes = vec![0; 4 * HEADER];
        assert_eq!(networks(&bytes).unwrap(), (1, [[0; 33]; 3]));
        bytes[56..60].copy_from_slice(&(14u32 << 16 | 22 << 21).to_le_bytes());
        assert!(networks(&bytes).is_err(), "four networks' bytes, three networks");
        let (parts, who) = networks(&bytes[..3 * HEADER]).unwrap();
        assert_eq!(parts, 3);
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
