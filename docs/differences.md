# Differences from calico

For people who know calico. Rust items carry the C name as a documentation alias, so you can search `cargo doc` for `threadPrepare` or `pxiSend`.

## In C and here

All paths are in the `calico` crate.

| In C | Here |
|---|---|
| `main` | `entry!(main)` |
| `__stacksize__` | [`main_stack_size!`](project-setup.md#main-thread-stack) |
| `threadPrepare`, `threadStart` | `thread::spawn` with a `static` `Stack` |
| `threadJoin` | `JoinHandle::join` |
| `threadSleep` | `thread::sleep_us`, `thread::sleep_ticks` |
| `threadWaitForVBlank` | `thread::wait_vblank` |
| `mutexLock`, `mutexUnlock` | `sync::Mutex::lock`, drop |
| `mailboxTrySend`, `mailboxRecv` | `sync::Mailbox::try_send`, `recv` |
| `tickTaskStart` | `tick::TickTask::start` |
| `irqSet`, `irqEnable` | `irq::set`, `irq::enable` |
| `pxiSend`, `pxiSetMailbox` | `pxi::send`, `pxi::set_mailbox` |
| `pmMainLoop` | `pm::main_loop` |
| `blkDevReadSectors` | `blk::read_sectors` |
| `nitroromGetSelf` | `nitrorom::open_self` |
| `wlmgrStartScan` | `wlmgr::start_scan` |
| `dietPrint` | `writeln!` to `debug::EmulatorOutput` |

## Missing

| Upstream | Why |
|---|---|
| `svcGetBootProcs` | It is in no header of calico |
| The newlib layer and a replaceable `systemStartup` | There is no C library |
| TKIP | Refused as unsupported. calico cannot receive such frames either |

## Behaves differently

- There are at most 32 threads and 32 user tick tasks. The tables are fixed, and there is no heap.
- Blocking in an interrupt handler panics.
- A second `pm::init` panics. The BIOS calls for SHA and RSA panic in DS mode.
- Exit hooks are set with `pm::set_error_exit` and `set_user_exit`. ARM9 exception handlers cannot be replaced at link time.
- The clock is read again after sleep only when the program calls `rtc::sync_time`.
- I2C reads return a `Result`. Invalid months and days of the clock are clamped.
- Stacks of the servers are larger, so panic messages fit. An ARM7 program with all servers takes about 41 KB instead of 35 KB.
- Sound and microphone buffers are typed handles, and capture memory stays reserved.
- `nitrorom::open_self` opens the path in the first argument without a file system library. It reads FAT volumes on the flash card and on the SD card and NAND of the DSi, but no logical partitions. Without an argument it also finds a ROM image in the slot of the GBA, as libfilesystem does.
- Lengths in launch arguments, group keys, calibration data and wireless messages are checked.
- Failed wireless commands name the command in their event.
- A scan can miss an access point, as in calico. It listens for 105 ms on each channel, so scan again when a network is missing.

## Problems of calico that are not here

| calico | Problem there |
|---|---|
| Sleep mode | Turns on interrupts that were off before |
| Scan while a scan runs | Keeps the pointer to the table |
| `mailboxRecv` | Reads an empty slot when another thread was first |
| Waiting for the end of sleep on the ARM9 | A small race |
| Jump to the next program | Copies one word too many |
| DMA after a data error | Stays on |
| Wireless | Beacons can cause a null read or a division by 0, disassociating can wait forever, unsent packets are lost |
| WPA | The information element is 4 bytes too long |
