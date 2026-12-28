//! Embeds the app's `Info.plist` in the program, so that the menu bar shows its name even when it
//! is not started from `Open DJ.app`.

use std::env;

const INFO: &str = "assets/bundle/Info.plist";

fn main() {
    println!("cargo::rerun-if-changed={INFO}");
    let folder = env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    println!("cargo::rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{folder}/{INFO}");
}
