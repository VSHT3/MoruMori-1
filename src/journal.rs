//! One line per completed game, independent of the number of training records.
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn open(kind: &str) -> Option<File> {
    let path = format!("data/{kind}.csv");
    let result = std::fs::create_dir_all("data").and_then(|_| {
        OpenOptions::new().create(true).append(true).open(&path)
    });
    result.inspect_err(|e| eprintln!("Cannot log games to {path}: {e}")).ok()
}

pub fn record(log: &mut Option<File>, result: u8, positions: usize) {
    let Some(file) = log else { return };
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let line = format!("{time},{},{result},{positions}\n", crate::uci::VERSION);
    if let Err(e) = file.write_all(line.as_bytes()) {
        eprintln!("Game logging stopped: {e}");
        *log = None;
    }
}
