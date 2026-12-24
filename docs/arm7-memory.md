# ARM7 memory

For people who write ARM7 programs, or whose ARM7 program does not link.

## What there is

| Memory | Size in `ds7.ld` | Holds |
|---|---|---|
| Fast work RAM (`wram`) | 91 KB | Code, variables and stacks |
| Main RAM (`main`) | 160 KB | Code that does not have to be fast, and the heap |
| DSi work RAM (`twlwram`) | 224 KB | Code and data that only DSi mode uses |

A program with all servers, like the [servers example](../examples/servers/arm7/src/main.rs), takes about 41 KB of the fast memory, and up to 44 KB in a debug build. The player of [maxmod-oxide](https://github.com/homebrew-oxide/maxmod-oxide) adds 30 KB.

## What goes into main RAM

The linker script puts these into `main`, which is slower:

- Constants. A table that has to be fast can go into the section `.data.<name>` instead.
- Startup code, text formatting and panics.
- The connection setup of the wireless hardware.
- The modules `blk`, `i2c`, `nvram`, `pm`, `pmic` and `rtc` of `calico`.
- `memmove` and the division of 64-bit numbers.
- Functions with `#[cold]`, such as rare commands of the servers.

The compiler also treats a function as cold when it always calls a cold one, which can include `main`. Put code that has to be fast into a function of its own with `#[inline(never)]`.

## Make it fit

The error `section ... will not fit in region 'wram'` means that the program is too large.

1. Build with the [`build-arm7` settings](project-setup.md#settings-to-copy).
2. Build with `--release`.
3. Start only the servers that the ARM9 program needs.
4. Shorten panic handlers. Formatting a message pulls in code.

## Room for the flash card driver

The loader of a flash card adds its driver to the ARM9 program. The ARM7 copies the driver to `0x380b000` during startup, so an ARM7 program that reads flash cards can take 76 KB of the fast memory at most.

A larger program runs, but it finds no flash card, and `nitrorom::open_self` fails. The ARM7 then writes `no memory is free for the flash card driver` to the debug port of emulators.

To get an error at build time, put this line into a file `storage.ld` next to the `build.rs` of the ARM7 program:

```text
ASSERT( __wram_bss_end <= 0x380b000, "no memory is free for the flash card driver" )
```

Then add the file to the `build.rs`:

```rust
println!("cargo::rustc-link-arg-bins=-T{}/storage.ld", env!("CARGO_MANIFEST_DIR"));
```

## DSi-only code

Drivers for DSi hardware sit in memory that a DS does not have. On the ARM7 these are the modules `aes`, `ar6k`, `sdio`, `sdmmc`, `sha1` and `wpa` of `calico::dev`, and the DSi drivers inside `calico`.

The linker finds this code by name. Everything in a Rust module called `dsi_only` goes into the sections of `.twl`, in any crate that you link, so give that name to no other module.

The other sections must not refer to `.twl`. The only way in is a function in the `.dsi_gate` section that checks for DSi mode first. When other code reaches in, linking fails with `prohibited cross reference`:

| Cause | Fix |
|---|---|
| Your code calls into one of the modules above | Use the functions of `calico` instead, which check for DSi mode |
| The compiler replaced a function with an equal one from a driver | Set `-Zmerge-functions=disabled` |
