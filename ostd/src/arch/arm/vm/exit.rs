// SPDX-License-Identifier: MPL-2.0

//! Guest exits from EL2.

/// A trap from guest EL1 that needs handling by the kernel client.
#[derive(Clone, Copy, Debug)]
pub enum GuestExitInfo {
    /// A stage-2 translation fault (`ESR_EL2.EC` = 0x24/0x25).
    Stage2Abort {
        /// The raw `ESR_EL2` value.
        esr: u64,
        /// The faulting guest virtual address from `FAR_EL2`.
        far: u64,
        /// The faulting intermediate physical address from `HPFAR_EL2`.
        hpfar: u64,
    },
    /// A hypervisor call (`HVC`) from the guest.
    Hvc {
        /// The immediate operand of the `HVC` instruction.
        imm: u16,
    },
    /// A trapped system-register access.
    TrappedSysreg {
        /// The raw `ESR_EL2` value.
        esr: u64,
    },
    /// A trapped WFI/WFE instruction.
    Wfi,
    /// A host physical interrupt taken while the guest was running.
    HostIrq,
}

/// Decodes the exception class of `ESR_EL2` into a guest exit.
///
/// Returns `None` for exceptions that OSTD handles internally.
pub fn decode_esr_el2(esr: u64) -> Option<GuestExitInfo> {
    const EC_HVC: u64 = 0x16;
    const EC_STAGE2_ABORT_LOW: u64 = 0x24;
    const EC_STAGE2_ABORT_HIGH: u64 = 0x25;
    const EC_TRAP_SYSREG_LOW: u64 = 0x18;
    const EC_TRAP_SYSREG_HIGH: u64 = 0x19;
    const EC_WFI: u64 = 0x3d;

    match (esr >> 26) & 0x3f {
        EC_HVC => Some(GuestExitInfo::Hvc {
            imm: (esr & 0xffff) as u16,
        }),
        EC_STAGE2_ABORT_LOW | EC_STAGE2_ABORT_HIGH => Some(GuestExitInfo::Stage2Abort {
            esr,
            far: 0,
            hpfar: 0,
        }),
        EC_TRAP_SYSREG_LOW | EC_TRAP_SYSREG_HIGH => Some(GuestExitInfo::TrappedSysreg { esr }),
        EC_WFI => Some(GuestExitInfo::Wfi),
        _ => None,
    }
}
