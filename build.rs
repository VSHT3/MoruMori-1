// Tells the compiler whether a network file is present to build in.
fn main() {
    println!("cargo::rerun-if-changed=nets/morgana.nnue");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(embedded_net)");
    if std::path::Path::new("nets/morgana.nnue").exists() {
        println!("cargo::rustc-cfg=embedded_net");
    }
}
