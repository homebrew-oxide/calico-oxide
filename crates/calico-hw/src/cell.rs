// SPDX-License-Identifier: ZPL-2.1
// SPDX-FileCopyrightText: Copyright fincs, devkitPro
//! State shared between threads and interrupt handlers.

use crate::cpu::IrqGuard;
use core::cell::RefCell;

/// Value that is only used while interrupts are masked.
pub struct IrqCell<T: ?Sized>(RefCell<T>);

// SAFETY: each processor has a single core, and `with` masks interrupts, so nothing else runs
// during an access. If the closure blocks, another thread finds the `RefCell` borrowed and panics.
unsafe impl<T: Send + ?Sized> Sync for IrqCell<T> {}

impl<T> IrqCell<T> {
    pub const fn new(value: T) -> Self {
        Self(RefCell::new(value))
    }
}

impl<T: ?Sized> IrqCell<T> {
    /// Runs `f` on the value.
    ///
    /// # Panics
    ///
    /// Panics if the value is already in use by a caller further up.
    #[inline]
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let _guard = IrqGuard::new();
        f(&mut self.0.borrow_mut())
    }
}
