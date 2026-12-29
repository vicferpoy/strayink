//! Puts the app icon in the Windows executable, and sets the stack of its main thread.

fn main() {
    println!("cargo:rerun-if-changed=assets/logo/icon.rc");
    println!("cargo:rerun-if-changed=assets/logo/icon.ico");
    // Unoptimized builds overflow the 1 MB that Windows gives the main thread.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
    // Cross-target checks can run without a Windows resource compiler.
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        embed_resource::compile("assets/logo/icon.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("the icon resource compiles");
    }
}
