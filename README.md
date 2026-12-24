# calico-oxide

[![Sponsor](https://img.shields.io/badge/Sponsor-DevYukine-EA4AAA?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/DevYukine)

calico-oxide is the system library for Nintendo DS and DSi homebrew, a Rust rewrite of [calico](https://github.com/devkitPro/calico) and not a binding to it.

[Features](#supported-features) · [Install](#install) · [Quick start](#quick-start) · [Documentation](#documentation)

It is the layer below [libnds-oxide](https://github.com/homebrew-oxide/libnds-oxide). Start there for graphics, text and input.

## Supported features

| Area | What is there |
|---|---|
| Threads | `thread`, `sync` (mutex, condition variable, mailbox), `smutex` |
| Interrupts and time | `irq`, `tick`, `timer`, `rtc` |
| Processor to processor | `pxi` |
| Power | `pm`: sleep, reset, exit, battery, screens |
| Storage | `blk` (flash card, SD, NAND), `ntrcard`, `nitrorom`, `ovl`, `gbacart` |
| Sound | `sound`, `mic` |
| Input | `keypad`, `touch` |
| Wireless | `wlmgr` with drivers for the DS and DSi hardware, `netbuf` |
| Low level | `bios`, `cache`, `cp15`, `dma`, `ndma`, `regs`, `mm` |
| Startup | Memory layouts and startup code for ARM9 and ARM7 |
| Game Boy Advance | Threads, interrupts, ticks, timers, DMA, keypad and LCD |

All names are modules of the `calico` crate. It is `no_std`.

## Install

You need:

- [rustup](https://rustup.rs/). It reads `rust-toolchain.toml` and installs the nightly toolchain that the project names.
- `ndstool` from [ndstool-oxide](https://github.com/homebrew-oxide/ndstool-oxide). devkitPro and its compiler are not needed.

```sh
# ndstool, into ~/.cargo/bin
cargo install --locked --git https://github.com/homebrew-oxide/ndstool-oxide ndstool
```

The crates are not on crates.io. A program takes the library from GitHub:

```toml
[dependencies]
calico = { git = "https://github.com/homebrew-oxide/calico-oxide" }
```

## Quick start

This ARM9 program fills the upper screen with a color. It is the [hello example](examples/hello/arm9/src/main.rs), next to its [ARM7 program](examples/hello/arm7/src/main.rs).

```rust
#![no_std]
#![no_main]

use calico::{debug::EmulatorOutput, mm::MM_PALRAM, pm, regs::REG_DISPCNT_A, thread};
use core::fmt::Write;

calico::entry!(main);

/// Shows the backdrop color of an engine without any layers.
const DISPCNT_GRAPHICS: u32 = 1 << 16;

fn main() {
    REG_DISPCNT_A.write(DISPCNT_GRAPHICS);
    // SAFETY: palette memory is there while the engine has power, and nothing else uses it.
    unsafe { (MM_PALRAM as usize as *mut u16).write_volatile(0x7c1f) };
    let _ = writeln!(EmulatorOutput, "calico-oxide: hello from the ARM9");

    while pm::main_loop() {
        thread::wait_vblank();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let _ = writeln!(EmulatorOutput, "ARM9 {info}");
    loop {
        calico::cp15::wait_for_irq();
    }
}
```

Build and pack it:

```sh
# Get the library with its examples
git clone https://github.com/homebrew-oxide/calico-oxide
cd calico-oxide

# Build the ARM9 program
cargo build-arm9 --release -p hello-arm9

# Build the ARM7 program
cargo build-arm7 --release -p hello-arm7

# Pack both into a ROM
ndstool -c hello.nds -9 target/armv5te-none-eabi/release/hello-arm9 -7 target/thumbv4t-none-eabi/release/hello-arm7
```

Open `hello.nds` in [melonDS](https://melonds.kuribo64.net/). For your own program see [Project setup](docs/project-setup.md).

The library is tested in the melonDS emulator in DS mode and has not run on a real console. The Game Boy Advance part is tested in the mGBA emulator. DSi mode, SD and NAND storage and the slot for GBA cartridges are untested. Connections with WPA need DSi mode and AES, and TKIP is not supported.

## Options

| Option | Use it to |
|---|---|
| `calico::main_stack_size!` | [Change the stack](docs/project-setup.md#main-thread-stack) of the main ARM9 thread |
| `--cfg calico_gba` | Build for the Game Boy Advance |

## Documentation

| Guide | Contents |
|---|---|
| [Docs index](docs/README.md) | Every guide |
| [Project setup](docs/project-setup.md) | The settings that a project has to copy, and why |
| [ARM7 memory](docs/arm7-memory.md) | What fits where, DSi-only code, linker errors |
| [Differences from calico](docs/differences.md) | What to write instead of the C calls, what behaves differently |
| [Architecture](docs/architecture.md) | Crates, `unsafe` code, tests |

## Development

```sh
cargo test
```

The tests run on your computer and need no console.

## Built with

- **Rust** nightly with `build-std` for the `armv5te-none-eabi` and `thumbv4t-none-eabi` targets.

## Contributing

Issues are welcome, and so are changes with a test. Run `cargo test` first. Commit subjects follow [Conventional Commits](https://www.conventionalcommits.org/).

## License

[Zope Public License 2.1](LICENSE), the license of calico. [NOTICE](NOTICE) names the upstream version.

## Acknowledgments

The design and behavior come from [calico](https://github.com/devkitPro/calico) by fincs and devkitPro.
