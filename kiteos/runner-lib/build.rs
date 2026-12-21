//! Role: give libkiteos_native.so a proper SONAME so libkitejni.so records a plain "libkiteos_native.so" dependency (Android's loader rejects build paths).
fn main() {
    println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libkiteos_native.so");
}
