// SPDX-License-Identifier: MPL-2.0

//! Architectural state of an AArch64 vCPU.

/// The guest-visible architectural state of an AArch64 vCPU.
///
/// The host state snapshot (`host`) records the EL1-named system registers
/// that, under VHE (`HCR_EL2.E2H=1`), alias the host's EL2 registers. They
/// must be saved before entering a guest and restored on exit.
#[derive(Clone, Debug, Default)]
pub struct VcpuArchState {
    /// Guest general-purpose registers x0..x30.
    pub x: [u64; 31],
    /// Guest stack pointer (SP_EL1).
    pub sp: u64,
    /// Guest program counter (ELR_EL2 on entry).
    pub pc: u64,
    /// Guest processor state (SPSR_EL2 on entry).
    pub pstate: u64,
    /// Guest EL1 translation control registers.
    ///
    /// These are written into the real EL1 registers on guest entry. Under VHE
    /// the host uses EL1-named registers as aliases for EL2, so the host values
    /// must be saved in [`HostSysregs`] first.
    pub sctlr_el1: u64,
    /// Guest user-space translation table base.
    pub ttbr0_el1: u64,
    /// Guest kernel-space translation table base.
    pub ttbr1_el1: u64,
    /// Guest translation control register.
    pub tcr_el1: u64,
    /// Guest memory attribute indirection register.
    pub mair_el1: u64,
    /// Guest vector base address register.
    pub vbar_el1: u64,
    /// Guest virtual counter offset.
    pub cntvoff_el2: u64,
    /// The host system registers saved across guest execution.
    pub host: HostSysregs,
    /// An external interrupt awaiting injection by OSTD.
    pub pending_interrupt: Option<GuestInterrupt>,
    /// The guest timer deadline (in virtual counter units).
    pub timer_deadline: Option<GuestTimerInstant>,
}

/// Host system registers whose values are replaced by guest state on entry.
#[derive(Clone, Copy, Debug, Default)]
pub struct HostSysregs {
    /// Host system control register.
    pub sctlr_el1: u64,
    /// Host user-space translation table base.
    pub ttbr0_el1: u64,
    /// Host kernel-space translation table base.
    pub ttbr1_el1: u64,
    /// Host translation control register.
    pub tcr_el1: u64,
    /// Host memory attribute indirection register.
    pub mair_el1: u64,
    /// Host vector base address register.
    pub vbar_el1: u64,
    /// Host architectural feature access control register.
    pub cpacr_el1: u64,
    /// Host counter-timer kernel control register.
    pub cntkctl_el1: u64,
}

/// A virtual interrupt pending for a guest.
#[derive(Clone, Copy, Debug)]
pub struct GuestInterrupt {
    /// The virtual IRQ number.
    pub vector: u32,
}

/// A guest timer deadline, in `CNTVOFF_EL2`-adjusted counter units.
#[derive(Clone, Copy, Debug)]
pub struct GuestTimerInstant {
    /// The counter compare value.
    pub cnt: u64,
}
