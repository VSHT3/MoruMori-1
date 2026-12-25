//! The Windows executable: the engine built twice, for AVX2 and for AVX-512,
//! and this choice between them as it starts. `scripts/both.py` compiles it;
//! cargo does not know it.
//!
//! The AVX-512 kernels are a fifth faster, but a rating list plays one file on
//! every machine of its testers. Two whole engines rather than two sets of
//! kernels, because the network's rows lie in memory in the order the kernels
//! want them, and because the compiler uses the newer instructions elsewhere
//! too.

fn main() {
    // What the AVX-512 build asks of a processor (`BUILDS` in
    // scripts/ccrl.py: x86-64-v4 and four more).
    let wide = is_x86_feature_detected!("avx512f")
        && is_x86_feature_detected!("avx512bw")
        && is_x86_feature_detected!("avx512cd")
        && is_x86_feature_detected!("avx512dq")
        && is_x86_feature_detected!("avx512vl")
        && is_x86_feature_detected!("avx512vnni")
        && is_x86_feature_detected!("avx512vbmi")
        && is_x86_feature_detected!("avx512vbmi2")
        && is_x86_feature_detected!("avx512bitalg");
    if wide { avx512::main() } else { avx2::main() }
}
