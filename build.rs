// Decides which network file is built into the engine and generates the
// constants describing its shape, so the engine always matches its network.
//
// The network is nets/MoruMori-1.nnue, or the file named by the environment
// variable MORUMORI_BUNDLE (for trying another architecture without touching
// the bundled one):
//
//   MORUMORI_BUNDLE=nets/wide.nnue cargo build --release --target-dir target/wide
//
// With no network file the engine is built for the default shape and plays
// with the hand-written evaluation until one is loaded.
use std::path::PathBuf;

const DEFAULT: &str = "nets/MoruMori-1.nnue";

fn main() {
    println!("cargo::rerun-if-changed={DEFAULT}");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=MORUMORI_BUNDLE");
    println!("cargo::rustc-check-cfg=cfg(embedded_net)");

    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let chosen = std::env::var("MORUMORI_BUNDLE").ok().filter(|s| !s.is_empty());
    let path = root.join(chosen.as_deref().unwrap_or(DEFAULT));
    if chosen.is_some() {
        println!("cargo::rerun-if-changed={}", path.display());
        assert!(path.exists(), "MORUMORI_BUNDLE names {}, which does not exist", path.display());
    }

    // (hidden, input buckets, output buckets, king bucket per queenside square, threat inputs)
    let mut shape = (256usize, 1usize, 8usize, [0u8; 32], 0usize, 0usize);
    if path.exists() {
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() >= 64 && &bytes[0..4] == b"MGNA", "{} is not a network file", path.display());
        let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize;
        assert!(word(0) == 2, "{} has format version {}, this source reads version 2", path.display(), word(0));
        // Header bytes 56-59: the extra input sets, 0 for none (every
        // network before them), 1 for the threat inputs of src/threats.rs,
        // 2 for those without pawns as targets, 3 for piece states, 4 for them with attacks by lesser pieces, 5 for
        // piece states as 8-bit differences from the plain rows (see
        // nnue::STATES).
        assert!(word(13) <= 5, "{} uses input set {}, which this source does not know", path.display(), word(13));
        // Header bytes 60-63: how many accumulator values the threat inputs
        // feed, from the first; 0 for all of them.
        shape = (word(1), word(2), word(3), bytes[20..52].try_into().unwrap(), word(13), word(14));
        let (hidden, inputs, outputs, king, _, width) = shape;
        assert!(width % 16 == 0 && width <= hidden, "threat width {width} must be a multiple of 16 and at most {hidden}");
        assert!(hidden >= 16 && hidden % 16 == 0 && hidden <= 4096, "hidden size {hidden} must be a multiple of 16");
        assert!((1..=32).contains(&inputs) && (1..=64).contains(&outputs), "unreasonable bucket counts");
        assert!(king.iter().all(|&b| (b as usize) < inputs), "king bucket map names a missing bucket");
        println!("cargo::rustc-cfg=embedded_net");
        println!("cargo::rustc-env=MORUMORI_BUNDLED_NET={}", path.display());
    }

    let (hidden, inputs, outputs, king, threats, width) = shape;
    let width = if width == 0 { hidden } else { width };
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("arch.rs");
    let text = format!(
        "/// Width of each side's accumulator.\n\
         pub const HIDDEN: usize = {hidden};\n\
         /// Number of king buckets, each with its own set of input weights.\n\
         pub const INPUT_BUCKETS: usize = {inputs};\n\
         /// Number of output layers, chosen between by piece count.\n\
         pub const OUTPUT_BUCKETS: usize = {outputs};\n\
         /// King bucket for each square of the queenside half (a1, b1, c1, d1, a2, ...).\n\
         pub const KING_BUCKETS: [u8; 32] = {king:?};\n\
         /// Extra input set: 0 none, 1 threat inputs (src/threats.rs), 2 threats without pawn targets,\n\
         /// 3 piece states, 4 piece states with attacks by lesser pieces (src/nnue.rs, STATES).\n\
         pub const THREAT_SET: u32 = {threats};\n\
         pub const THREATS: bool = THREAT_SET == 1 || THREAT_SET == 2;\n\
         /// Input set 5: piece states as 8-bit rows added to the plain ones (src/nnue.rs, STATE_ROWS).\n\
         pub const STATE_ROWS: bool = THREAT_SET == 5;\n\
         /// Inputs per piece and square: 4 with piece states (attacked, defended), 8 with set 4, else 1.\n\
         pub const STATES: usize = if THREAT_SET == 3 {{ 4 }} else if THREAT_SET == 4 {{ 8 }} else {{ 1 }};\n\
         /// Accumulator values the threat inputs feed, from the first.\n\
         pub const THREAT_WIDTH: usize = {width};\n"
    );
    std::fs::write(out, text).unwrap();
}
