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
//
// A second network for every second helper thread (src/nnue_second.rs) comes with the
// feature `helper`, which every build has unless it asks for --no-default-features, but
// on 64-bit computers alone (`has_helpers`). It is
// nets/MoruMori-1-helper.nnue, the partner of the first by default, or the file
// named by MORUMORI_HELPER; with `none` or without a file the program has none until
// HelperFile names one. It has the shape of the first.
use std::path::{Path, PathBuf};

/// Which network of the file answers for which boards.
#[allow(dead_code)]
#[path = "src/answers.rs"]
mod answers;

const DEFAULT: &str = "nets/MoruMori-1.nnue";
const HELPER: &str = "nets/MoruMori-1-helper.nnue";

fn main() {
    println!("cargo::rerun-if-changed={DEFAULT}");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/answers.rs");
    println!("cargo::rerun-if-env-changed=MORUMORI_BUNDLE");
    println!("cargo::rerun-if-env-changed=MORUMORI_THREAT_HIDDEN");
    println!("cargo::rerun-if-env-changed=MORUMORI_PAIR_RANKS");
    println!("cargo::rustc-check-cfg=cfg(embedded_net)");
    println!("cargo::rustc-check-cfg=cfg(sparse_net)");
    println!("cargo::rustc-check-cfg=cfg(threats)");
    println!("cargo::rustc-check-cfg=cfg(avx512)");
    println!("cargo::rustc-check-cfg=cfg(pawn_pairs)");
    println!("cargo::rustc-check-cfg=cfg(passenger)");
    println!("cargo::rustc-check-cfg=cfg(helper)");
    println!("cargo::rustc-check-cfg=cfg(embedded_helper)");
    host_without_threads();
    host_without_system();

    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let chosen = std::env::var("MORUMORI_BUNDLE").ok().filter(|s| !s.is_empty());
    let path = root.join(chosen.as_deref().unwrap_or(DEFAULT));
    if chosen.is_some() {
        println!("cargo::rerun-if-changed={}", path.display());
        assert!(path.exists(), "MORUMORI_BUNDLE names {}, which does not exist", path.display());
    }

    // (hidden, input buckets, output buckets)
    let mut shape = (256usize, 1usize, 8usize);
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
    // Bit 14: the piece rows are chosen by both kings (docs/netformat.md, "Both kings").
    let mut both_kings = false;
    let mut l1 = 16;
    // How many networks of one shape stand in the file one behind the other,
    // and which of them each board asks.
    let (mut nets, mut who) = (1, [[0; 33]; 3]);
    // Bytes of weights in each of them, and whether threat rows and pawn-pair
    // rows are among these; and whether rows that no board can ask are missing.
    let mut weights = None;
    let mut lean = false;
    let mut partner = None;
    if path.exists() {
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() >= 64 && &bytes[0..4] == b"MGNA", "{} is not a network file", path.display());
        let word = |i: usize| u32::from_le_bytes(bytes[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize;
        version = word(0);
        assert!(version == 2 || version == 3, "{} has format version {version}, this source reads versions 2 and 3", path.display());
        shape = (word(1), word(2), word(3) & 0xffff);
        l1 = match word(3) >> 16 {
            0 => 16,
            n => n,
        };
        assert!(l1 == 16 || (version == 3 && l1 == 32), "{} has a first layer {l1} wide, this source reads 16 and 32", path.display());
        threat_set = word(13) & 0xFF;
        pawn_pairs = word(13) >> 8 & 1 == 1;
        pair_ranks = word(13) >> 9 & 7;
        both_kings = word(13) >> 14 & 1 == 1;
        assert!(threat_set == 0 || (version == 3 && threat_set == 2), "{} has threat input set {threat_set}, this source reads set 2 in format 3", path.display());
        assert!(
            word(13) >> 15 & 1 == 0 && (!both_kings || threat_set == 2 && word(2) % 3 == 0) && (!pawn_pairs || threat_set == 2) && pair_ranks <= 5 && (pawn_pairs || pair_ranks == 0),
            "{} has header word 13 = {:#x}, this source reads 0, 2 and 0x102 with a rank distance 0-5 in bits 9-11",
            path.display(),
            word(13)
        );
        // Bits 16 to 30 of word 13, or the tables behind the headers (bit 12),
        // with bit 13 for the lean form.
        let (each, asked) = answers::networks(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        (nets, who) = (each.len(), asked);
        lean = answers::is_lean(&bytes);
        assert!(!lean || threat_set == 2, "{} leaves out rows, which only a network with threat rows can", path.display());
        let net = |i: usize| each[i];
        // Magic, format, shape, and what follows the layers with its width.
        let alike = |a: &[u8], b: &[u8]| a[..20] == b[..20] && a[56] == b[56] && a[57] & 0xBF == b[57] & 0xBF && a[60..64] == b[60..64];
        assert!(
            nets == 1 || threat_set == 2 && (1..nets).all(|i| alike(net(0), net(i))),
            "{} promises {nets} networks of one shape, which are not there",
            path.display()
        );
        threat_hidden = word(14);
        assert!(threat_hidden == 0 || threat_set != 0, "{} has a threat row width but no threat rows", path.display());
        let (hidden, inputs, outputs) = shape;
        assert!(hidden >= 16 && hidden % 16 == 0 && hidden <= 4096, "hidden size {hidden} must be a multiple of 16");
        assert!(version == 2 || hidden % 64 == 0, "a version 3 network needs a hidden size that is a multiple of 64");
        assert!((1..=32).contains(&inputs) && (1..=64).contains(&outputs), "unreasonable bucket counts");
        // Which king bucket and which output layers a board has, each network
        // of the file says for itself (`Maps` in src/nnue.rs, read with the
        // weights and not built in). Here only that they exist.
        assert!(
            (0..nets).all(|i| net(i)[20..52].iter().all(|&b| (b as usize) < inputs)
                && answers::heads(net(i), outputs).as_flattened().iter().all(|&b| (b as usize) < outputs)),
            "the maps of {} name a king bucket or output layer that it does not have",
            path.display()
        );
        // Whether that is a whole network, src/nnue.rs decides, which knows
        // the sizes; the build fails there if it is not.
        weights = Some((each.iter().map(|net| net.len() - answers::front(net)).collect::<Vec<_>>(), threat_set == 2, pawn_pairs));
        if std::env::var_os("CARGO_FEATURE_NET_APART").is_none() {
            println!("cargo::rustc-cfg=embedded_net");
            if has_helpers() {
                partner = bundle_helper(&root, chosen.is_some(), &bytes);
            }
        }
        println!("cargo::rustc-env=MORUMORI_BUNDLED_NET={}", path.display());
    }
    if has_helpers() {
        println!("cargo::rustc-cfg=helper");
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

    let (hidden, inputs, outputs) = (shape.0, 3 * shape.1, shape.2);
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
    let text = format!(
        "/// Width of each side's accumulator.\n\
         pub const HIDDEN: usize = {hidden};\n\
         /// Number of king buckets, each with its own set of input weights.\n\
         pub const INPUT_BUCKETS: usize = {inputs};\n\
         /// Whether they are chosen by the place of the other king too (bit 14 of header word 13).\n\
         #[cfg_attr(not(test), allow(dead_code))]\n\
         pub const BOTH_KINGS: bool = {both_kings};\n\
         /// Number of output layers, chosen between by the men on the board.\n\
         pub const OUTPUT_BUCKETS: usize = {outputs};\n\
         /// How many networks the file holds.\n\
         pub const PARTS: usize = {nets};\n\
         /// Which of them each board asks, by the men on it (0 to 32): without\n\
         /// queen and rook, with a rook alone, with a queen.\n\
         pub const ANSWERS: [[u8; 33]; 3] = {who:?};\n\
         /// The file, if there is one: bytes of weights in each network, and\n\
         /// whether threat rows and pawn-pair rows are among them.\n\
         pub const BUNDLED: Option<([usize; {nets}], bool, bool)> = {weights:?};\n\
         /// Whether the rows that no board can ask are missing in it.\n\
         #[cfg_attr(not(threats), allow(dead_code))]\n\
         pub const LEAN: bool = {lean};\n\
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
    std::fs::write(out, text + &partner.unwrap_or_default()).unwrap();
}

/// Whether the program is for a computer with room for a second network, and is to
/// have one: not a phone, for which the static file for ARM is too, nor an app, a
/// page or a system without threads.
fn has_helpers() -> bool {
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    let (os, arch) = (target("CARGO_CFG_TARGET_OS"), target("CARGO_CFG_TARGET_ARCH"));
    let computer = matches!(os.as_str(), "linux" | "windows" | "macos") && target("CARGO_CFG_TARGET_POINTER_WIDTH") == "64";
    let phones_too = arch != "x86_64" && target("CARGO_CFG_TARGET_ENV") == "musl";
    let off = ["SINGLE", "LIBRARY"].iter().any(|f| std::env::var_os(format!("CARGO_FEATURE_{f}")).is_some());
    std::env::var_os("CARGO_FEATURE_HELPER").is_some() && computer && !phones_too && !off
}

/// The second network, beside a first with these bytes, which was `chosen` or is
/// the one of the repository. Returns what the source is told of it.
fn bundle_helper(root: &Path, chosen: bool, first: &[u8]) -> Option<String> {
    println!("cargo::rerun-if-env-changed=MORUMORI_HELPER");
    let named = std::env::var("MORUMORI_HELPER").ok().filter(|s| !s.is_empty());
    let path = match named.as_deref() {
        Some("none") => return None,
        None if chosen => return None,
        named => root.join(named.unwrap_or(HELPER)),
    };
    println!("cargo::rerun-if-changed={}", path.display());
    if named.is_none() && !path.exists() {
        println!("cargo::warning={HELPER} is not there: the helper threads ask the first network");
        return None;
    }
    let second = std::fs::read(&path).unwrap_or_else(|e| panic!("MORUMORI_HELPER names {}: {e}", path.display()));
    // Magic, format, shape; the threat and pawn-pair rows with their width. The
    // form may be the lean one or not.
    let shape = |net: &[u8]| (net[..20].to_vec(), net[56], net[57] & 0xCF, net[60..64].to_vec());
    let read = |file| answers::networks(file).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(second.len() >= 64 && shape(&second) == shape(first), "{} has not the shape of the first network", path.display());
    let ((nets, who), (partners, partner_who)) = (read(&second), read(first));
    assert!(nets.len() == partners.len() && who == partner_who, "{} parts the boards in another way than the first network", path.display());
    println!("cargo::rustc-cfg=embedded_helper");
    println!("cargo::rustc-env=MORUMORI_HELPER_NET={}", path.display());
    let weights: Vec<_> = nets.iter().map(|net| net.len() - answers::front(net)).collect();
    Some(format!(
        "/// The helpers' own network: bytes of weights in each part, and whether it has the lean form.\n\
         pub const PARTNER: ([usize; {}], bool) = ({weights:?}, {});\n",
        nets.len(),
        answers::is_lean(&second)
    ))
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
