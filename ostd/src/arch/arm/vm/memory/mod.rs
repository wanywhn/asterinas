// SPDX-License-Identifier: MPL-2.0

//! Architecture-specific guest physical memory support.

mod stage2;

pub(crate) use stage2::{PageTableEntry, PagingConsts};

use crate::{
    mm::{Frame, frame::meta::AnyFrameMeta},
    prelude::*,
    smp::PendingIpis,
    sync::RcuDrop,
};

/// `HCR_EL2` value for a VHE host: `RW | TGE | E2H`.
///
/// See Linux `HCR_HOST_VHE_FLAGS` in `arch/arm64/include/asm/kvm_arm.h`.
pub(crate) const HOST_VHE_FLAGS: u64 = (1 << 31) | (1 << 27) | (1 << 34);
const HCR_TGE: u64 = 1 << 27;

/// Architecture-specific state of a guest physical memory space.
pub(crate) struct ArchGuestPhysMemSpace;

impl ArchGuestPhysMemSpace {
    /// Creates the architecture-specific state of a guest physical memory space.
    pub(crate) fn new() -> Result<Self> {
        Ok(Self)
    }

    /// Invalidates all stage-2 translations.
    ///
    /// Under VHE, TLB maintenance instructions target the EL2/EL0 regime by
    /// default. Following Linux `vhe/tlb.c`, we temporarily clear `HCR_EL2.TGE`
    /// so the invalidation reaches the guest's EL1&0 regime, then restore the
    /// host's VHE configuration.
    ///
    /// The frames are retained by the caller until this method returns; with
    /// `-smp 1` the local flush is synchronous, so no IPI is needed.
    pub(crate) fn invalidate(&self, _frames: &[RcuDrop<Frame<dyn AnyFrameMeta>>]) -> PendingIpis {
        // SAFETY:
        // 1. `hcr_el2` is only accessed at EL2 (the VHE scheme guarantees this).
        // 2. TGE is restored before returning, so host translation is unaffected.
        unsafe {
            core::arch::asm!(
                "mrs {hcr}, hcr_el2",
                "bic {hcr}, {hcr}, {tge}",
                "msr hcr_el2, {hcr}",
                "isb",
                "tlbi vmalls12e1is",
                "dsb ish",
                "msr hcr_el2, {host}",
                "isb",
                hcr = out(reg) _,
                tge = in(reg) HCR_TGE,
                host = in(reg) HOST_VHE_FLAGS,
                options(nostack)
            );
        }
        PendingIpis::new_empty()
    }
}
