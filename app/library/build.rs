fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // The AV1 decoder's assembly reaches its tables directly, which the linker of Linux and Android refuses as long
    // as another library could replace them.
    if matches!(std::env::var("CARGO_CFG_TARGET_OS").as_deref(), Ok("linux" | "android")) {
        println!("cargo::rustc-link-arg-cdylib=-Wl,-Bsymbolic");
    }
}
