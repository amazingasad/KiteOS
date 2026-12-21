//! Role: tell the linker to use kernel/link.ld and tolerate our own mem* routines.
fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=link.ld");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=KITEOS_KFS");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64") {
        println!("cargo:rustc-link-arg=-T{}/link.ld", dir);
        // our hand-written mem* in arch.rs must win over compiler_builtins' versions
        println!("cargo:rustc-link-arg=--allow-multiple-definition");
        println!("cargo:rustc-link-arg=-z");
        println!("cargo:rustc-link-arg=max-page-size=4096");
    }
}
