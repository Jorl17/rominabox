fn main() {
    println!("cargo:rerun-if-changed=src");
    let mut build = cc::Build::new();
    match std::env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "macos" => {
            println!("cargo:rustc-link-lib=framework=AppKit");
            build.flag("-fobjc-arc").file("src/dialog.m");
        }
        "windows" => {
            build.file("src/dialog.c");
        }
        _ => return,
    }
    build.compile("editor_dialog");
    // GNU ld resolves the dialog archive's imports from subsequent libraries.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        for lib in ["user32", "advapi32", "comctl32", "gdi32"] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
}
