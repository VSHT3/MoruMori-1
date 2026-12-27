//! Games of the engine against itself at a fixed number of nodes, every side with a set of
//! switches drawn by lot (from DeepSearch's `deep.rs`). Measurement only.
#[cfg(feature = "tune")]
use {crate::{search::Limits, uci::Engine}, std::io::Write};

#[cfg(feature = "tune")]
fn var(n: &str, d: f64) -> f64 {
    std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

#[cfg(feature = "tune")]
pub fn duel(args: &[String]) {
    use crate::position::Position;
    let book: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.to_string()).collect();
    let turns: Vec<(u64, u64)> = args[2].split(',').map(|t| t.split_once(':').unwrap()).map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).collect();
    let (seed, minutes) = (args[3].parse::<u64>().unwrap(), args[4].parse::<f64>().unwrap());
    let started = std::time::Instant::now();
    let mut dice = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut roll = move || {
        dice = dice.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = dice;
        x = (x ^ x >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ x >> 31
    };
    let off = (var("D_OFF", 0.25) * 1000.0) as u64;
    let extra: Vec<String> = std::env::var("D_PARTS").unwrap_or_default().split(';').filter(|x| !x.is_empty()).map(|x| x.to_string()).collect();
    let parts: Vec<Vec<(String, i32)>> = extra.iter().map(|p| p.split(',').map(|w| w.split_once('=').unwrap()).map(|(a, b)| (a.to_string(), b.parse().unwrap())).collect()).collect();
    let default: std::collections::HashMap<&str, i32> = crate::params::LIST.iter().map(|p| (p.name, p.default)).collect();
    let mb = var("D_HASH", 32.0) as usize;
    let mut engines = [Engine::new(mb, 1), Engine::new(mb, 1)];
    let mut out = std::fs::OpenOptions::new().append(true).create(true).open(&args[1]).unwrap();
    for nodes in turns.iter().cycle().flat_map(|&(n, pairs)| (0..pairs).map(move |_| n)) {
        if started.elapsed().as_secs_f64() > minutes * 60.0 {
            break;
        }
        let line = &book[roll() as usize % book.len()];
        let start = line.split(';').next().unwrap().split_whitespace().take(4).collect::<Vec<_>>().join(" ") + " 0 1";
        let mask: [u64; 2] = std::array::from_fn(|_| (0..parts.len()).filter(|&i| roll() % 1000 < off).fold(0, |m, i| m | 1 << i));
        // One part alone: one side has it, the other has not.
        let mask = if parts.len() == 1 { [1, 0] } else { mask };
        for first in 0..2 {
            for e in engines.iter_mut() {
                e.new_game();
                e.set_position(&start, &[]).unwrap();
            }
            let mut pos = Position::from_fen(&start).unwrap();
            let white = pos.stm == crate::types::WHITE;
            let mut past = Vec::new();
            let (mut sure, mut flat, mut depth) = (0i32, 0, [0u64; 2]);
            // The score of side 0, in halves.
            let mut ply = 0;
            let points = loop {
                let side = (ply + first) % 2;
                let legal = pos.legal_moves().len;
                if legal == 0 {
                    break if !pos.in_check() { 1 } else if side == 0 { 0 } else { 2 };
                }
                if pos.halfmove >= 100
                    || pos.is_insufficient_material()
                    || past.iter().rev().take(pos.halfmove as usize).filter(|&&h| h == pos.hash).count() >= 2
                    || ply >= 400
                {
                    break 1;
                }
                for p in crate::params::LIST {
                    p.value.store(p.default, std::sync::atomic::Ordering::Relaxed);
                }
                for (i, p) in parts.iter().enumerate() {
                    if mask[side] >> i & 1 != 0 {
                        for (name, v) in p {
                            assert!(default.contains_key(name.as_str()), "{name}");
                            crate::params::LIST.iter().find(|p| p.name == name).unwrap().value.store(*v, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
                crate::search::init_tables();
                let r = engines[side].go_sync(Limits { nodes: Some(nodes), silent: true, ..Limits::default() });
                depth[side] += r.depth as u64;
                past.push(pos.hash);
                pos.make(r.best);
                engines[0].push_move(r.best);
                engines[1].push_move(r.best);
                ply += 1;
                // Four plies in a row that both call won, or forty that both call level.
                let v = if side == 0 { r.score } else { -r.score };
                sure = if v >= 600 { sure.max(0) + 1 } else if v <= -600 { sure.min(0) - 1 } else { 0 };
                flat = if v.abs() <= 8 && ply > 70 { flat + 1 } else { 0 };
                if sure.abs() >= 5 {
                    break if sure > 0 { 2 } else { 0 };
                }
                if flat >= 16 {
                    break 1;
                }
            };
            let _ = white;
            writeln!(out, "{nodes} {} {} {first} {points} {ply} {} {}", mask[0], mask[1], 2 * depth[0] / ply.max(1) as u64, 2 * depth[1] / ply.max(1) as u64).unwrap();
        }
    }
}
