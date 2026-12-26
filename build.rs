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
//
// A format 3 file also fixes L1, the width of the layer after the products:
// the high 16 bits of header word 3 (the low ones count the output buckets),
// 0 there meaning 16, as in every file written before the width was read.
//
// Threat networks (docs/threats-v2.md) also fix THREAT_HIDDEN, the width of
// their threat rows (header word 14). A --features threats build for a file
// without threat rows makes rows up, MORUMORI_THREAT_HIDDEN wide (default
// HIDDEN):
//
//   MORUMORI_BUNDLE=nets/plain3.nnue MORUMORI_THREAT_HIDDEN=384 \
//       cargo build --release --features threats --target-dir target/thr384
//
// Pawn pairs (bit 8 of header word 13) build the pawn-pair engine, as does
// --features pawn-pairs, whose rows are made up for a file without them.
// Bits 9-11 of word 13 are their rank distance R (1-5; 0 means 5, any two
// ranks), which fixes PAIR_RANKS; MORUMORI_PAIR_RANKS sets it for made-up
// rows (default 5).
use std::path::PathBuf;

const DEFAULT: &str = "nets/MoruMori-1.nnue";

fn main() {
    println!("cargo::rerun-if-changed={DEFAULT}");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=MORUMORI_BUNDLE");
    println!("cargo::rerun-if-env-changed=MORUMORI_THREAT_HIDDEN");
    println!("cargo::rerun-if-env-changed=MORUMORI_PAIR_RANKS");
    println!("cargo::rustc-check-cfg=cfg(embedded_net)");
    println!("cargo::rustc-check-cfg=cfg(sparse_net)");
    println!("cargo::rustc-check-cfg=cfg(threats)");
    println!("cargo::rustc-check-cfg=cfg(avx512)");
    println!("cargo::rustc-check-cfg=cfg(pawn_pairs)");
    println!("cargo::rustc-check-cfg=cfg(passenger)");
    host_without_threads();
    host_without_system();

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
    // Bit 8 of word 13: pawn-pair rows follow the threat rows.
    let mut pawn_pairs = false;
    // Bits 9-11: their rank distance, 0 for 5 (all).
    let mut pair_ranks = 0;
    // Header word 14: the width K of the threat rows, which reach the first K
    // numbers of each side's accumulator; 0 means all of them (HIDDEN), as in
    // every file written before the word existed.
    let mut threat_hidden = 0;
    let mut l1 = 16;
    let mut borders = Vec::new();
    if path.exists() {
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() >= 64 && &bytes[0..4] == b"MGNA", "{} is not a network file", path.display());
        let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize;
        version = word(0);
        assert!(version == 2 || version == 3, "{} has format version {version}, this source reads versions 2 and 3", path.display());
        shape = (word(1), word(2), word(3) & 0xffff, bytes[20..52].try_into().unwrap());
        l1 = match word(3) >> 16 {
            0 => 16,
            n => n,
        };
        assert!(l1 == 16 || (version == 3 && l1 == 32), "{} has a first layer {l1} wide, this source reads 16 and 32", path.display());
        threat_set = word(13) & 0xFF;
        pawn_pairs = word(13) >> 8 & 1 == 1;
        pair_ranks = word(13) >> 9 & 7;
        assert!(threat_set == 0 || (version == 3 && threat_set == 2), "{} has threat input set {threat_set}, this source reads set 2 in format 3", path.display());
        assert!(
            word(13) >> 12 & 15 == 0 && (!pawn_pairs || threat_set == 2) && pair_ranks <= 5 && (pawn_pairs || pair_ranks == 0),
            "{} has header word 13 = {:#x}, this source reads 0, 2 and 0x102 with a rank distance 0-5 in bits 9-11",
            path.display(),
            word(13)
        );
        // Bits 16 to 30 of word 13: where one network ends and the next begins
        // when several of one shape stand one behind the other, in men.
        for at in [16, 21, 26] {
            match word(13) >> at & 31 {
                0 => break,
                men => borders.push(men),
            }
        }
        let nets = borders.len() + 1;
        assert!(
            nets == 1 || threat_set == 2 && borders.is_sorted_by(|a, b| a < b) && bytes.len() % nets == 0
                && (0..nets).all(|i| bytes[bytes.len() / nets * i..][..4] == *b"MGNA"),
            "{} promises networks with borders at {borders:?} men, which are not there",
            path.display()
        );
        threat_hidden = word(14);
        assert!(threat_hidden == 0 || threat_set != 0, "{} has a threat row width but no threat rows", path.display());
        let (hidden, inputs, outputs, king) = shape;
        assert!(hidden >= 16 && hidden % 16 == 0 && hidden <= 4096, "hidden size {hidden} must be a multiple of 16");
        assert!(version == 2 || hidden % 64 == 0, "a version 3 network needs a hidden size that is a multiple of 64");
        assert!((1..=32).contains(&inputs) && (1..=64).contains(&outputs), "unreasonable bucket counts");
        assert!(king.iter().all(|&b| (b as usize) < inputs), "king bucket map names a missing bucket");
        if std::env::var_os("CARGO_FEATURE_NET_APART").is_none() {
            println!("cargo::rustc-cfg=embedded_net");
        }
        println!("cargo::rustc-env=MORUMORI_BUNDLED_NET={}", path.display());
    }
    if version == 3 {
        println!("cargo::rustc-cfg=sparse_net");
    }
    let threat_build = threat_set == 2 || std::env::var_os("CARGO_FEATURE_THREATS").is_some();
    if threat_build {
        println!("cargo::rustc-cfg=threats");
    }
    if pawn_pairs || std::env::var_os("CARGO_FEATURE_PAWN_PAIRS").is_some() {
        println!("cargo::rustc-cfg=pawn_pairs");
    }

    let (hidden, inputs, outputs, king) = shape;
    // A file without threat rows in a --features threats build gets made-up
    // rows (speed tests); MORUMORI_THREAT_HIDDEN sets their width.
    let asked = std::env::var("MORUMORI_THREAT_HIDDEN").ok().filter(|s| !s.is_empty()).map(|s| {
        s.parse::<usize>().unwrap_or_else(|_| panic!("MORUMORI_THREAT_HIDDEN={s} is not a number"))
    });
    let threat_hidden = match (threat_hidden, asked) {
        (0, None) => hidden,
        (0, Some(k)) if threat_set == 0 => k,
        (0, Some(k)) => {
            assert!(k == hidden, "the bundled network's threat rows are {hidden} wide, MORUMORI_THREAT_HIDDEN asks for {k}");
            k
        }
        (k, asked) => {
            assert!(asked.is_none_or(|a| a == k), "the bundled network's threat rows are {k} wide, MORUMORI_THREAT_HIDDEN asks for {asked:?}");
            k
        }
    };
    // Rank distance of the pawn pairs: the bundled network's, or for made-up
    // rows MORUMORI_PAIR_RANKS (default 5, every pair of ranks 2-7).
    let asked = std::env::var("MORUMORI_PAIR_RANKS").ok().filter(|s| !s.is_empty()).map(|s| {
        s.parse::<usize>().unwrap_or_else(|_| panic!("MORUMORI_PAIR_RANKS={s} is not a number"))
    });
    let bundled = if pair_ranks == 0 { 5 } else { pair_ranks };
    let pair_ranks = match asked {
        Some(a) if pawn_pairs => {
            assert!(a == bundled, "the bundled network's pawn pairs reach {bundled} ranks, MORUMORI_PAIR_RANKS asks for {a}");
            a
        }
        Some(a) => a,
        None => bundled,
    };
    assert!((1..=5).contains(&pair_ranks), "pawn-pair rank distance {pair_ranks} must be 1-5");
    assert!(
        !threat_build || (threat_hidden >= 64 && threat_hidden % 64 == 0 && threat_hidden <= hidden),
        "threat row width {threat_hidden} must be a multiple of 64 and at most the hidden size {hidden}"
    );
    // The AVX-512 kernels (threat networks only) for a processor with every
    // extension they use: Intel from Ice Lake, AMD from Zen 4. Others stay
    // with AVX2.
    let features = std::env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
    let has = |f: &str| features.split(',').any(|x| x == f);
    let wide = ["avx512f", "avx512bw", "avx512vl", "avx512vnni", "avx512vbmi", "avx512vbmi2", "avx512bitalg"].into_iter().all(has);
    if wide && threat_build && hidden % 128 == 0 {
        println!("cargo::rustc-cfg=avx512");
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("arch.rs");
    let more = borders.len();
    let text = format!(
        "/// Width of each side's accumulator.\n\
         pub const HIDDEN: usize = {hidden};\n\
         /// Number of king buckets, each with its own set of input weights.\n\
         pub const INPUT_BUCKETS: usize = {inputs};\n\
         /// Number of output layers, chosen between by piece count.\n\
         pub const OUTPUT_BUCKETS: usize = {outputs};\n\
         /// King bucket for each square of the queenside half (a1, b1, c1, d1, a2, ...).\n\
         pub const KING_BUCKETS: [u8; 32] = {king:?};\n\
         /// The least men on the board for the second network of the file, for the\n\
         /// third and so on; none if it holds one.\n\
         pub const BORDERS: [u32; {more}] = {borders:?};\n\
         /// Width of the threat rows: they add to the first THREAT_HIDDEN numbers\n\
         /// of each side's accumulator (header word 14; 0 there means HIDDEN).\n\
         #[cfg_attr(not(threats), allow(dead_code))]\n\
         pub const THREAT_HIDDEN: usize = {threat_hidden};\n\
         /// Width of the first layer after the products (format 3; high half of header word 3).\n\
         #[cfg_attr(not(sparse_net), allow(dead_code))]\n\
         pub const L1: usize = {l1};\n\
         /// Pawn pairs are at most PAIR_RANKS ranks apart (header word 13 bits\n\
         /// 9-11; 0 there means 5, any two ranks of 2-7).\n\
         #[cfg_attr(not(pawn_pairs), allow(dead_code))]\n\
         pub const PAIR_RANKS: usize = {pair_ranks};\n"
    );
    std::fs::write(out, text).unwrap();
}

/// `cfg(single)`: no threads to start (src/single.rs), because the target has
/// none or `--features single` asks for it.
fn host_without_threads() {
    println!("cargo::rustc-check-cfg=cfg(single)");
    // Set by the programs in consoles/ alone.
    println!("cargo::rustc-check-cfg=cfg(feature, values(\"console\"))");
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    let wasm = target("CARGO_CFG_TARGET_ARCH") == "wasm32";
    if wasm || target("CARGO_CFG_TARGET_OS") == "uefi" || std::env::var_os("CARGO_FEATURE_SINGLE").is_some() {
        println!("cargo::rustc-cfg=single");
    }
    if wasm {
        // The only stack there is: 1 MB unless asked for. Hosted, on small
        // machines, it stays near the 600 KB that the deepest search needs.
        let hosted = std::env::var_os("CARGO_FEATURE_HOSTED").is_some();
        println!("cargo::rustc-link-arg-bins=-zstack-size={}", if hosted { 2 << 20 } else { 8 << 20 });
        // What a web page calls (src/web.rs).
        for name in ["start", "room", "network", "uci", "board"].iter().filter(|_| !hosted) {
            println!("cargo::rustc-link-arg-bins=--export={name}");
        }
    }
}

/// UEFI: boot/start.rs has the first instructions, and the build that a PC
/// starts with carries one for newer processors (boot/make_image.sh).
fn host_without_system() {
    println!("cargo::rustc-check-cfg=cfg(morumori_twin)");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "uefi") {
        println!("cargo::rustc-link-arg-bins=/ENTRY:morumori_start");
        println!("cargo::rerun-if-env-changed=MORUMORI_BOOT_TWIN");
        if std::env::var_os("MORUMORI_BOOT_TWIN").is_some() {
            println!("cargo::rustc-cfg=morumori_twin");
        }
    }
}
