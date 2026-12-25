//! Puts the app icon in the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/logo/icon.rc");
    println!("cargo:rerun-if-changed=assets/logo/icon.ico");
    // Only Windows hosts have the resource compiler. Type-checking the Windows build from another
    // system, as CI does, goes without the icon.
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        embed_resource::compile("assets/logo/icon.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("the icon resource compiles");
    }
}
