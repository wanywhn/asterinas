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

    // Stage-2 control registers. VTCR_EL2 is not aliased by VHE, so these
    // writes configure the second-stage translation regime directly.
    //   T0SZ = 16        -> 48-bit IPA
    //   SL0  = 2         -> four-level walk (leaf at level 1)
    //   IRGN0/ORGN0 = 1  -> write-back write-allocate
    //   SH0  = 3         -> inner shareable
    //   TG0  = 2         -> 4 KiB pages
    //   PS   = 5         -> 48-bit physical address
    //   RES1             -> bit 31 must be one (VTCR_EL2_RES1 in Linux).
    let vtcr: u64 = (1 << 31)
        | 16
        | (0b10 << 6)
        | (0b01 << 8)
        | (0b01 << 10)
        | (0b11 << 12)
        | (0b10 << 14)
        | (0b101 << 16);
    // SAFETY: called once on the BSP at EL2 after the kernel page table is active.
    unsafe {
        core::arch::asm!(
            "msr vttbr_el2, {zero}",
            "msr vtcr_el2, {vtcr}",
            "isb",
            zero = in(reg) 0_u64,
            vtcr = in(reg) vtcr,
            options(nostack)
        );
    }
}
