# Architecture

For contributors: how the crates fit together, where `unsafe` code is and how it is tested.

## Crates

Programs depend on `calico`. It re-exports the other crates as `calico::abi`, `calico::dev` and `calico::hw`.

| Crate | Contents | Depends on |
|---|---|---|
| `calico-abi` | Register offsets, memory map, shared memory layouts, message encodings | |
| `calico-sched` | Scheduling decisions | |
| `calico-dev` | SD, SDIO, DLDI and wireless protocols and FAT volumes, without hardware access | `calico-abi` |
| `calico-hw` | Startup, interrupts, context switches, registers, BIOS calls, linker scripts | the three above |
| `calico` | The drivers and services that programs use | all of the above |

`calico` and `calico-hw` are built for the ARM9 when the target has ARMv5TE instructions, and for the ARM7 in the other case. They are empty on other hosts.

## Unsafe code

| Crate | Rule |
|---|---|
| `calico-abi`, `calico-sched`, `calico-dev` | Forbidden |
| `calico` | Denied, with single exceptions that carry a `SAFETY` comment |
| `calico-hw` | The place for registers, context switches and startup |

A safe function must not let a caller break memory safety. Memory that hardware or the other processor uses comes from `static` or typed buffers, and functions that take a raw address are `unsafe`.

## DSi-only code

Code for DSi mode lives in modules called `dsi_only`. The `dsi_gates!` macro in `calico` makes the only way in: a function that checks the mode, then calls into the section `.twl`. The linker scripts enforce this, see [ARM7 memory](arm7-memory.md#dsi-only-code).

## Tests

`cargo test` runs on the host and covers `calico-abi`, `calico-sched` and `calico-dev`: layouts, scheduling and protocols. Code that needs hardware is not covered. Build an [example](../examples) and run it in melonDS, or `gba` in mGBA.

| Example | Checks |
|---|---|
| `hello` | Startup of both processors |
| `basics` | Threads, ticks, interrupts, messages, buttons |
| `servers` | Sound, storage, wireless scan |
| `gba` | The Game Boy Advance part, with a line per check in the log of mGBA |

`gba` waits for a press of the A button near its end. With `--features multiboot` it uses the multiboot layout. To build it, run in the folder of the library:

```sh
# llvm-objcopy of the toolchain, needed once
rustup component add llvm-tools

cargo build-gba --release -p gba
"$(rustc --print target-libdir)/../bin/llvm-objcopy" -O binary target/thumbv4t-none-eabi/release/gba gba.gba
```
