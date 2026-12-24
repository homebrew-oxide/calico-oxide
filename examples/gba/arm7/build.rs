// SPDX-License-Identifier: ZPL-2.1

fn main() {
    let script = if std::env::var_os("CARGO_FEATURE_MULTIBOOT").is_some() { "mb" } else { "cart" };
    println!("cargo::rustc-link-arg-bins=-Tgba-{script}.ld");
}
