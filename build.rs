// Tells the compiler whether a network file is present to build in.
fn main() {
    println!("cargo::rerun-if-changed=nets/MoruMori-1.nnue");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(embedded_net)");
    if std::path::Path::new("nets/MoruMori-1.nnue").exists() {
        println!("cargo::rustc-cfg=embedded_net");
    }
}
