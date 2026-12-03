// SPDX-License-Identifier: MPL-2.0

//! Helpers for detecting the exception level and VHE support.

/// Returns the current exception level (`CurrentEL[3:2]`).
pub(crate) fn current_el() -> u8 {
    let el: u64;
    // SAFETY: reading a system register has no side effects.
    unsafe { core::arch::asm!("mrs {el}, currentel", el = out(reg) el) };
    ((el >> 2) & 0x3) as u8
}

/// Returns whether the CPU implements the Virtual Host Extensions.
///
/// VHE is reported by `ID_AA64MMFR1_EL1.VH`, bits [7:4]. A nonzero value
/// means the hardware supports `HCR_EL2.E2H` (ARMv8.1+).
pub(crate) fn has_vhe() -> bool {
    let mmfr1: u64;
    // SAFETY: reading an ID register has no side effects.
    unsafe { core::arch::asm!("mrs {r}, id_aa64mmfr1_el1", r = out(reg) mmfr1) };
    ((mmfr1 >> 4) & 0xf) != 0
}

#[cfg(ktest)]
use crate::prelude::ktest;

#[cfg(ktest)]
#[ktest]
fn vhe_is_enabled() {
    assert_eq!(current_el(), 2, "the VHE scheme boots at EL2");
    assert!(has_vhe(), "QEMU `-cpu max` must implement VHE");

    let hcr: u64;
    // SAFETY: reading a system register has no side effects.
    unsafe { core::arch::asm!("mrs {r}, hcr_el2", r = out(reg) hcr) };
    assert_ne!(hcr & (1 << 34), 0, "HCR_EL2.E2H must be set");
    assert_ne!(hcr & (1 << 27), 0, "HCR_EL2.TGE must be set");
    assert_ne!(hcr & (1 << 31), 0, "HCR_EL2.RW must be set");
}
