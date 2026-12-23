// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! Touch screen.
//!
//! The ARM7 measures the position. Its server publishes it once per frame, and the ARM9 reads that.

pub use calico_abi::touch::TouchData;

#[cfg(not(target_feature = "v5te"))]
pub use arm7::*;
#[cfg(target_feature = "v5te")]
pub use arm9::read;

#[cfg(target_feature = "v5te")]
mod arm9 {
    use super::TouchData;
    use calico_abi::env::{TOUCH_BUF, TOUCH_VALID};
    use calico_hw::{mem::TRANSFER, shared_field};

    /// Current position, or `None` while nothing touches the screen.
    #[doc(alias = "touchRead")]
    pub fn read() -> Option<TouchData> {
        let state = shared_field!(TRANSFER, touch_state);
        loop {
            let before = state.read();
            let data = shared_field!(TRANSFER, touch_data[(before & TOUCH_BUF) as usize]).read();
            // The ARM7 may have published twice and reused the buffer meanwhile.
            if state.read() == before {
                let [px, py, rawx, rawy] = data;
                return (before & TOUCH_VALID != 0).then_some(TouchData { px, py, rawx, rawy });
            }
        }
    }
}

#[cfg(not(target_feature = "v5te"))]
mod arm7 {
    use super::TouchData;
    use crate::{
        codec, lcd, spi,
        sync::Mutex,
        thread::{self, SpawnError, Stack},
        tsc,
    };
    use calico_abi::{
        env::{TOUCH_BUF, TOUCH_VALID},
        irq::IRQ_VCOUNT,
        touch::{Calibration, Filter},
    };
    use calico_hw::{
        irq,
        mem::{TRANSFER, USER_SETTINGS},
        shared_field,
    };

    static STATE: Mutex<(Option<Calibration>, Filter)> = Mutex::new((None, Filter::new()));
    static STACK: Stack<0x400> = Stack::new();

    /// Loads the calibration and starts the touch screen controller.
    #[doc(alias = "touchInit")]
    #[cold]
    #[inline(never)]
    pub fn init() {
        load_calibration();
        let mut bus = spi::lock();
        if codec::init_touch(&mut bus).is_err() {
            tsc::init(&mut bus);
        }
    }

    /// Takes the calibration from the user settings, see
    /// [`read_nvram_settings`](crate::env::read_nvram_settings).
    #[doc(alias = "touchLoadCalibration")]
    pub fn load_calibration() {
        STATE.lock().0 = Some(Calibration::new(&shared_field!(USER_SETTINGS, touch_calib).read()));
    }

    /// Measures the position. Returns `None` while nothing touches the screen, and before the
    /// calibration is loaded.
    #[doc(alias = "touchRead")]
    pub fn read() -> Option<TouchData> {
        let (calibration, filter) = &mut *STATE.lock();
        let mut bus = spi::lock();
        let (result, point, max_diff) = if codec::is_dsi_mode() {
            codec::read_touch(&mut bus, filter.threshold())
        } else {
            tsc::read_touch(&mut bus, filter.threshold())
        };
        drop(bus);
        let point = filter.update(result, point, max_diff)?;
        Some(calibration.as_ref()?.apply(point))
    }

    fn publish(touch: Option<TouchData>) {
        let shared = shared_field!(TRANSFER, touch_state);
        let mut state = shared.read() ^ TOUCH_BUF;
        if let Some(TouchData { px, py, rawx, rawy }) = touch {
            state |= TOUCH_VALID;
            let buffer = shared_field!(TRANSFER, touch_data[(state & TOUCH_BUF) as usize]);
            buffer.write([px, py, rawx, rawy]);
        } else {
            state &= !TOUCH_VALID;
        }
        shared.write(state);
    }

    /// Starts a thread that publishes the position for the ARM9 when the LCD reaches `line`.
    #[doc(alias = "touchStartServer")]
    #[cold]
    #[inline(never)]
    pub fn start_server(line: u32, prio: u8) -> Result<(), SpawnError> {
        let serve = move || {
            lcd::set_vcount_compare(Some(line));
            irq::enable(IRQ_VCOUNT);
            loop {
                thread::wait_irq(false, IRQ_VCOUNT);
                publish(read());
            }
        };
        thread::spawn(&STACK, prio, serve).map(drop)
    }
}
