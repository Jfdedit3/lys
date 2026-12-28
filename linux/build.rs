fn main() {
    // The engine is next to the program, both in `target` and once installed.
    println!("cargo:rustc-link-arg-bins=-Wl,-rpath,$ORIGIN");
}
