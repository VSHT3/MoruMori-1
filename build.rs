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
    println!("cargo::rustc-check-cfg=cfg(sparse_net)");
    println!("cargo::rustc-check-cfg=cfg(threats)");

    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let chosen = std::env::var("MORUMORI_BUNDLE").ok().filter(|s| !s.is_empty());
    let path = root.join(chosen.as_deref().unwrap_or(DEFAULT));
    if chosen.is_some() {
        println!("cargo::rerun-if-changed={}", path.display());
        assert!(path.exists(), "MORUMORI_BUNDLE names {}, which does not exist", path.display());
    }

    // (hidden, input buckets, output buckets, king bucket per queenside square)
    let mut shape = (256usize, 1usize, 8usize, [0u8; 32]);
    // File format: 2 is the single output layer, 3 the sparse multi-layer
    // network (src/nnue_sparse.rs). The bundled file decides which one this
    // binary is built for.
    let mut version = 2;
    // Threat inputs (docs/threats-v2.md): header word 13 of a format 3 file
    // says whether its threat rows follow; such a network, or --features
    // threats (speed tests with made-up rows), builds the threat engine.
    let mut threat_set = 0;
    if path.exists() {
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() >= 64 && &bytes[0..4] == b"MGNA", "{} is not a network file", path.display());
        let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize;
        version = word(0);
        assert!(version == 2 || version == 3, "{} has format version {version}, this source reads versions 2 and 3", path.display());
        shape = (word(1), word(2), word(3), bytes[20..52].try_into().unwrap());
        threat_set = word(13);
        assert!(threat_set == 0 || (version == 3 && threat_set == 2), "{} has threat input set {threat_set}, this source reads set 2 in format 3", path.display());
        let (hidden, inputs, outputs, king) = shape;
        assert!(hidden >= 16 && hidden % 16 == 0 && hidden <= 4096, "hidden size {hidden} must be a multiple of 16");
        assert!(version == 2 || hidden % 64 == 0, "a version 3 network needs a hidden size that is a multiple of 64");
        assert!((1..=32).contains(&inputs) && (1..=64).contains(&outputs), "unreasonable bucket counts");
        assert!(king.iter().all(|&b| (b as usize) < inputs), "king bucket map names a missing bucket");
        println!("cargo::rustc-cfg=embedded_net");
        println!("cargo::rustc-env=MORUMORI_BUNDLED_NET={}", path.display());
    }
    if version == 3 {
        println!("cargo::rustc-cfg=sparse_net");
    }
    if threat_set == 2 || std::env::var_os("CARGO_FEATURE_THREATS").is_some() {
        println!("cargo::rustc-cfg=threats");
    }

    let (hidden, inputs, outputs, king) = shape;
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("arch.rs");
    let text = format!(
        "/// Width of each side's accumulator.\n\
         pub const HIDDEN: usize = {hidden};\n\
         /// Number of king buckets, each with its own set of input weights.\n\
         pub const INPUT_BUCKETS: usize = {inputs};\n\
         /// Number of output layers, chosen between by piece count.\n\
         pub const OUTPUT_BUCKETS: usize = {outputs};\n\
         /// King bucket for each square of the queenside half (a1, b1, c1, d1, a2, ...).\n\
         pub const KING_BUCKETS: [u8; 32] = {king:?};\n"
    );
    std::fs::write(out, text).unwrap();
}
