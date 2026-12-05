/* SPDX-License-Identifier: MPL-2.0 */

/*
 * VHE world switch for AArch64 guests.
 *
 * E2H stays 1 across guest execution. The host uses the EL1-named system
 * registers (aliased to EL2), while guest EL1 registers are accessed via the
 * `_EL12` forms from Rust. Only TGE and VM change between host and guest.
 *
 * Single-CPU globals are used for the handoff (the VHE scheme runs -smp 1).
 */

.data
.balign 8
.global GUEST_ACTIVE
GUEST_ACTIVE: .4byte 0
.balign 8
.global HOST_SP
HOST_SP: .8byte 0
.balign 8
.global GUEST_CTX
GUEST_CTX: .8byte 0

.text

/*
 * vcpu_enter(ctx: &mut VcpuArchState)
 *
 * Expects the guest system registers, HCR_EL2, VTTBR_EL2, SP_EL1, ELR_EL2 and
 * SPSR_EL2 to be programmed by the Rust caller. Never returns directly: a
 * guest trap is handled by trap.S and returns to the caller of vcpu_enter.
 */
.global vcpu_enter
vcpu_enter:
    // Save host callee-saved registers and SP on the host stack.
    stp     x29, x30, [sp, #-16]!
    stp     x27, x28, [sp, #-16]!
    stp     x25, x26, [sp, #-16]!
    stp     x23, x24, [sp, #-16]!
    stp     x21, x22, [sp, #-16]!
    stp     x19, x20, [sp, #-16]!

    mov     x2, sp
    adrp    x1, HOST_SP
    str     x2, [x1, :lo12:HOST_SP]

    // Remember the guest context for the exit handler.
    adrp    x1, GUEST_CTX
    str     x0, [x1, :lo12:GUEST_CTX]

    // Mark that the next trap is a guest exit.
    adrp    x1, GUEST_ACTIVE
    mov     w2, #1
    str     w2, [x1, :lo12:GUEST_ACTIVE]

    // Load guest GPRs from VcpuArchState.x[0..31] (offset 0, 8 bytes each).
    // x2 is the context base and is loaded last.
    adrp    x2, GUEST_CTX
    ldr     x2, [x2, :lo12:GUEST_CTX]
    ldp     x0, x1, [x2, #0]
    ldp     x3, x4, [x2, #24]
    ldp     x5, x6, [x2, #40]
    ldp     x7, x8, [x2, #56]
    ldp     x9, x10, [x2, #72]
    ldp     x11, x12, [x2, #88]
    ldp     x13, x14, [x2, #104]
    ldp     x15, x16, [x2, #120]
    ldp     x17, x18, [x2, #136]
    ldp     x19, x20, [x2, #152]
    ldp     x21, x22, [x2, #168]
    ldp     x23, x24, [x2, #184]
    ldp     x25, x26, [x2, #200]
    ldp     x27, x28, [x2, #216]
    ldr     x29, [x2, #232]
    ldr     x30, [x2, #240]
    ldr     x2, [x2, #16]

    eret
