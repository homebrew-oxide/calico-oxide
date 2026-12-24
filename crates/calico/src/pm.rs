// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Power management: sleep mode, leaving the program, battery and power LED.

use crate::{
    pxi::{self, Channel},
    sync::Mailbox,
    thread::{self, Stack},
};
use calico_abi::{
    env::ENV_NDS_BOOTSTUB_MAGIC,
    packet::{PmMsg, PmMsgType, ResetMsg, ResetMsgType},
    pxi::{pxi_sync_recv, pxi_sync_send},
};
use calico_hw::{
    cell::IrqCell,
    chainload,
    cpu::IrqGuard,
    irq::{self, ControllerGuard},
    mem::{APP_NDS_HEADER, BOOTSTUB, EXTRA_INFO},
    regs::{REG_POWCNT, REG_PXI_SYNC},
    shared_field,
};

#[cfg(not(target_feature = "v5te"))]
use arm7 as cpu;
#[cfg(not(target_feature = "v5te"))]
pub use arm7::*;
#[cfg(target_feature = "v5te")]
use arm9 as cpu;
#[cfg(target_feature = "v5te")]
pub use arm9::*;

#[cfg(not(target_feature = "v5te"))]
pub use calico_abi::pm::arm7::*;
#[cfg(target_feature = "v5te")]
pub use calico_abi::pm::arm9::*;
pub use calico_abi::pm::{PM_BATT_CHARGING, PmEvent, PmLedMode, pm_batt_level};

/// Presets for [`set_mic_amp`].
pub use calico_abi::pm::{
    PM_MIC_GAIN_20, PM_MIC_GAIN_40, PM_MIC_GAIN_80, PM_MIC_GAIN_160, PM_MIC_GAIN_MAX,
};

const THREAD_PRIO: u8 = if cfg!(target_feature = "v5te") { 0x01 } else { thread::MAIN_PRIO - 1 };

struct State {
    reset_asserted: bool,
    reset_prepared: bool,
    sleep_allowed: bool,
    sleep_ordered: bool,
    #[cfg(target_feature = "v5te")]
    awake: bool,
    #[cfg(not(target_feature = "v5te"))]
    hinge_frames: u8,
    first_handler: Option<&'static EventHandler>,
    error_exit: Option<fn(i32)>,
    #[cfg(target_feature = "v5te")]
    user_exit: Option<fn()>,
}

static STATE: IrqCell<State> = IrqCell::new(State {
    reset_asserted: false,
    reset_prepared: false,
    sleep_allowed: false,
    sleep_ordered: false,
    #[cfg(target_feature = "v5te")]
    awake: false,
    #[cfg(not(target_feature = "v5te"))]
    hinge_frames: 0,
    first_handler: None,
    error_exit: None,
    #[cfg(target_feature = "v5te")]
    user_exit: None,
});

/// The memory of the ARM7 is small.
const STACK_SIZE: usize = if cfg!(target_feature = "v5te") { 0x600 } else { 0x400 };
static STACK: Stack<STACK_SIZE> = Stack::new();
static MAILBOX: Mailbox<4> = Mailbox::new();

/// Function that runs when the console falls asleep, wakes up, or the program ends.
///
/// ```ignore
/// static HANDLER: EventHandler = EventHandler::new(&|event| log(event));
/// pm::add_event_handler(&HANDLER);
/// ```
#[doc(alias("PmEventCookie", "PmEventFn"))]
pub struct EventHandler {
    call: &'static (dyn Fn(PmEvent) + Sync),
    link: IrqCell<Link>,
}

#[derive(Clone, Copy)]
enum Link {
    Unused,
    Next(Option<&'static EventHandler>),
}

impl EventHandler {
    pub const fn new(call: &'static (dyn Fn(PmEvent) + Sync)) -> Self {
        Self { call, link: IrqCell::new(Link::Unused) }
    }

    fn next(&self) -> Option<&'static EventHandler> {
        match self.link.with(|link| *link) {
            Link::Unused => None,
            Link::Next(next) => next,
        }
    }
}

/// Registers a handler. The newest handler runs first. Adding one twice has no effect.
#[doc(alias = "pmAddEventHandler")]
pub fn add_event_handler(handler: &'static EventHandler) {
    STATE.with(|s| {
        handler.link.with(|link| {
            if let Link::Unused = link {
                *link = Link::Next(s.first_handler.replace(handler));
            }
        });
    });
}

#[doc(alias = "pmRemoveEventHandler")]
pub fn remove_event_handler(handler: &'static EventHandler) {
    STATE.with(|s| {
        let next = handler.next();
        if s.first_handler.is_some_and(|h| core::ptr::eq(h, handler)) {
            s.first_handler = next;
        } else {
            let mut current = s.first_handler;
            while let Some(h) = current {
                current = h.next();
                if current.is_some_and(|h| core::ptr::eq(h, handler)) {
                    h.link.with(|link| *link = Link::Next(next));
                    break;
                }
            }
        }
        handler.link.with(|link| *link = Link::Unused);
    });
}

fn call_event_handlers(event: PmEvent) {
    let mut current = STATE.with(|s| s.first_handler);
    while let Some(handler) = current {
        // The handler may remove itself.
        current = handler.next();
        (handler.call)(event);
    }
}

fn serve() -> i32 {
    pxi::set_handler(
        Channel::Reset,
        Some(&|msg| {
            if let Some(ResetMsgType::Reset | ResetMsgType::Abort) = ResetMsg(msg).kind() {
                STATE.with(|s| s.reset_asserted = true);
            }
        }),
    );
    pxi::set_mailbox(Channel::Power, &MAILBOX);
    loop {
        let msg = PmMsg(MAILBOX.recv());
        match msg.kind() {
            Some(PmMsgType::Sleep) => STATE.with(|s| s.sleep_ordered = true),
            Some(kind) => cpu::serve(kind, msg.immediate()),
            None => {}
        }
    }
}

fn send(kind: PmMsgType) {
    pxi::send(Channel::Power, PmMsg::new(kind, 0).0);
}

/// Starts power management, and waits until the other processor does the same.
///
/// The ARM9 does this before `main`. An ARM7 program has to call it early.
///
/// # Panics
///
/// Panics when called twice.
#[doc(alias = "pmInit")]
#[cold]
#[inline(never)]
pub fn init() {
    STATE.with(|s| s.sleep_allowed = true);
    cpu::init();
    let thread = thread::spawn(&STACK, THREAD_PRIO, serve);
    drop(thread.expect("power management already runs"));
    pxi::wait_remote(Channel::Power);
}

/// Changes which hardware blocks have power. Only the bits in `POWCNT_ALL` count.
#[doc(alias = "pmSetControl")]
pub fn set_control(mask: u32, value: u32) {
    let mask = mask & POWCNT_ALL;
    let _guard = IrqGuard::new();
    REG_POWCNT.modify(|v| v & !(mask as u16) | (value & mask) as u16);
}

#[doc(alias = "pmPowerOn")]
pub fn power_on(mask: u32) {
    set_control(mask, mask);
}

#[doc(alias = "pmPowerOff")]
pub fn power_off(mask: u32) {
    set_control(mask, 0);
}

/// Whether the program should end.
///
/// This is the case after the power button of the DSi was pressed, after L, R, Start and Select
/// were held together, after either processor called [`exit`], and after [`prepare_to_reset`].
/// The DSi turns off about a second later if the button stays pressed.
#[doc(alias = "pmShouldReset")]
pub fn should_reset() -> bool {
    STATE.with(|s| s.reset_asserted || s.reset_prepared)
}

/// Makes [`should_reset`] return `true` on this processor.
#[doc(alias = "pmPrepareToReset")]
pub fn prepare_to_reset() {
    STATE.with(|s| s.reset_prepared = true);
}

#[doc(alias = "pmIsSleepAllowed")]
pub fn is_sleep_allowed() -> bool {
    STATE.with(|s| s.sleep_allowed)
}

/// Allows or forbids that closing the console puts it to sleep.
#[doc(alias = "pmSetSleepAllowed")]
pub fn set_sleep_allowed(allowed: bool) {
    STATE.with(|s| {
        #[cfg(not(target_feature = "v5te"))]
        if s.sleep_allowed != allowed {
            s.hinge_frames = arm7::HINGE_FRAMES - 1;
        }
        s.sleep_allowed = allowed;
    });
}

/// Whether [`exit`] starts another program instead of turning the console off.
///
/// That is the case if a loader left its return code in memory, or if `pm_chainload_flag` of
/// [`EXTRA_INFO`] is set. There, 1 starts the program whose header is in [`APP_NDS_HEADER`], and 2
/// switches a DS or DS Lite to GBA mode.
#[doc(alias = "pmHasResetJumpTarget")]
pub fn has_jump_target() -> bool {
    shared_field!(EXTRA_INFO, pm_chainload_flag).read() != 0
        || shared_field!(BOOTSTUB, magic).read() == ENV_NDS_BOOTSTUB_MAGIC
}

#[doc(alias = "pmClearResetJumpTarget")]
pub fn clear_jump_target() {
    shared_field!(EXTRA_INFO, pm_chainload_flag).write(0);
    shared_field!(BOOTSTUB, magic).write(0);
}

/// Handles sleep mode and returns whether the program should go on. Call this once per frame.
///
/// ```ignore
/// while pm::main_loop() {
///     thread::wait_vblank();
/// }
/// ```
#[doc(alias = "pmMainLoop")]
pub fn main_loop() -> bool {
    let allowed = is_sleep_allowed();
    #[cfg(not(target_feature = "v5te"))]
    if allowed {
        arm7::watch_hinge();
    }
    if STATE.with(|s| core::mem::take(&mut s.sleep_ordered)) {
        if allowed {
            enter_sleep();
        } else if cfg!(not(target_feature = "v5te")) {
            // The ARM9 already sleeps.
            send(PmMsgType::Wakeup);
        }
    }
    !should_reset()
}

/// Puts the console to sleep until it is opened. Both processors have to call this, which
/// [`main_loop`] does.
#[doc(alias = "pmEnterSleep")]
pub fn enter_sleep() {
    call_event_handlers(PmEvent::OnSleep);
    cpu::sleep();
    call_event_handlers(PmEvent::OnWakeup);
    #[cfg(not(target_feature = "v5te"))]
    send(PmMsgType::Wakeup);
}

/// Sets a function that [`exit`] calls first when the code is not 0.
#[doc(alias = "systemErrorExit")]
pub fn set_error_exit(f: Option<fn(i32)>) {
    STATE.with(|s| s.error_exit = f);
}

/// Ends the program on both processors, and starts the next one if there is one.
///
/// Otherwise, the DS turns off and the DSi restarts.
pub fn exit(code: i32) -> ! {
    if code != 0
        && let Some(error_exit) = STATE.with(|s| s.error_exit)
    {
        error_exit(code);
    }
    pxi::send(Channel::Reset, ResetMsg::new(ResetMsgType::Reset).0);
    while !STATE.with(|s| s.reset_asserted) {
        thread::sleep_us(1000);
    }
    call_event_handlers(PmEvent::OnReset);
    cpu::finish()
}

fn wait_sync(value: u32) {
    while pxi_sync_recv(REG_PXI_SYNC.read().into()) != value {}
}

fn send_sync(value: u32) {
    REG_PXI_SYNC.write(pxi_sync_send(value) as u16);
}

#[cfg(target_feature = "v5te")]
mod arm9 {
    use super::*;
    use crate::sync::Mutex;
    use calico_abi::irq::{IRQ_PXI_RECV, IRQ_TIMER2};
    use calico_hw::{cache, cp15};

    pub(super) fn init() {}

    pub(super) fn serve(kind: PmMsgType, _imm: u32) {
        if kind == PmMsgType::Wakeup {
            STATE.with(|s| s.awake = true);
        }
    }

    /// Sets a function that [`exit`] calls right before the program ends.
    #[doc(alias = "systemUserExit")]
    pub fn set_user_exit(f: Option<fn()>) {
        STATE.with(|s| s.user_exit = f);
    }

    /// Exchanges what the two LCDs show.
    #[doc(alias = "pmGfxLcdSwap")]
    pub fn swap_lcds() {
        let _guard = IrqGuard::new();
        REG_POWCNT.modify(|v| v ^ POWCNT_LCD_SWAP as u16);
    }

    #[doc(alias = "pmGfxSetLcdLayout")]
    pub fn set_lcd_layout(layout: PmLcdLayout) {
        let swap = if layout == PmLcdLayout::BottomIsA { 0 } else { POWCNT_LCD_SWAP as u16 };
        let _guard = IrqGuard::new();
        REG_POWCNT.modify(|v| v & !(POWCNT_LCD_SWAP as u16) | swap);
    }

    pub(super) fn sleep() {
        let guard = IrqGuard::new();
        let enabled = irq::enabled();
        irq::replace_enabled(enabled & (IRQ_PXI_RECV | IRQ_TIMER2));
        let powcnt = REG_POWCNT.read();
        if u32::from(powcnt) & POWCNT_LCD != 0 {
            REG_POWCNT.write(powcnt & !(POWCNT_LCD as u16));
        }
        STATE.with(|s| s.awake = false);
        drop(guard);

        send(PmMsgType::Sleep);
        while !calico_hw::cpu::without_irqs(|| {
            let awake = STATE.with(|s| s.awake);
            if !awake {
                // Interrupts end this even while they are masked.
                cp15::wait_for_irq();
            }
            awake
        }) {}

        REG_POWCNT.write(powcnt);
        irq::replace_enabled(enabled);
    }

    pub(super) fn finish() -> ! {
        if let Some(user_exit) = STATE.with(|s| s.user_exit) {
            user_exit();
        }
        let _psr = IrqGuard::new();
        let _ime = ControllerGuard::new();
        if !has_jump_target() {
            // The ARM7 turns the console off or restarts it.
            loop {
                core::hint::spin_loop();
            }
        }
        cache::dcache_flush_all();
        let chainload_flag = shared_field!(EXTRA_INFO, pm_chainload_flag).read();
        if chainload_flag != 0 {
            wait_sync(1);
            send_sync(1);
            wait_sync(0);
            send_sync(0);
        }
        let entry = match chainload_flag {
            0 => shared_field!(BOOTSTUB, arm9_entrypoint).read(),
            1 => shared_field!(APP_NDS_HEADER, arm9_entrypoint).read(),
            // The ARM9 does not run in GBA mode.
            _ => loop {
                cp15::wait_for_irq();
            },
        };
        // SAFETY: interrupts are masked, the data cache is flushed, and the program or loader that
        // set the jump target vouches for its entry point.
        #[allow(unsafe_code)]
        unsafe {
            chainload::jump(entry)
        }
    }

    fn request(kind: PmMsgType, imm: u32) -> u32 {
        pxi::send_and_receive(Channel::Power, PmMsg::new(kind, imm).0)
    }

    /// Battery level from 0 to 15, see [`pm_batt_level`] and [`PM_BATT_CHARGING`].
    ///
    /// Consoles in DS mode only tell 3 (low) from 15.
    #[doc(alias = "pmGetBatteryState")]
    pub fn battery_state() -> u32 {
        request(PmMsgType::GetBatteryState, 0)
    }

    /// Only the DS and DS Lite can change the LED.
    #[doc(alias = "pmSetPowerLed")]
    pub fn set_power_led(mode: PmLedMode) {
        request(PmMsgType::SetPowerLed, mode as u32);
    }

    /// Switches the microphone amplifier. The gain counts in steps of 0.5 dB in DSi mode.
    #[doc(alias = "pmMicSetAmp")]
    pub fn set_mic_amp(enable: bool, gain: u32) {
        let gain = gain.min(PM_MIC_GAIN_MAX);
        request(PmMsgType::MicSetAmp, gain | u32::from(enable) << 8);
    }

    #[repr(C, align(32))]
    struct Bounce([u8; 256]);
    static BOUNCE: Mutex<Bounce> = Mutex::new(Bounce([0; 256]));

    /// Reads the memory with the firmware and the user settings. Returns `false` on failure.
    #[doc(alias = "pmReadNvram")]
    pub fn read_nvram(data: &mut [u8], addr: u32) -> bool {
        // The ARM7 cannot reach the DTCM, where `data` may be, and must not share cache lines with
        // other data.
        let mut bounce = BOUNCE.lock();
        let mut addr = addr;
        for chunk in data.chunks_mut(256) {
            let buffer = (&raw mut bounce.0).cast::<u8>();
            cache::dcache_flush(buffer, 256);
            let args = [buffer as usize as u32, addr, chunk.len() as u32];
            let msg = PmMsg::new(PmMsgType::ReadNvram, 0).0 as u16;
            if pxi::send_with_data_and_receive(Channel::Power, msg, &args) == 0 {
                return false;
            }
            chunk.copy_from_slice(&bounce.0[..chunk.len()]);
            addr += chunk.len() as u32;
        }
        true
    }
}

#[cfg(not(target_feature = "v5te"))]
mod arm7 {
    use super::*;
    use crate::{
        codec, gpio,
        i2c::{self, I2cDevice},
        keypad::{self, *},
        lcd, mcu, nvram, pmic,
        scfg::{self, MbkMapSize, mbk_make_mapping},
        spi, system,
    };
    use calico_abi::{
        env::EnvConsoleType,
        gpio::GpioWlModule,
        irq::{IRQ_KEYPAD, arm7::IRQ_HINGE},
        mcu::*,
        mm::{arm7::MM_A7WRAM, *},
        pmic::*,
        pxi::PXI_CNT_RECV_EMPTY,
    };
    use calico_hw::{
        bios,
        chainload::WramMapping,
        mem::APP_TWL_HEADER,
        regs::{REG_KEYCNT, REG_PXI_CNT, REG_PXI_RECV},
    };

    /// Frames that the console has to be closed for before it sleeps.
    pub(super) const HINGE_FRAMES: u8 = 20;

    pub(super) fn init() {
        let keys = KEY_SELECT | KEY_START | KEY_R | KEY_L;
        REG_KEYCNT.write((keys | KEYCNT_IRQ_ENABLE | KEYCNT_IRQ_AND) as u16);
        irq::set(IRQ_KEYPAD, prepare_to_reset);
        irq::enable(IRQ_KEYPAD);

        // The previous program may have left the wireless hardware on.
        power_off(POWCNT_WL_MITSUMI);

        if system::is_dsi_mode() {
            mcu::init();
            // Holding the power button has to work even when the program hangs. The program sees
            // the start of the press before that and can save its data.
            let shutdown = MCU_IRQ_PWRBTN_SHUTDOWN | MCU_IRQ_BATTERY_EMPTY;
            mcu::set_handler(shutdown, Some(|_| mcu::shut_down()));
            mcu::set_handler(MCU_IRQ_PWRBTN_BEGIN, Some(|_| prepare_to_reset()));
            mcu::start(0).expect("power management already runs");

            // Sleeping with the Atheros module active can turn the console off.
            gpio::select_wireless(GpioWlModule::Mitsumi);
        }
        set_power_led(PmLedMode::Steady);
    }

    #[cold]
    #[inline(never)]
    #[allow(unsafe_code)]
    pub(super) fn serve(kind: PmMsgType, imm: u32) {
        let reply = match kind {
            PmMsgType::GetBatteryState => battery_state(),
            PmMsgType::ReadNvram => {
                let [data, addr, len] = core::array::from_fn(|_| MAILBOX.recv());
                // SAFETY: the ARM9 sends a buffer that it does not use until the reply.
                let data = unsafe {
                    core::slice::from_raw_parts_mut(data as usize as *mut u8, len as usize)
                };
                nvram::read(&mut spi::lock(), data, addr);
                1
            }
            PmMsgType::MicSetAmp => {
                set_mic_amp(imm >> 8 & 1 != 0, imm & 0xff);
                0
            }
            PmMsgType::SetPowerLed => {
                set_led_bits(imm);
                0
            }
            PmMsgType::SetMcPower => {
                (system::is_dsi_mode() && scfg::set_card_power(imm & 1 != 0)).into()
            }
            PmMsgType::Sleep | PmMsgType::Wakeup => return,
        };
        pxi::reply(Channel::Power, reply);
    }

    pub(super) fn watch_hinge() {
        let closed = u32::from(keypad::ext_state()) & KEY_HINGE != 0;
        let sleep = STATE.with(|s| {
            if !closed {
                s.hinge_frames = 0;
            } else if s.hinge_frames < HINGE_FRAMES {
                s.hinge_frames += 1;
            }
            let sleep = s.hinge_frames == HINGE_FRAMES;
            if sleep {
                // Order this only once until the console is opened.
                s.hinge_frames = u8::MAX;
            }
            sleep
        });
        if sleep {
            send(PmMsgType::Sleep);
        }
    }

    pub(super) fn sleep() {
        let i2c = system::is_dsi_mode().then(i2c::lock);
        let mut spi = spi::lock();
        let (enabled, enabled2) = calico_hw::cpu::without_irqs(|| {
            (irq::replace_enabled(IRQ_HINGE), irq::second::replace_enabled(0))
        });
        let control = pmic::read(&mut spi, PmicRegister::Control);
        pmic::write(&mut spi, PmicRegister::Control, PMIC_CTRL_LED_BLINK_SLOW as u8);

        bios::sleep();

        calico_hw::cpu::without_irqs(|| {
            irq::replace_enabled(enabled);
            irq::second::replace_enabled(enabled2);
        });
        pmic::write(&mut spi, PmicRegister::Control, control);
        drop(spi);
        drop(i2c);
        crate::rtc::resync_time();
    }

    #[allow(unsafe_code)]
    pub(super) fn finish() -> ! {
        if system::is_dsi_mode() {
            // The controller is still finding out how long the button is pressed. A long press
            // turns the console off.
            while mcu::power_button() == McuPwrBtnState::Begin {
                thread::sleep_us(1000);
            }
        }
        if !has_jump_target() {
            if system::is_dsi_mode() {
                mcu::reset();
            }
            pmic::shut_down();
        }

        let _psr = IrqGuard::new();
        let _ime = ControllerGuard::new();
        send_sync(1);
        wait_sync(1);
        send_sync(0);
        wait_sync(0);
        while REG_PXI_CNT.read() & PXI_CNT_RECV_EMPTY == 0 {
            REG_PXI_RECV.read();
        }

        let entry = shared_field!(APP_NDS_HEADER, arm7_entrypoint).read();
        let mapping = system::is_dsi_mode().then(WramMapping::current);
        match shared_field!(EXTRA_INFO, pm_chainload_flag).read() {
            0 => {
                // Hybrid programs expect WRAM A here, and so does the loader.
                let mapping = mapping.map(|m| {
                    let end = MM_TWLWRAM_MAP + MM_TWLWRAM_BANK_SZ;
                    let map_a = mbk_make_mapping(MM_TWLWRAM_MAP, end, MbkMapSize::Kb256);
                    WramMapping { maps: [map_a, m.maps[1], m.maps[2]], ..m }
                });
                // SAFETY: interrupts are masked, and the loader that left the return code vouches
                // for its entry point.
                unsafe {
                    chainload::jump(
                        core::ptr::null_mut(),
                        core::ptr::null(),
                        0,
                        mapping.as_ref(),
                        entry,
                    )
                }
            }
            1 => {
                let dst = shared_field!(APP_NDS_HEADER, arm7_ram_address).read();
                let size = shared_field!(APP_NDS_HEADER, arm7_size).read();
                let words = if (MM_A7WRAM..MM_IO).contains(&dst) { size.div_ceil(4) } else { 0 };
                let src = MM_MAINRAM + MM_MAINRAM_SZ_NTR - 512 * 1024;
                let mapping = mapping.map(|_| {
                    let header = APP_TWL_HEADER;
                    WramMapping {
                        slot_write_protect: shared_field!(header, mbk_slotwrprot_wramcnt).read()
                            & 0xff_ffff,
                        maps: shared_field!(header, arm7_mbk_map_settings).read(),
                    }
                });
                // SAFETY: interrupts are masked, and the program that prepared the next one
                // vouches for its header.
                unsafe {
                    chainload::jump(
                        dst as usize as *mut u32,
                        src as usize as *const u32,
                        words as usize,
                        mapping.as_ref(),
                        entry,
                    )
                }
            }
            _ => {
                while lcd::vcount() != 200 {}
                bios::custom_halt(0x40)
            }
        }
    }

    /// Battery level from 0 to 15, see [`pm_batt_level`] and [`PM_BATT_CHARGING`].
    ///
    /// Consoles in DS mode only tell 3 (low) from 15.
    #[doc(alias = "pmGetBatteryState")]
    pub fn battery_state() -> u32 {
        if system::is_dsi_mode() {
            let state = i2c::lock().read(I2cDevice::MCU, McuRegister::BatteryState as u8);
            return state.unwrap_or(0xff).into();
        }
        let mut bus = spi::lock();
        let mut read = |reg| u32::from(pmic::read(&mut bus, reg));
        let low = read(PmicRegister::BatteryStatus) & PMIC_BATT_STAT_LOW != 0;
        let level = if low { 3 } else { 15 };
        let console = shared_field!(EXTRA_INFO, nvram_console_type).read();
        let charging = u32::from(console) & EnvConsoleType::DSLite as u32 != 0
            && read(PmicRegister::BacklightLevel) & PMIC_BL_CHARGER_DETECTED != 0;
        if charging { level | PM_BATT_CHARGING } else { level }
    }

    fn update_control(clear: u32, set: u32) {
        let mut bus = spi::lock();
        let old = pmic::read(&mut bus, PmicRegister::Control);
        pmic::write(&mut bus, PmicRegister::Control, old & !(clear as u8) | set as u8);
    }

    fn set_led_bits(mode: u32) {
        update_control(PMIC_CTRL_LED_MASK, (mode & 3) << 4);
    }

    /// Only the DS and DS Lite can change the LED.
    #[doc(alias = "pmSetPowerLed")]
    pub fn set_power_led(mode: PmLedMode) {
        set_led_bits(mode as u32);
    }

    /// Switches the amplifier of the speakers. This has no effect while the sound chip runs in DSi
    /// mode.
    #[doc(alias = "pmSoundSetAmpPower")]
    pub fn set_sound_amp(enable: bool) {
        if codec::is_dsi_mode() {
            return;
        }
        if enable {
            update_control(PMIC_CTRL_SOUND_MUTE, PMIC_CTRL_SOUND_ENABLE);
        } else {
            update_control(PMIC_CTRL_SOUND_ENABLE, PMIC_CTRL_SOUND_MUTE);
        }
    }

    /// Switches the microphone amplifier. The gain counts in steps of 0.5 dB in DSi mode.
    #[doc(alias = "pmMicSetAmp")]
    pub fn set_mic_amp(enable: bool, gain: u32) {
        let gain = gain.min(PM_MIC_GAIN_MAX);
        let mut bus = spi::lock();
        if codec::is_dsi_mode() {
            // It is in DSi mode, so this cannot fail.
            let _ = codec::set_mic_amp(bus, enable, gain as u8);
            return;
        }
        pmic::write(&mut bus, PmicRegister::MicAmpControl, enable.into());
        if enable {
            pmic::write(&mut bus, PmicRegister::MicAmpGain, pmic_mic_gain(gain) as u8);
        }
    }

    /// Reads the memory with the firmware and the user settings.
    #[doc(alias = "pmReadNvram")]
    pub fn read_nvram(data: &mut [u8], addr: u32) -> bool {
        nvram::read(&mut spi::lock(), data, addr);
        true
    }
}
