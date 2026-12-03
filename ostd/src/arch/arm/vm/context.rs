// SPDX-License-Identifier: MPL-2.0

use crate::{arch::vm::VcpuArchState, prelude::*};

/// The guest-visible architectural state of an AArch64 vCPU.
///
/// This context must be dropped outside [atomic mode](crate::task::atomic_mode).
pub struct GuestContext {
    arch: VcpuArchState,
}

impl GuestContext {
    /// Creates a guest vCPU context with zero-initialized register state.
    ///
    /// # Panics
    ///
    /// Panics if called in [atomic mode](crate::task::atomic_mode).
    pub fn new() -> Result<Self> {
        Ok(Self {
            arch: VcpuArchState::default(),
        })
    }

    /// Returns the guest architectural state.
    pub fn arch(&self) -> &VcpuArchState {
        &self.arch
    }

    /// Returns a mutable reference to the guest architectural state.
    pub fn arch_mut(&mut self) -> &mut VcpuArchState {
        &mut self.arch
    }

    pub(super) fn arch_state(&mut self) -> &mut VcpuArchState {
        &mut self.arch
    }
}
