//! The castling rights of files of games that do not hold them.
//!
//!   MoruMori-1 rights IN.bin [OUT.bin] [threads T]
//!
//! `datagen` writes the rights of every record into bits 4 to 7 of byte 27
//! (layout above `datagen::pack`) since 2026-12-25, generation v032. Older files
//! have 0 there whatever the rights were. This plays every game again as
//! `relabel` does (`Line`), without searching, and writes OUT: the records of IN in
//! the same order, only those four bits set anew. So `IN.moves` goes with OUT too.
//! Without OUT nothing is written, and the last line says in how many records
//! IN holds other bits than those found: 0 or next to it for a file of today.
//!
//! What the records cannot tell:
//! - The first record of a game comes after some random plies. In a file that
//!   holds rights its bits are believed. In one that holds none, king and rook
//!   at home are taken to have their right, though they may have left and come
//!   back: so it was in 1.4% of the games of v033, and 1.5% of the rows that
//!   get a right there get one too many.
//! - A record that no moves lead to from the ones before, and those that follow
//!   from it, get 0 and are counted, unless the king or the rooks have left
//!   home for good: 15 to 65 in a million, most of them beside a check that
//!   the opening ended with.
//! - Two ways can lead to one position beside a game, and the king that left
//!   and came back on one of them stayed at home on the other. The shorter one
//!   is taken: three in a million differ from what `datagen` wrote.
//! - The Chess960 starts of `dfrc N` before v032 were played without castling, and
//!   where king and rook happened to stand at home this gives them a right.
//!
//! Only for files of games, as `datagen` writes them. Shuffled files
//! (train/shuffle.py) have lost their games, and there bit 4 means something
//! else: such a file is refused.
//!
//! Each thread reads, plays and writes its own piece of the file, cut where a
//! game begins, so that memory stays small however long the file is, and the
//! output does not depend on the number of threads.

use crate::datagen::{RECORD_SIZE, SIBLING_STEPS, is_beside, is_leaf_start};
use crate::position::Position;
use crate::relabel::{Line, ply, record_position};
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Bits 0 to 3 of byte 27: all but the rights.
const REST: u8 = 15;
/// Records of a file that a thread takes at a time, and how many more it
/// reads at first to see the last of its games to the end.
const PIECE: u64 = 1 << 16;
const BEYOND: u64 = 1 << 12;

#[derive(Default, Debug, PartialEq)]
struct Count {
    records: u64,
    games: u64,
    /// Records with a right.
    some: u64,
    /// Records whose rights stay unknown: written as 0.
    unknown: u64,
    /// Records that held other bits than those found, unknown ones left out.
    other: u64,
}

/// Writes the rights into the records of one game. `told`: the file holds
/// rights, so that 0 in the first record says that there are none.
fn set_rights(game: &mut [u8], told: bool, count: &mut Count) {
    let held: Vec<u8> = game.chunks_exact(RECORD_SIZE).map(|r| r[27] >> 4).collect();
    count.games += 1;
    if told && held[0] == 0 {
        // A side position can hang on a check before the first record.
        let first = ply(game) as usize;
        for (r, held) in game.chunks_exact_mut(RECORD_SIZE).zip(held) {
            r[27] &= REST;
            let unknown = is_beside(r) && (ply(r) as usize) < first + SIBLING_STEPS && record_position(r, 15).castling != 0;
            count.records += 1;
            count.unknown += unknown as u64;
            count.other += (held != 0 && !unknown) as u64;
        }
        return;
    }
    // Only what the first record holds is believed.
    for r in game.chunks_exact_mut(RECORD_SIZE).skip(1) {
        r[27] &= REST;
    }
    // Rights do not come back: once none is left, the rest of the game needs no
    // moves. The positions beside it start up to SIBLING_STEPS plies before.
    let gone = |line: &[(u16, Position)]| line.iter().rev().nth(SIBLING_STEPS - 2).is_some_and(|(_, p)| p.castling == 0);
    let line = Line::until(game, gone);
    let none_from = line.positions.iter().find(|(_, p)| p.castling == 0).map_or(usize::MAX, |&(at, _)| at as usize);
    let sure = line.breaks.get(1).copied().unwrap_or(usize::MAX);
    let find = |ply: usize| line.positions.binary_search_by_key(&ply, |&(p, _)| p as usize);

    let mut path = Vec::new();
    for (r, held) in game.chunks_exact_mut(RECORD_SIZE).zip(held) {
        let at = ply(r) as usize;
        // The rights, and whether moves lead there from the first record.
        let (rights, known) = if !is_beside(r) {
            if at >= none_from {
                (0, true)
            } else {
                let i = find(at).expect("every record of the game is in its line");
                (line.positions[i].1.castling, i < sure)
            }
        } else if at >= none_from.saturating_add(SIBLING_STEPS) {
            (0, true)
        } else {
            let from = (1..=SIBLING_STEPS).find_map(|steps| {
                let i = find(at.checked_sub(steps)?).ok()?;
                line.lead(i, r, steps, true, &mut path).map(|_| i)
            });
            match from {
                Some(i) => (path.last().unwrap().castling, i < sure),
                None => {
                    // It left the game up to SIBLING_STEPS plies before, perhaps
                    // at a check before the first record.
                    let before = line.positions.partition_point(|&(p, _)| p as usize + SIBLING_STEPS <= at);
                    let most = before.checked_sub(1).map_or(15, |b| line.positions[b].1.castling);
                    (record_position(r, most).castling, false)
                }
            }
        };
        let unknown = !known && rights != 0;
        let rights = if unknown { 0 } else { rights };
        r[27] = r[27] & REST | rights << 4;
        count.records += 1;
        count.some += (rights != 0) as u64;
        count.unknown += unknown as u64;
        count.other += (rights != held && !unknown) as u64;
    }
}

/// Whether a game begins at record `i` of `data`, not its first: see `relabel::games`.
fn begins(data: &[u8], i: usize) -> bool {
    let (a, b) = data[(i - 1) * RECORD_SIZE..(i + 1) * RECORD_SIZE].split_at(RECORD_SIZE);
    is_leaf_start(b) || !is_beside(b) && (is_beside(a) || ply(b) <= ply(a))
}

/// The games of `input` that begin in records `first..last`: the number of the
/// first record of them, and all their records.
fn read_games(input: &mut File, first: u64, last: u64, total: u64, beyond: u64) -> Result<(u64, Vec<u8>)> {
    let size = RECORD_SIZE as u64;
    // One record more in front, to see whether a game begins at `first`.
    let base = first.saturating_sub(1);
    let begin = |data: &[u8], from: u64| {
        let n = (data.len() / RECORD_SIZE) as u64;
        (from..base + n).find(|&i| i == 0 || begins(data, (i - base) as usize))
    };
    input.seek(SeekFrom::Start(base * size))?;
    let mut data = Vec::new();
    let mut to = (last + beyond).min(total);
    let mut end = None;
    while end.is_none() {
        let have = data.len();
        data.resize(((to - base) * size) as usize, 0);
        input.read_exact(&mut data[have..])?;
        end = if last >= total { Some(total) } else { begin(&data, last) };
        if to == total {
            end = end.or(Some(total));
        }
        to = (to + beyond).min(total);
    }
    let Some(start) = begin(&data, first).filter(|&s| s < last) else { return Ok((first, Vec::new())) };
    data.truncate(((end.unwrap() - base) * size) as usize);
    data.drain(..((start - base) * size) as usize);
    Ok((start, data))
}

/// Goes through `input` and writes `output`, if there is one, of the same length.
fn convert(input: &str, output: Option<&str>, threads: usize, piece: u64, beyond: u64) -> Result<Count> {
    let total = std::fs::metadata(input)?.len() / RECORD_SIZE as u64;
    if let Some(output) = output {
        File::create(output)?.set_len(total * RECORD_SIZE as u64)?;
    }
    let told = {
        let mut head = vec![0; piece.min(total) as usize * RECORD_SIZE];
        File::open(input)?.read_exact(&mut head)?;
        head.chunks_exact(RECORD_SIZE).any(|r| r[27] & !REST != 0)
    };
    let next = AtomicU64::new(0);
    let work = || -> Result<Count> {
        let mut input = File::open(input)?;
        let mut output = output.map(|o| File::options().write(true).open(o)).transpose()?;
        let mut count = Count::default();
        loop {
            let first = next.fetch_add(piece, Relaxed);
            if first >= total {
                return Ok(count);
            }
            let (at, mut data) = read_games(&mut input, first, (first + piece).min(total), total, beyond)?;
            let starts = if data.is_empty() { Vec::new() } else { crate::relabel::games(&data) };
            for w in starts.windows(2) {
                set_rights(&mut data[w[0] * RECORD_SIZE..w[1] * RECORD_SIZE], told, &mut count);
            }
            if let Some(output) = &mut output {
                output.seek(SeekFrom::Start(at * RECORD_SIZE as u64))?;
                output.write_all(&data)?;
            }
        }
    };
    let mut sum = Count::default();
    std::thread::scope(|scope| -> Result<()> {
        let hands: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        for hand in hands {
            let c = hand.join().map_err(|_| Error::other("a thread gave up"))??;
            sum.records += c.records;
            sum.games += c.games;
            sum.some += c.some;
            sum.unknown += c.unknown;
            sum.other += c.other;
        }
        Ok(())
    })?;
    if sum.records != total {
        return Err(Error::new(ErrorKind::InvalidData, format!("{} of {total} records done", sum.records)));
    }
    Ok(sum)
}

pub fn run(args: &[String]) {
    let fail = |text: String| -> ! {
        eprintln!("rights: {text}");
        std::process::exit(1);
    };
    let (mut names, mut threads) = (Vec::new(), std::thread::available_parallelism().map_or(1, |n| n.get()));
    let mut i = 0;
    while i < args.len() {
        if args[i] == "threads" {
            match args.get(i + 1).and_then(|v| v.parse::<usize>().ok()) {
                Some(v) => threads = v.max(1),
                None => fail("threads needs a number".to_string()),
            }
            i += 2;
        } else {
            names.push(args[i].as_str());
            i += 1;
        }
    }
    let (input, output) = match names[..] {
        [input] => (input, None),
        [input, output] => (input, Some(output)),
        _ => {
            eprintln!(
                "usage: MoruMori-1 rights IN.bin [OUT.bin] [threads T]\n\
                 \x20      OUT: the games of IN with the castling rights in bits 4 to 7 of byte 27;\n\
                 \x20      without it, only compare them with the bits IN holds (see src/rights.rs)"
            );
            std::process::exit(2);
        }
    };
    if output.is_some_and(|o| std::path::Path::new(o).exists()) {
        fail(format!("{} is there already", output.unwrap()));
    }
    // Under another name until it is whole.
    let part = output.map(|o| format!("{o}.part"));
    let start = std::time::Instant::now();
    let done = convert(input, part.as_deref(), threads, PIECE, BEYOND);
    let give_up = |text: String| -> ! {
        if let Some(part) = &part {
            let _ = std::fs::remove_file(part);
        }
        fail(text)
    };
    let count = match done {
        Ok(count) => count,
        Err(e) => give_up(format!("{input}: {e}")),
    };
    if count.unknown * 100 > count.records {
        give_up(format!(
            "{} of {} records of {input} do not follow from the ones before: not a file of games, or a shuffled one",
            count.unknown, count.records
        ));
    }
    if let (Some(part), Some(output)) = (&part, output) {
        if let Err(e) = std::fs::rename(part, output) {
            give_up(format!("{output}: {e}"));
        }
    }
    let secs = start.elapsed().as_secs_f64();
    println!(
        "rights: {} records of {} games, {} with a right, {} not reached and left at 0, {} held other bits, {secs:.1} s, {:.0} records/s, {threads} threads{}",
        count.records,
        count.games,
        count.some,
        count.unknown,
        count.other,
        count.records as f64 / secs,
        output.map_or(String::new(), |o| format!(", wrote {o}"))
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datagen::tests::{file_of_games, leaf_games};

    fn whole(data: &mut [u8], told: bool) -> Count {
        let mut count = Count::default();
        for w in crate::relabel::games(data).windows(2) {
            set_rights(&mut data[w[0] * RECORD_SIZE..w[1] * RECORD_SIZE], told, &mut count);
        }
        count
    }

    /// The bits `datagen` writes are those found by playing its games again, also
    /// beside a game and in games from a leaf; and a file without them gets
    /// them back.
    #[test]
    fn the_rights_of_new_games_are_found_again() {
        for (new, leaves) in [(file_of_games(), false), (leaf_games(), true)] {
            let mut again = new.clone();
            let count = whole(&mut again, true);
            let (n, right) = (new.len() / RECORD_SIZE, new.chunks_exact(RECORD_SIZE).filter(|r| r[27] >> 4 != 0));
            assert!(right.clone().filter(|r| is_beside(r)).count() > 50 && right.count() > 200);
            assert!(new.chunks_exact(RECORD_SIZE).any(is_leaf_start) == leaves);
            assert_eq!((count.records, count.other), (n as u64, 0));
            assert!(count.unknown < 5, "{count:?}");
            if !leaves {
                let mut old = new.clone();
                old.chunks_exact_mut(RECORD_SIZE).for_each(|r| r[27] &= REST);
                let count = whole(&mut old, false);
                let wrong = old.chunks_exact(RECORD_SIZE).zip(new.chunks_exact(RECORD_SIZE)).filter(|(a, b)| a != b).count();
                assert!(wrong as u64 <= count.unknown, "{wrong} wrong, {count:?}");
            }
        }
    }

    /// Through files, in pieces of any size and with any number of threads,
    /// the same comes out as from the whole at once.
    #[test]
    fn pieces_and_threads_change_nothing() {
        let name = |what: &str| std::env::temp_dir().join(format!("morumori-rights-{}-{what}", std::process::id()));
        let (input, output) = (name("in"), name("out"));
        let mut data = file_of_games();
        data.chunks_exact_mut(RECORD_SIZE).for_each(|r| r[27] &= REST);
        std::fs::write(&input, &data).unwrap();
        let count = whole(&mut data, false);
        for (threads, piece, beyond) in [(1, PIECE, BEYOND), (3, 100, 7), (2, 1, 1), (4, 333, 1000)] {
            let found = convert(input.to_str().unwrap(), Some(output.to_str().unwrap()), threads, piece, beyond).unwrap();
            assert_eq!(found, count);
            assert!(std::fs::read(&output).unwrap() == data, "{threads} threads, pieces of {piece}");
        }
        std::fs::remove_file(&input).unwrap();
        std::fs::remove_file(&output).unwrap();
    }

    /// Records that nothing leads to stay at 0 and are counted, with those
    /// that follow from them; not where no right can be left.
    #[test]
    fn what_is_not_reached_stays_empty() {
        let new = file_of_games();
        let w = crate::relabel::games(&new);
        let game = w.windows(2).map(|w| &new[w[0] * RECORD_SIZE..w[1] * RECORD_SIZE]).find(|g| {
            g.chunks_exact(RECORD_SIZE).filter(|r| !is_beside(r)).nth(12).is_some_and(|r| r[27] >> 4 != 0)
        });
        // Ten records of the game are lost.
        let mut game = [&game.unwrap()[..RECORD_SIZE], &game.unwrap()[11 * RECORD_SIZE..]].concat();
        let held: Vec<u8> = game.chunks_exact(RECORD_SIZE).map(|r| r[27] >> 4).collect();
        let mut count = Count::default();
        set_rights(&mut game, true, &mut count);
        let found: Vec<u8> = game.chunks_exact(RECORD_SIZE).map(|r| r[27] >> 4).collect();
        assert!(held[0] == found[0] && held[1] != 0 && found[1] == 0 && count.unknown > 1);
        assert!(found.iter().zip(&held).all(|(f, h)| f == h || *f == 0));
        assert!(count.unknown >= found.iter().zip(&held).filter(|(f, h)| f != h).count() as u64);
    }
}
