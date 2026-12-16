#![forbid(unsafe_code)]

fn main() {
    println!("cargo:rustc-check-cfg=cfg(gc_native_webview)");
    println!("cargo:rerun-if-changed=build.rs");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    if matches!(os.as_str(), "macos" | "windows")
        || (matches!(os.as_str(), "linux" | "freebsd") && cfg!(feature = "webkitgtk"))
    {
        println!("cargo:rustc-cfg=gc_native_webview");
    }
}
