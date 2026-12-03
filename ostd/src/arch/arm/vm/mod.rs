// SPDX-License-Identifier: MPL-2.0

//! Hardware virtualization support for AArch64 (VHE only).

mod context;
mod exit;
pub(crate) mod guest_mode;
pub(crate) mod memory;
mod types;

pub use self::{
    context::GuestContext,
    exit::{GuestExitInfo, decode_esr_el2},
    types::{GuestInterrupt, GuestTimerInstant, HostSysregs, VcpuArchState},
};

pub(crate) fn init() {
    if !crate::arch::boot::vhe::has_vhe() {
        return;
    }
    // The EL2 baseline (HCR, GIC, timers) is established in later tasks.
}
