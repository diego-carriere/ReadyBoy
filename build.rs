use std::path::PathBuf;

fn main() {
    // The target, not the host: `cfg!` here would describe the build script.
    if std::env::var_os("CARGO_CFG_TARGET_OS").is_some_and(|os| os == "android") {
        return;
    }
    println!("cargo:rerun-if-env-changed=VOSK_LIB_DIR");
    let dir = std::env::var_os("VOSK_LIB_DIR").map_or_else(
        || PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("vendor/libvosk"),
        PathBuf::from,
    );
    let lib = dir.join("libvosk.a");
    println!("cargo:rerun-if-changed={}", lib.display());
    assert!(lib.is_file(), "{} is missing: run tools/build_libvosk.sh (or set VOSK_LIB_DIR)", lib.display());
    assert!(
        !dir.join("libvosk.so").exists(),
        "{} also holds libvosk.so, which the linker would pick over libvosk.a: remove it (see tools/build_libvosk.sh)",
        dir.display()
    );
    println!("cargo:rustc-link-search=native={}", dir.display());
    // vosk before stdc++: under --as-needed, a stdc++ placed before the vosk crate's -lvosk was dropped (rustc 1.93).
    println!("cargo:rustc-link-lib=static=vosk");
    println!("cargo:rustc-link-lib=dylib=stdc++");
}
