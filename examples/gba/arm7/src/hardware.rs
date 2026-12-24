// SPDX-License-Identifier: ZPL-2.1
//! Interrupts, timers, DMA, the LCD and the buttons.

use crate::check;
use calico::{
    IrqCell,
    abi::{gba::dma::*, irq::*, keypad::*},
    dma, irq, keypad, lcd,
    mm::MM_VRAM,
    regs::REG_KEYCNT,
    thread, timer,
};
use core::hint::black_box;

static COUNTS: IrqCell<[u32; 16]> = IrqCell::new([0; 16]);
static LINE: IrqCell<u16> = IrqCell::new(0);

fn tally<const N: usize>() {
    COUNTS.with(|c| c[N] += 1);
}

fn take_count(mask: u32) -> u32 {
    COUNTS.with(|c| core::mem::take(&mut c[mask.trailing_zeros() as usize]))
}

fn check_lcd() {
    let size = (lcd::LCD_WIDTH, lcd::LCD_HEIGHT);
    let (mut highest, mut wrong, mut hblank, mut drawing) = (0, 0, false, false);
    thread::wait_vblank();
    let mut left = false;
    loop {
        let line = lcd::vcount();
        let blank = lcd::in_vblank();
        // The flag of the vertical blank is not set in the last line.
        if lcd::vcount() == line {
            highest = highest.max(line);
            wrong += u32::from(blank != (160..227).contains(&line));
        }
        hblank |= lcd::in_hblank();
        drawing |= !lcd::in_hblank();
        left |= line < 160;
        if left && line >= 160 {
            break;
        }
    }
    while lcd::vcount() >= 160 {
        highest = highest.max(lcd::vcount());
    }
    check(
        "lcd timing",
        size == (240, 160) && highest == 227 && wrong == 0 && hblank && drawing,
        format_args!("{size:?}, last line {highest}, {wrong} wrong blank flags"),
    );

    irq::set(IRQ_VBLANK, tally::<0>);
    irq::set(IRQ_HBLANK, tally::<1>);
    irq::set(IRQ_VCOUNT, || {
        COUNTS.with(|c| c[2] += 1);
        LINE.with(|line| *line = lcd::vcount());
    });
    irq::enable(IRQ_VBLANK | IRQ_HBLANK | IRQ_VCOUNT);
    lcd::set_vblank_irq(true);
    lcd::set_vcount_compare(Some(100));
    thread::wait_vblank();
    // Waits without the scheduler, which holds interrupts back for longer than a line.
    let next_frame = || {
        while lcd::vcount() == 200 {}
        while lcd::vcount() != 200 {}
    };
    next_frame();
    for mask in [IRQ_VBLANK, IRQ_HBLANK, IRQ_VCOUNT] {
        take_count(mask);
    }
    lcd::set_hblank_irq(true);
    for _ in 0..10 {
        next_frame();
    }
    lcd::set_hblank_irq(false);
    let counts = [IRQ_VBLANK, IRQ_HBLANK, IRQ_VCOUNT].map(take_count);
    let line = LINE.with(|line| *line);
    check(
        "lcd interrupts",
        counts[0] == 10
            && counts[1].abs_diff(2280) <= 1
            && counts[2] == 10
            && (100..=101).contains(&line),
        format_args!("10 frames: {counts:?}, line compare in line {line}"),
    );

    lcd::set_hblank_irq(true);
    thread::wait_vblank();
    take_count(IRQ_HBLANK);
    for _ in 0..10 {
        thread::wait_vblank();
    }
    lcd::set_hblank_irq(false);
    let waiting = take_count(IRQ_HBLANK);
    check(
        "hblank while waiting",
        (2250..=2281).contains(&waiting),
        format_args!("{waiting} of 2280 interrupts in 10 frames"),
    );
    lcd::set_vcount_compare(None);
    take_count(IRQ_VCOUNT);
    thread::sleep_us(20_000);
    let off = take_count(IRQ_VCOUNT);
    check("line compare off", off == 0, format_args!("{off} interrupts"));
    irq::disable(IRQ_HBLANK | IRQ_VCOUNT);
}

fn check_interrupt_control() {
    take_count(IRQ_VBLANK);
    while lcd::in_vblank() {}
    irq::acknowledge(IRQ_VBLANK);
    let guard = irq::ControllerGuard::new();
    while lcd::in_vblank() {}
    while !lcd::in_vblank() {}
    let held = (take_count(IRQ_VBLANK), irq::pending() & IRQ_VBLANK != 0);
    drop(guard);
    let released = take_count(IRQ_VBLANK);
    check(
        "interrupt guard",
        held == (0, true) && released == 1,
        format_args!("while held {held:?}, after {released}"),
    );

    let old = irq::replace_enabled(0);
    let none = irq::enabled();
    irq::replace_enabled(old);
    irq::clear(IRQ_VBLANK);
    thread::wait_vblank();
    let cleared = take_count(IRQ_VBLANK);
    irq::set(IRQ_VBLANK, tally::<0>);
    check(
        "interrupt table",
        old & IRQ_VBLANK != 0 && none == 0 && cleared == 0,
        format_args!("enabled {old:#x}, {cleared} calls after clear"),
    );
}

fn check_timers() {
    let reload = timer::timer_calc_reload(timer::TIMER_PRESCALER_1, 32768);
    timer::start(1, timer::TIMER_PRESCALER_1, 32768, false);
    let count = timer::read(1);
    timer::stop(1);
    let stopped = (timer::read(1), black_box(0u32), timer::read(1));
    check(
        "timer",
        reload == 0xfe00 && count >= 0xfe00 && stopped.0 == stopped.2,
        format_args!("reload {reload:#x}, counts {count:#x}, stops"),
    );

    irq::set(IRQ_TIMER0, tally::<3>);
    irq::set(IRQ_TIMER1, tally::<4>);
    irq::enable(IRQ_TIMER0 | IRQ_TIMER1);
    timer::start_cascade(1, true);
    // Overflows 1000 times a second, and timer 1 counts them.
    timer::start(0, timer::TIMER_PRESCALER_64, 1000, true);
    thread::sleep_us(100_500);
    timer::stop(0);
    let (overflows, cascaded) = (take_count(IRQ_TIMER0), timer::read(1));
    timer::stop(1);
    check(
        "timer interrupt and cascade",
        (99..=101).contains(&overflows) && u32::from(cascaded).abs_diff(overflows) <= 1,
        format_args!("{overflows} interrupts, cascade counted {cascaded}"),
    );
    irq::disable(IRQ_TIMER0 | IRQ_TIMER1);
}

/// In IWRAM, because channel 0 cannot read the cartridge.
static SOURCE: IrqCell<[u32; 8]> = IrqCell::new([1, 2, 3, 4, 5, 6, 7, 8]);
const VALUES: [u32; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
static TARGET: IrqCell<[u32; 8]> = IrqCell::new([0; 8]);

fn target_address() -> *mut u32 {
    TARGET.with(|t| t.as_mut_ptr())
}

/// Reads the target of the transfers, which the DMA writes behind the back of the compiler.
fn target() -> [u32; 8] {
    calico::cpu::compiler_barrier();
    TARGET.with(|t| black_box(*t))
}

fn check_dma() {
    let source = SOURCE.with(|s| s.as_ptr());
    let dst = target_address();
    for ch in 0..4 {
        // SAFETY: all transfers stay inside `SOURCE`, `TARGET` and unused VRAM.
        unsafe {
            dma::start_fill32(ch, dst, 0, 8);
            dma::start_copy32(ch, dst, source, 8);
            dma::busy_wait(ch);
        }
        let copied = target();
        // SAFETY: as above.
        unsafe { dma::start_fill16(ch, dst.cast::<u16>().wrapping_add(1), 0xbeef, 2) };
        dma::busy_wait(ch);
        let filled = target();
        // SAFETY: as above.
        unsafe { dma::start_copy16(ch, dst.cast(), source.cast::<u16>().wrapping_add(4), 4) };
        dma::busy_wait(ch);
        let halves = target();
        check(
            "dma copy and fill",
            copied == VALUES && filled[..2] == [0xbeef_0001, 0x0000_beef] && halves[..2] == [3, 4],
            format_args!("channel {ch}: {:x?}", &filled[..2]),
        );
    }

    let vram = (MM_VRAM as usize + 0x8000) as *mut u32;
    // SAFETY: as above.
    unsafe { dma::start_fill32(3, vram, 0x1234_5678, 256) };
    dma::busy_wait(3);
    // SAFETY: the last word of the fill.
    let last = unsafe { vram.add(255).read_volatile() };
    check("dma to vram", last == 0x1234_5678, format_args!("{last:#x}"));

    let immediate = dma_mode_dst(DmaMode::Increment as u32)
        | dma_mode_src(DmaMode::Increment as u32)
        | DMA_UNIT_32
        | DMA_START;
    let (src, to) = (source as usize as u32, dst as usize as u32);
    irq::set(IRQ_DMA3, tally::<11>);
    irq::enable(IRQ_DMA3);
    // SAFETY: as above.
    unsafe { dma::start(3, to, src, 8, immediate | DMA_IRQ_ENABLE) };
    thread::wait_irq(false, IRQ_DMA3);
    let calls = take_count(IRQ_DMA3);
    check("dma interrupt", calls == 1, format_args!("{calls} interrupts"));
    irq::disable(IRQ_DMA3);

    // SAFETY: as above.
    unsafe { dma::start_fill32(0, dst, 0, 8) };
    thread::wait_vblank();
    while lcd::in_vblank() {}
    let flags = immediate | dma::timing(dma::DmaTiming::VBlank);
    // SAFETY: as above.
    unsafe { dma::start(0, to, src, 8, flags) };
    let (waiting, before) = (dma::is_busy(0), target()[7]);
    thread::wait_vblank();
    let (done, after) = (!dma::is_busy(0), target()[7]);
    check(
        "dma at vblank",
        waiting && before == 0 && done && after == 8,
        format_args!("before {before}, after {after}"),
    );

    // Copies one word in every horizontal blank until it is stopped.
    let flags = dma_mode_dst(DmaMode::Fixed as u32)
        | dma_mode_src(DmaMode::Increment as u32)
        | DMA_UNIT_32
        | DMA_MODE_REPEAT
        | dma::timing(dma::DmaTiming::HBlank)
        | DMA_START;
    while lcd::vcount() != 20 {}
    // SAFETY: as above. The channel reads one word of `SOURCE` per line and is stopped after five.
    unsafe { dma::start(0, to, src, 1, flags) };
    while lcd::vcount() < 25 {}
    // SAFETY: stops the channel.
    unsafe { dma::control(0).write(0) };
    let word = target()[0];
    check("dma at hblank", (5..=6).contains(&word), format_args!("copied up to {word}"));
}

pub fn check_all() {
    check_lcd();
    check_interrupt_control();
    check_timers();
    check_dma();
}

/// Waits up to 10 seconds for the A button.
pub fn check_keypad() {
    let idle = (keypad::state(), keypad::main_keys());
    irq::set(IRQ_KEYPAD, tally::<12>);
    irq::enable(IRQ_KEYPAD);
    let mut keys = Keypad::new();
    keypad::read(&mut keys);
    REG_KEYCNT.write((KEYCNT_IRQ_ENABLE | KEYCNT_IRQ_OR | KEY_A) as u16);
    crate::log(format_args!("press A"));
    let mut edges = (0, 0);
    let mut interrupts = 0;
    for _ in 0..600 {
        thread::wait_vblank();
        keypad::read(&mut keys);
        edges.0 |= keys.down();
        edges.1 |= keys.up();
        interrupts += take_count(IRQ_KEYPAD);
        if edges.1 != 0 {
            break;
        }
    }
    REG_KEYCNT.write(0);
    irq::disable(IRQ_KEYPAD);
    let a = KEY_A as u16;
    check(
        "keypad",
        idle == (0, 0) && edges == (a, a) && interrupts > 0,
        format_args!("pressed {:#x}, released {:#x}, {interrupts} interrupts", edges.0, edges.1),
    );
}
