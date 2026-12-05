// SPDX-License-Identifier: MPL-2.0

use core::arch::{asm, global_asm};

use super::{GuestContext, GuestExitInfo, VcpuArchState};
use crate::{
    Error,
    arch::{boot::vhe, trap::TrapFrame},
    irq,
    prelude::*,
    vm::{GuestModeHooks, GuestPhysMemSpace},
};

global_asm!(include_str!("world_switch.S"));

unsafe extern "C" {
    static mut GUEST_CTX: *mut VcpuArchState;
    fn vcpu_enter(ctx: *mut VcpuArchState);
}

/// The most recent guest exit syndrome, written by `handle_guest_exit`.
static mut LAST_EXIT_ESR: u64 = 0;

/// Host VHE flags from Linux `HCR_HOST_VHE_FLAGS`: RW | TGE | E2H.
const HOST_VHE_FLAGS: u64 = (1 << 31) | (1 << 27) | (1 << 34);

/// Guest flags: `HCR_GUEST_FLAGS | HCR_E2H` (Linux `vcpu_reset_hcr`).
///
/// E2H stays set (no hyp idmap needed); TGE is cleared so the guest kernel
/// handles its own exceptions. VM enables stage-2 translation. The trap bits
/// route HVC, WFI and system-register accesses to EL2.
const GUEST_HCR_FLAGS: u64 = (1 << 31) // RW
    | (1 << 34) // E2H
    | (1 << 0) // VM
    | (1 << 19) // TSC
    | (1 << 22) // TSW
    | (1 << 14) // TWE
    | (1 << 13) // TWI
    | (1 << 5) // AMO
    | (1 << 4) // IMO
    | (1 << 3); // FMO

/// An execution object that keeps the host in VHE mode.
pub(crate) struct ArchGuestMode;

impl ArchGuestMode {
    /// Creates a guest execution object without entering a guest.
    pub(crate) fn new() -> Result<Self> {
        if !vhe::has_vhe() {
            return Err(Error::AccessDenied);
        }
        Ok(Self)
    }

    /// Attempts one guest entry and returns an exit that needs higher-level handling.
    ///
    /// # Panics
    ///
    /// Local IRQs must be enabled.
    pub(crate) fn execute_once<H: GuestModeHooks + ?Sized>(
        &self,
        context: &mut GuestContext,
        guest_mem: &GuestPhysMemSpace,
        hooks: &H,
    ) -> Result<Option<GuestExitInfo>> {
        let irq_guard = irq::disable_local();
        hooks.pre_guest_run(context.arch_mut(), &irq_guard);

        let state = context.arch_state() as *mut VcpuArchState;
        // SAFETY: The state is exclusively borrowed by this call and no other
        // CPU touches it (the VHE scheme runs with `-smp 1`).
        unsafe {
            // Host EL2 registers (aliased by `_EL1` names) stay untouched.
            // Guest EL1 registers must use the `_EL12` forms under E2H=1.
            // Raw encodings: LLVM's assembler does not accept the `_EL12`
            // aliases. Values come from Linux `arch/arm64/include/asm/sysreg.h`.
            asm!(
                "msr s3_5_c1_c0_0, {sctlr}",  // SCTLR_EL12
                "msr s3_5_c2_c0_0, {ttbr0}",  // TTBR0_EL12
                "msr s3_5_c2_c0_1, {ttbr1}",  // TTBR1_EL12
                "msr s3_5_c2_c0_2, {tcr}",    // TCR_EL12
                // MAIR_EL12/VBAR_EL12 are not yet programmed: the minimal
                // guest runs without its own MMU or EL1 exception vectors.
                "msr sp_el1, {sp}",
                "msr elr_el1, {elr}",
                "msr spsr_el1, {spsr}",
                "msr vttbr_el2, {vttbr}",
                "msr hcr_el2, {hcr}",
                "isb",
                sctlr = in(reg) (*state).sctlr_el1,
                ttbr0 = in(reg) (*state).ttbr0_el1,
                ttbr1 = in(reg) (*state).ttbr1_el1,
                tcr = in(reg) (*state).tcr_el1,
                sp = in(reg) (*state).sp,
                elr = in(reg) (*state).pc,
                spsr = in(reg) (*state).pstate,
                vttbr = in(reg) guest_mem.root_paddr() as u64,
                hcr = in(reg) GUEST_HCR_FLAGS,
                options(nostack)
            );

            vcpu_enter(state);

            // Restore the host VHE view that the guest may have modified via
            // trapped system registers.
            asm!("msr hcr_el2, {hcr}", "isb", hcr = in(reg) HOST_VHE_FLAGS, options(nostack));
        }

        hooks.post_guest_run(context.arch_mut(), &irq_guard);
        drop(irq_guard);

        let esr = unsafe { LAST_EXIT_ESR };
        Ok(super::decode_esr_el2(esr))
    }
}

/// Saves a guest exit into the guest context. Called from `trap.S`.
///
/// # Safety
///
/// The trap frame must be valid and `GUEST_CTX` must point to the running vCPU.
#[unsafe(no_mangle)]
extern "C" fn handle_guest_exit(tf: &mut TrapFrame) {
    // SAFETY: `GUEST_CTX` is set by `vcpu_enter` and the trap is synchronous
    // with guest execution, so the pointer is live for this call.
    unsafe {
        let state = &mut *GUEST_CTX;
        state.x[0] = tf.general.x0 as u64;
        state.x[1] = tf.general.x1 as u64;
        state.x[2] = tf.general.x2 as u64;
        state.x[3] = tf.general.x3 as u64;
        state.x[4] = tf.general.x4 as u64;
        state.x[5] = tf.general.x5 as u64;
        state.x[6] = tf.general.x6 as u64;
        state.x[7] = tf.general.x7 as u64;
        state.x[8] = tf.general.x8 as u64;
        state.x[9] = tf.general.x9 as u64;
        state.x[10] = tf.general.x10 as u64;
        state.x[11] = tf.general.x11 as u64;
        state.x[12] = tf.general.x12 as u64;
        state.x[13] = tf.general.x13 as u64;
        state.x[14] = tf.general.x14 as u64;
        state.x[15] = tf.general.x15 as u64;
        state.x[16] = tf.general.x16 as u64;
        state.x[17] = tf.general.x17 as u64;
        state.x[18] = tf.general.x18 as u64;
        state.x[19] = tf.general.x19 as u64;
        state.x[20] = tf.general.x20 as u64;
        state.x[21] = tf.general.x21 as u64;
        state.x[22] = tf.general.x22 as u64;
        state.x[23] = tf.general.x23 as u64;
        state.x[24] = tf.general.x24 as u64;
        state.x[25] = tf.general.x25 as u64;
        state.x[26] = tf.general.x26 as u64;
        state.x[27] = tf.general.x27 as u64;
        state.x[28] = tf.general.x28 as u64;
        state.x[29] = tf.general.x29 as u64;
        state.x[30] = tf.general.x30 as u64;
        state.sp = tf.sp as u64;
        state.pc = tf.elr as u64;
        state.pstate = tf.spsr as u64;

        asm!(
            "mrs {sctlr}, s3_5_c1_c0_0",  // SCTLR_EL12
            "mrs {ttbr0}, s3_5_c2_c0_0",  // TTBR0_EL12
            "mrs {ttbr1}, s3_5_c2_c0_1",  // TTBR1_EL12
            "mrs {tcr}, s3_5_c2_c0_2",    // TCR_EL12
            "mrs {esr}, esr_el2",
            "mrs {far}, far_el2",
            "mrs {hpfar}, hpfar_el2",
            sctlr = out(reg) state.sctlr_el1,
            ttbr0 = out(reg) state.ttbr0_el1,
            ttbr1 = out(reg) state.ttbr1_el1,
            tcr = out(reg) state.tcr_el1,
            esr = out(reg) LAST_EXIT_ESR,
            far = out(reg) _,
            hpfar = out(reg) _,
            options(nostack)
        );
    }
}
