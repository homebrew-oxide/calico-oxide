// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Makes the linker scripts available to programs, which select one with `-Tds9.ld` or `-Tds7.ld`,
//! or on the GBA with `-Tgba-cart.ld` or `-Tgba-mb.ld`. `-Tds9-legacy.ld` is for ARM9 programs that
//! have to load at the start of main RAM and need no DSi sections.

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo::rustc-link-search={dir}/link");
    println!("cargo::rerun-if-changed=link");
}
