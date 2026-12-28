fn main() {
    // `linux/src/app.rs` takes its window from here with it.
    println!("cargo::rustc-check-cfg=cfg(phone)");
    println!("cargo::rustc-cfg=phone");
    println!("cargo::rerun-if-changed=build.rs");
}
