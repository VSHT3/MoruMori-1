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

    // (hidden, input buckets, output buckets, king bucket per queenside square)
    let mut shape = (256usize, 1usize, 8usize, [0u8; 32]);
    // Version 3 adds hidden layers after the accumulators: (L1, L2, pairwise).
    // A version 2 network has none (L1 = 0).
    let mut head = (0usize, 0usize, false);
    if path.exists() {
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() >= 64 && &bytes[0..4] == b"MGNA", "{} is not a network file", path.display());
        let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize;
        let version = word(0);
        assert!(version == 2 || version == 3, "{} has format version {version}, this source reads 2 and 3", path.display());
        shape = (word(1), word(2), word(3), bytes[20..52].try_into().unwrap());
        let (hidden, inputs, outputs, king) = shape;
        assert!(hidden >= 16 && hidden % 16 == 0 && hidden <= 4096, "hidden size {hidden} must be a multiple of 16");
        assert!((1..=32).contains(&inputs) && (1..=64).contains(&outputs), "unreasonable bucket counts");
        assert!(king.iter().all(|&b| (b as usize) < inputs), "king bucket map names a missing bucket");
        if version == 3 {
            head = (word(13) & 0xFFFF, word(13) >> 16, word(14) & 1 == 1);
            let (l1, l2, _) = head;
            assert!(hidden % 64 == 0, "a network with hidden layers needs a hidden size that is a multiple of 64");
            assert!(l1 >= 8 && l1 % 8 == 0 && l1 <= 64, "first hidden layer of {l1} must be a multiple of 8 up to 64");
            assert!(l2 >= 8 && l2 % 8 == 0 && l2 <= 64, "second hidden layer of {l2} must be a multiple of 8 up to 64");
        }
        println!("cargo::rustc-cfg=embedded_net");
        println!("cargo::rustc-env=MORUMORI_BUNDLED_NET={}", path.display());
    }

    let (hidden, inputs, outputs, king) = shape;
    let (l1, l2, pairwise) = head;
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
         /// Size of the first hidden layer after the accumulators; 0 for a\n\
         /// network whose accumulators feed the output directly.\n\
         pub const L1: usize = {l1};\n\
         /// Size of the second hidden layer.\n\
         pub const L2: usize = {l2};\n\
         /// Whether the two halves of each accumulator are multiplied together\n\
         /// (else each value is squared) on the way into the first layer.\n\
         pub const PAIRWISE: bool = {pairwise};\n"
    );
    std::fs::write(out, text).unwrap();
}
