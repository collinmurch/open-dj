//! Puts what macOS is told about the app into the program itself, so that it goes by its name in the menu
//! bar however it is started, and not only from `Open DJ.app`.

use std::env;

const INFO: &str = "assets/bundle/Info.plist";

fn main() {
    println!("cargo::rerun-if-changed={INFO}");
    let folder = env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    println!("cargo::rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{folder}/{INFO}");
}
