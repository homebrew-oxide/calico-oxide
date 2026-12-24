# Project setup

For people who build a program on calico. Cargo takes these settings only from your own project, not from the library.

## Files

Create the project as [Getting started of libnds-oxide](https://github.com/homebrew-oxide/libnds-oxide/blob/main/docs/getting-started.md#create-the-project) shows, with these changes:

1. In both `Cargo.toml` files, depend on `calico` instead of `nds` or `nds7`:

   ```toml
   [dependencies]
   calico = { git = "https://github.com/homebrew-oxide/calico-oxide" }
   ```

2. Start each program with `calico::entry!(main)`.
3. Add a panic handler to each program, because calico has none. The [quick start](../README.md#quick-start) has one for the ARM9.

On the ARM7, the handler can be:

```rust
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        calico::bios::halt();
    }
}
```

There is no heap either. To use `alloc`, write a global allocator. `calico::system::take_heap` hands out the free memory.

Both processors need a program, because they wait for each other during startup.

## Settings to copy

| Setting | Where | Why |
|---|---|---|
| `build-arm9` and `build-arm7` aliases | `.cargo/config.toml` | Select the target and build `core` and `alloc` |
| `opt-level='s'` for the ARM7 | In `build-arm7` | [The memory of the ARM7](arm7-memory.md) is small, and the stacks of the servers have no room for code without optimization |
| `lto='fat'` for ARM7 debug builds | In `build-arm7` | Without it, debug builds may not fit |
| No overflow checks and debug assertions in the libraries of ARM7 debug builds | In `build-arm7` | They leave no [room for the flash card driver](arm7-memory.md#room-for-the-flash-card-driver) in large programs. Your own crates keep them |
| `-Zmerge-functions=disabled` for `thumbv4t-none-eabi` | `.cargo/config.toml` | Without it, linking can fail with [`prohibited cross reference`](arm7-memory.md#dsi-only-code) |
| `panic = "abort"` | Profiles in `Cargo.toml` | There is no unwinding |
| `-Tds9.ld` or `-Tds7.ld` | `build.rs` of each program | Selects the memory layout |

## Memory layouts

`calico-hw` puts its linker scripts on the search path, and a program picks one.

| Script | For | Note |
|---|---|---|
| `ds9.ld` | ARM9 programs of the DS and DSi | The usual one |
| `ds7.ld` | ARM7 programs of the DS and DSi | The usual one |
| `ds9-legacy.ld` | DS only ARM9 programs that must load at the start of main memory | Pack with `ndstool -h 0x200` |
| `gba-cart.ld`, `gba-mb.ld` | Game Boy Advance cartridge and multiboot | Needs `--cfg calico_gba` |

With `ds9-legacy.ld`, a ROM packed with the default header size does not start. The loader overwrites the first instructions, because it takes them for the secure area of a game card.

## Main thread stack

The main thread of the ARM9 runs on a small stack in DTCM. This gives it more, placed in main memory if it does not fit:

```rust
calico::main_stack_size!(0x8000);
```

## Data that you supply

| For | What | How |
|---|---|---|
| The encrypted internal memory of the DSi | The last word of the key | `twlblk::set_nand_key_word` on the ARM7. Without it, reads and writes with AES fail |
| A Game Boy Advance ROM on a console | The logo in the header | A tool such as `gbafix` |

The library holds no keys, firmware or logos. The wireless chip of the DSi runs the firmware that the system loads before your program starts.
