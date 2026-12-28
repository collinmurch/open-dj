//! Compiles the Swift half, with the compiler that comes with Apple's command line tools, which Rust
//! needs too.

use std::{env, fs, path::Path, process::Command};

const SOURCE: &str = "src/mac.swift";
/// The oldest macOS that Rust builds for.
const OLDEST: &str = "11.0";

fn xcrun() -> Command {
    let mut xcrun = Command::new("xcrun");
    xcrun.args(["--sdk", "macosx"]);
    xcrun
}

fn main() {
    println!("cargo::rerun-if-changed={SOURCE}");
    println!("cargo::rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    let output = env::var("OUT_DIR").expect("cargo sets it");
    let machine = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        _ => "x86_64",
    };
    let oldest = env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| OLDEST.into());
    let modules = format!("{output}/modules");
    let status = xcrun()
        .args(["swiftc", SOURCE, "-O", "-swift-version", "5"])
        .args(["-parse-as-library", "-emit-library", "-static"])
        .args(["-module-name", "DesktopMac"])
        // It uses nothing that Swift has to bring along for an older system.
        .args(["-runtime-compatibility-version", "none"])
        .args(["-target", &format!("{machine}-apple-macosx{oldest}")])
        .args(["-module-cache-path", &modules])
        .arg("-o")
        .arg(Path::new(&output).join("libdesktop_mac.a"))
        .status()
        .expect("Swift comes with Xcode, or with `xcode-select --install`");
    assert!(status.success(), "{SOURCE} does not compile");
    // All of Apple's headers, read once and never again.
    fs::remove_dir_all(modules).expect("Swift has just made it");
    println!("cargo::rustc-link-search=native={output}");
    println!("cargo::rustc-link-lib=static=desktop_mac");

    // Swift's own libraries are a part of macOS. This is where the linker finds out about them.
    let sdk = xcrun().arg("--show-sdk-path").output();
    let sdk = sdk.expect("xcrun has just worked").stdout;
    let sdk = String::from_utf8_lossy(&sdk);
    println!(
        "cargo::rustc-link-search=native={}/usr/lib/swift",
        sdk.trim()
    );
}
