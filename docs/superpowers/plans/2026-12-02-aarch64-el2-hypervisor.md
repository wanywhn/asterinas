# AArch64 EL2 Hypervisor (VHE-only, OSTD 层) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
>
> **注意（用户要求）：本次不使用 subagent-driven，采用辅导式（teaching-style）逐行开发；用户在学习过程中，每个改动都要讲清「为什么」。**

**Goal:** 在 aarch64 上让 Asterinas **以 VHE 方式运行在 EL2**（`HCR_EL2.E2H=1, TGE=1`），复用 RFC-0003 的 OSTD hypervisor API，逐步做到可运行最小 guest、处理 stage-2 退出、注入虚拟中断与定时器。仅支持 VHE，不支持 nVHE。

**Architecture:** QEMU TCG 把内核直接启动到 EL2h；我们在启动汇编中立刻置 `HCR_EL2 = RW|TGE|E2H`。VHE 的关键语义是：**在 EL2 上访问 EL1 命名的系统寄存器会别名到 EL2 对应寄存器**，因此现有 `ttbr0_el1`/`tcr_el1`/`sctlr_el1`/`mair_el1`/`vbar_el1`/`tpidr_el1` 代码几乎原样可用，无需为宿主机另建 EL2 页表。复杂度转移到 world-switch：进 guest 时切到客户机 HCR（`VM=1, E2H=0, TGE=0`），退出时恢复主机 HCR，并逐 vCPU 保存/恢复 EL1 系统寄存器。framekernel 边界不变：特权代码只在 `ostd/`，`kernel/` 保持 safe Rust。

**Tech Stack:** Rust nightly（Edition 2024）、OSTD、QEMU 10.2.1 TCG、`virt` machine（GICv3）、GNU asm、OSDK scheme。参考内核：`~/Workplace/git/kernel/openeuler_kernel`（Linux 6.6，VHE + KVM/arm64）。

## Global Constraints

- **VHE-only**：不实现 nVHE、hVHE 兼容路径；若 `ID_AA64MMFR1_EL1.VH==0` 或 E2H 不可写，直接判为不支持并给出明确日志。
- QEMU CPU 必须支持 VHE（ARMv8.1+）：固定 `-cpu max -machine virt,gic-version=3,virtualization=on,secure=off -smp 1`（`cortex-a72` 是 ARMv8.0，**无 VHE，禁止使用**）。
- x86_64 VMX 后端行为不得回归；`ostd::vm` 的改动对 x86 编译与 ktest 无影响。
- 保留原 `aarch64` scheme 的 EL1 默认行为；VHE 通过新增 scheme 启用。
- 镜像继续用 raw Linux Image，`0x40200000` 加载地址、`x0=DTB`、`-initrd`/`-append` 语义不变。
- 所有特权寄存器操作只在 `ostd/`；`kernel/` 不得出现 `unsafe`。
- 每个任务结束 `make check`，单独提交；不使用 subagent。

## Linux 参照速查（openEuler 6.6）

| 主题 | 文件:行 | 要点 |
|---|---|---|
| 主机/客户机 HCR | `arch/arm64/include/asm/kvm_arm.h:40,48,104-110` | `HCR_HOST_VHE_FLAGS = RW\|TGE\|E2H`；`HCR_GUEST_FLAGS` 含 `VM/RW/IMO/FMO/AMO/TSC/TSW/TWE/TWI`，**无 E2H/TGE**；`HCR_E2H=1<<34`、`HCR_TGE=1<<27`、`HCR_VM=1<<0` |
| EL2 初始化宏 | `arch/arm64/include/asm/el2_setup.h`:`__init_el2_sctlr`/`__init_el2_timers`/`__init_el2_gicv3`/`__init_el2_stage2`/`__init_el2_cptr` | VHE 下 `cnthctl_el2=3`（EL1 布局）、`cntvoff_el2=0`、`ICC_SRE_EL2.SRE\|ENABLE`、`ICH_HCR_EL2=0`、`vttbr_el2=0`、`cpacr_el1=FPEN` |
| VHE 进入 | `arch/arm64/kernel/hyp-stub.S:76-170` `__finalise_el2` + `enter_vhe` | 用 `*_EL12` 把 EL1 MM 状态转到 EL2，改 `SPSR_EL1` 为 EL2h，`eret` 后进 idmap、开 EL2 S1 MMU |
| 启动检测 | `arch/arm64/kernel/head.S:595-614` | 检测 `HCR_EL2.E2H` RES1、`BOOT_CPU_FLAG_E2H` |
| VHE 向量表 | `arch/arm64/kvm/hyp/hyp-entry.S:181-201` `__kvm_hyp_vector` | 16 项 EL2/EL1 向量；E2H=1 时 `vbar_el1` 即 `vbar_el2` |
| 客户机陷阱切换 | `arch/arm64/kvm/hyp/vhe/switch.c:228` | 退出时写回 `HCR_HOST_VHE_FLAGS` |
| VHE 下的 TLB | `arch/arm64/kvm/hyp/vhe/tlb.c:60-73` | `{E2H,TGE}={1,1}` 时 TLBI 作用于 EL2/EL0；动 guest TLB 前临时清 `TGE`，结束后恢复 |
| vGIC | `arch/arm64/kvm/hyp/vgic-v3-sr.c:473,481,493` | VHE 下操作 `ICH_*_EL2` 注入 List Register |

---

## File Structure

| 文件 | 职责 | 状态 |
|---|---|---|
| `OSDK.toml` | 新增 `[scheme."aarch64-vhe"]` | 修改 |
| `tools/qemu_args.sh` | 新增 `aarch64-vhe` 分支（`-cpu max`, `virtualization=on`） | 修改 |
| `ostd/src/arch/arm/boot/bsp_boot.S` | EL2 检查 + 置 `HCR_EL2=RW\|TGE\|E2H` | 修改 |
| `ostd/src/arch/arm/boot/vhe.rs`（新） | `current_el()`、`has_vhe()`（读 `ID_AA64MMFR1_EL1.VH`） | 新建 |
| `ostd/src/arch/arm/mod.rs` | `pub mod vm;` + `vm::init()` 接线 | 修改 |
| `ostd/src/lib.rs` | 放开 `pub mod vm;` 的架构 gate | 修改 |
| `ostd/src/arch/arm/vm/mod.rs`（新） | ARM hypervisor 后端入口与 `init()`（主机 HCR、stage-2 基线） | 新建 |
| `ostd/src/arch/arm/vm/types.rs`（新） | `VcpuArchState`、`HostSysregs`、`GuestInterrupt`、`GuestTimerInstant` | 新建 |
| `ostd/src/arch/arm/vm/context.rs`（新） | `GuestContext`、系统寄存器保存/恢复 | 新建 |
| `ostd/src/arch/arm/vm/exit.rs`（新） | `GuestExitInfo`、`ESR_EL2`/`FAR_EL2`/`HPFAR_EL2` 解码 | 新建 |
| `ostd/src/arch/arm/vm/guest_mode.rs`（新） | `ArchGuestMode`、HCR 切换、world-switch 汇编胶水 | 新建 |
| `ostd/src/arch/arm/vm/memory/mod.rs`（新） | `ArchGuestPhysMemSpace`、stage-2 TLBI（参照 `vhe/tlb.c`） | 新建 |
| `ostd/src/arch/arm/vm/memory/stage2.rs`（新） | stage-2 `PagingConsts` + `PageTableEntry` | 新建 |
| `ostd/src/arch/arm/trap/el2.S`（新） | EL2 向量表、host/guest 上下文切换汇编 | 新建 |
| `ostd/src/arch/arm/irq/chip/gicv3.rs` | `ICC_SRE_EL2`/`ICH_*_EL2` 虚拟接口 | 修改 |
| `ostd/src/arch/arm/timer/mod.rs` | `CNTHCTL_EL2`/`CNTVOFF_EL2`/`CNTHP_*_EL2` | 修改 |
| `osdk/tests/examples_in_book/aarch64_hypervisor/` | 最小 guest 示例 | 新建 |
| `.github/workflows/test_aarch64.yml` | VHE scheme 的 boot job | 修改 |

依赖：`1 → 2 → 3 → 4 → 5`；Task 2/3 接口冻结后可并行实现细节，Task 5 依赖 Task 4 的注入点。

---

### Task 1: VHE 启动路径与验证环境

**Files:** `OSDK.toml`、`tools/qemu_args.sh`、`ostd/src/arch/arm/boot/bsp_boot.S:74-86`、`ostd/src/arch/arm/boot/mod.rs`、`ostd/src/arch/arm/boot/vhe.rs`（新）、`.github/workflows/test_aarch64.yml`

**Interfaces:**
- Consumes: 现有 Linux Image header 与 `0x40200000` 加载约定；`arm_boot()`（`boot/mod.rs:134-162`）。
- Produces:
  - `pub(crate) fn current_el() -> u8`（`boot/vhe.rs`）
  - `pub(crate) fn has_vhe() -> bool`（读 `ID_AA64MMFR1_EL1[7:4] != 0`）
  - scheme `aarch64-vhe`

**教学要点（为什么这样改）**：Linux `head.S` 从 EL2 启动时先保持 E2H=0、降 EL1、后面再 `_EL12` 重进 VHE，是为了兼容「固件把我放在 EL2 但我其实是 EL1 内核」的场景。QEMU 直接把我们放在 EL2h 且没有 EL3，我们**可以跳过这套往返**：一进启动代码就置 E2H/TGE，之后所有 `*_el1` 写自动落到 EL2 翻译机制，现有代码零改动。

- [ ] **Step 1: 新增 scheme**

`OSDK.toml` 追加：

```toml
[scheme."aarch64-vhe"]
supported_archs = ["aarch64"]
boot.method = "vmm-direct"
build.strip_elf = false
qemu.args = "$(./tools/qemu_args.sh aarch64-vhe)"
```

`tools/qemu_args.sh` 在 `aarch64` 分支前插入：

```bash
if [ "$1" = "aarch64-vhe" ]; then
    QEMU_ARGS="\
        -cpu max \
        -machine virt,gic-version=3,virtualization=on,secure=off \
        -m ${MEM:-8G} -smp 1 --no-reboot -nographic -display none \
        -monitor chardev:mux \
        -chardev stdio,id=mux,mux=on,signal=off,logfile=qemu.log \
        -drive if=none,format=raw,id=x0,file=./test/initramfs/build/ext2.img \
        -device virtio-blk-device,drive=x0 \
        -device virtio-keyboard-device -device virtio-serial-device \
        $CONSOLE_ARGS \
    "
    echo $QEMU_ARGS
    exit 0
fi
```

- [ ] **Step 2: 改前基线（预期卡死）**

Run: `TARGET_ARCH=aarch64 SCHEME=aarch64-vhe ENABLE_KVM=0 make run_kernel AUTO_TEST=boot`
Expected: 无输出（`b.ne die_exception_level` 死循环）；`qemu.log` 中 `EL2h`。

- [ ] **Step 3: 启动汇编接受 EL2 并开启 VHE**

替换 `bsp_boot.S:81-86`：

```asm
    mrs     x4, currentel
    and     x4, x4, #0xc
    cmp     x4, #(0b10 << 2)
    b.ne    2f
    // VHE host: HCR_EL2.RW|TGE|E2H (参照 kvm_arm.h:110).
    // RW=bit31, TGE=bit27, E2H=bit34.
    mov_q   x5, (1 << 31) | (1 << 27) | (1 << 34)
    msr     hcr_el2, x5
    isb
    b       1f
2:  b       2b                       // 只支持 EL2；非 EL2 自旋
1:
```

**关键点**：置 E2H 之后，下面的 `msr tcr_el1/mair_el1/ttbr0_el1/ttbr1_el1/sctlr_el1/tpidr_el1` 在 EL2 上访问的是 EL2 的翻译机制（寄存器别名），所以**后续启动代码不用动**。

- [ ] **Step 4: Rust 侧验证函数**

`ostd/src/arch/arm/boot/vhe.rs`：

```rust
// SPDX-License-Identifier: MPL-2.0
/// Returns the current exception level (`CurrentEL[3:2]`).
pub(crate) fn current_el() -> u8 {
    let el: u64;
    // SAFETY: reading a system register has no side effects.
    unsafe { core::arch::asm!("mrs {el}, currentel", el = out(reg) el) };
    ((el >> 2) & 0x3) as u8
}

/// Returns whether the CPU implements the Virtual Host Extensions
/// (`ID_AA64MMFR1_EL1.VH`, bits [7:4]).
pub(crate) fn has_vhe() -> bool {
    let mmfr1: u64;
    // SAFETY: reading an ID register has no side effects.
    unsafe { core::arch::asm!("mrs {r}, id_aa64mmfr1_el1", r = out(reg) mmfr1) };
    ((mmfr1 >> 4) & 0xf) != 0
}
```

在 `boot/mod.rs` 声明 `pub(crate) mod vhe;`，在 `ostd/src/arch/arm/mod.rs:35-56` 的 `late_init_on_bsp()` 开头加：

```rust
    log::info!("EL{} VHE={}", crate::arch::boot::vhe::current_el(),
               crate::arch::boot::vhe::has_vhe());
```

- [ ] **Step 5: 验证**

Run: `TARGET_ARCH=aarch64 SCHEME=aarch64-vhe ENABLE_KVM=0 make run_kernel AUTO_TEST=boot`
Expected: 日志 `EL2 VHE=true`，内核正常启动；QEMU monitor `info registers` 显示 `EL2h`。

- [ ] **Step 6: 回归 + CI + 提交**

`make check TARGET_ARCH=aarch64`；在 `test_aarch64.yml` 增加 `SCHEME=aarch64-vhe` 的 boot job；提交。

---

### Task 2: `arch/arm/vm` 骨架与 API 接入

**Files:** `ostd/src/lib.rs:54-55`、`ostd/src/arch/arm/mod.rs`、`ostd/src/arch/arm/vm/{mod,types,context,exit,guest_mode}.rs`、`ostd/src/arch/arm/vm/memory/mod.rs`

**Interfaces（本任务结束时冻结）:**
- `pub struct GuestContext`（含 `arch: VcpuArchState`）
- `pub struct VcpuArchState`：`x: [u64; 31]`、`sp_el1`、`elr_el1`、`spsr_el1`、`sctlr_el1`、`ttbr0_el1`、`ttbr1_el1`、`tcr_el1`、`mair_el1`、`vbar_el1`、`cntvoff_el2`，`host_sysregs: HostSysregs`（宿主机被 guest 覆盖的寄存器快照），`pending_interrupt: Option<GuestInterrupt>`、`timer_deadline: Option<GuestTimerInstant>`
- `pub struct HostSysregs`：`ttbr0_el1`、`ttbr1_el1`、`tcr_el1`、`mair_el1`、`sctlr_el1`、`vbar_el1`、`cpacr_el1`、`cntkctl_el1`
- `pub enum GuestExitInfo`：`Stage2Abort { esr, far, hpfar }`、`Hvc { imm }`、`TrappedSysreg { esr }`、`Wfi`、`HostIrq`；`decode_esr_el2(esr: u64) -> Option<GuestExitInfo>`
- `pub(crate) struct ArchGuestMode`：`new() -> Result<Self>`、`execute_once(&self, &mut GuestContext, &GuestPhysMemSpace, &impl GuestModeHooks) -> Result<Option<GuestExitInfo>>`
- `pub(crate) struct ArchGuestPhysMemSpace`：`new() -> Result<Self>`、`invalidate(&[RcuDrop<Frame<...>>]) -> PendingIpis`

- [ ] **Step 1: 放开 gate**

```rust
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
pub mod vm;
```

- [ ] **Step 2: 建骨架**

`arch/arm/vm/mod.rs`：

```rust
// SPDX-License-Identifier: MPL-2.0
//! Hardware virtualization support for AArch64 (VHE only).

mod context;
mod exit;
pub(crate) mod guest_mode;
pub(crate) mod memory;
mod types;

pub use self::{
    context::GuestContext,
    exit::{decode_esr_el2, GuestExitInfo},
    types::{GuestInterrupt, GuestTimerInstant, HostSysregs, VcpuArchState},
};

pub(crate) fn init() {
    if !crate::arch::boot::vhe::has_vhe() {
        return;
    }
    // Host HCR and GIC/timer baseline are set up in Tasks 3-5.
}
```

`arch/arm/mod.rs` 加 `pub mod vm;`，`late_init_on_bsp()` 中 `trap::init_on_cpu()` 后加 `vm::init()`。

- [ ] **Step 3: 最小类型实现（禁止 `todo!()`）**

`GuestContext::new()` 初始化 `VcpuArchState::default()`；`ArchGuestMode::new()` 在 `!has_vhe()` 时返回 `Err(Error::AccessDenied)`；`execute_once()` 返回 `Ok(None)`；`ArchGuestPhysMemSpace::new()`/`invalidate()` 返回可构造空值。用 `Error::NotEnoughResources` 明确表达未就绪，不用 panic。

- [ ] **Step 4: ktest 与提交**

```rust
#[cfg(ktest)]
#[ktest]
fn arm_vm_api_smoke() {
    use crate::vm::{GuestMode, GuestPhysMemSpace};
    if !crate::arch::boot::vhe::has_vhe() { return; }
    let mem = GuestPhysMemSpace::new().unwrap();
    let mode = GuestMode::new().unwrap();
    drop(mode); drop(mem);
}
```

Run: `make ktest TARGET_ARCH=aarch64 SCHEME=aarch64-vhe ENABLE_KVM=0` + `make ktest`（x86）。提交。

---

### Task 3: Stage-2 页表与 VHE 下的 TLBI

**Files:** `ostd/src/arch/arm/vm/memory/{mod,stage2}.rs`、`ostd/src/arch/arm/vm/mod.rs`

**Interfaces:**
- `PagingConsts`：`BASE_PAGE_SIZE=4096`、`NR_LEVELS=4`、`ADDRESS_WIDTH=48`、`VA_SIGN_EXT=false`、`HIGHEST_TRANSLATION_LEVEL=1`
- `PageTableEntry(u64)` 实现 `PteTrait`：stage-2 descriptor（`VALID[0]`、`AttrIndx[4:3]`、`S2AP[7:6]`、`SH[9:8]`、`AF[10]`、`XN[54]`），`is_last(level)=level==1`
- `ArchGuestPhysMemSpace::root_paddr() -> u64`（写入 `VTTBR_EL2`，VMID=0）
- `invalidate()`：参照 `vhe/tlb.c:60-73`，**先临时清 `HCR_EL2.TGE`** 并执行 `tlbi ipas2e1is` / `vmalls12e1is` + `dsb ish`，再写回 `HCR_HOST_VHE_FLAGS`。

**教学要点**：VHE 下 `{E2H,TGE}={1,1}` 让 TLBI 默认作用于 EL2/EL0 translation regime；要让失效落到 guest 的 EL1&0 stage-2，必须按 Linux 的办法短暂翻转 TGE。这是 VHE-only 相对 nVHE 最容易踩的坑。

- [ ] **Step 1: PTE 编码 + ktest**

```rust
#[cfg(ktest)]
#[ktest]
fn stage2_pte_encoding() {
    let pte = PageTableEntry::new_page(0x4000_0000, PageProperty::newRW());
    assert!(pte.is_present());
    assert!(pte.is_last(1));
    assert_eq!(pte.to_repr() & 0b1100_0000, 0b1100_0000); // S2AP=RW
}
```

- [ ] **Step 2: `ArchGuestPhysMemSpace` + TLBI**

`invalidate()` 核心（参照 Linux）：

```rust
// SAFETY: flipping TGE temporarily redirects TLBI to the guest regime;
// HCR_EL2 is restored before returning.
unsafe {
    core::arch::asm!(
        "mrs {hcr}, hcr_el2",
        "bic {hcr}, {hcr}, {tge}",
        "msr hcr_el2, {hcr}",
        "isb",
        "tlbi ipas2e1is, {ipa}",
        "dsb ish",
        "tlbi vmalls12e1is",
        "dsb ish",
        "msr hcr_el2, {host}",
        "isb",
        hcr = out(reg) _, tge = in(reg) (1u64 << 27),
        ipa = in(reg) gpa, host = in(reg) HOST_VHE_FLAGS,
        options(nostack)
    );
}
```

`HOST_VHE_FLAGS` 定义为 `(1<<31)|(1<<27)|(1<<34)`（`RW|TGE|E2H`，参照 `kvm_arm.h:110`）。

- [ ] **Step 3: `vm::init()` 配置 stage-2 基线**

参照 Linux `__init_el2_stage2`：写 `vttbr_el2 = 0`；`vtcr_el2` 按 T0SZ=16（48-bit IPA）、SL0=2、IRGN0/ORGN0=WBWA、SH0=Inner、TG0=4K 配置（注意 VTCR_EL2 的位布局与 TCR_EL1 不同：`SL0[7:6]`、`TG0[15:14]`）。

- [ ] **Step 4: 移植 ktest + x86 回归 + 提交**

Run: `make ktest TARGET_ARCH=aarch64 SCHEME=aarch64-vhe ENABLE_KVM=0`；`make ktest`（x86）。

---

### Task 4: VHE world-switch 与 EL2 trap/exit

**Files:** `ostd/src/arch/arm/trap/el2.S`（新）、`trap/{mod,trap}.rs`、`ostd/src/arch/arm/vm/{guest_mode,context,exit}.rs`、`osdk/tests/examples_in_book/aarch64_hypervisor/`

**Interfaces:**
- `decode_esr_el2`：EC=0x16 HVC、0x24/0x25 stage-2 abort、0x18/0x19 trapped sysreg、0x3d WFI
- `ArchGuestMode::execute_once`：
  1. 保存 `HostSysregs`（此刻在 EL2，`*_el1` 读的是主机值）
  2. 从 `VcpuArchState` 写 guest 的 `sctlr_el1`/`ttbr*_el1`/`tcr_el1`/`mair_el1`/`vbar_el1`
  3. 写 `HCR_EL2 = HOST_VHE_FLAGS & ~(TGE|E2H) | HCR_GUEST_FLAGS`（参照 `kvm_arm.h:104-107`，含 `VM/RW/IMO/FMO/AMO/TSC/TSW/TWE/TWI`）
  4. `VTTBR_EL2 = root_paddr()`；`SPSR_EL2 = EL1h | DAIF mask`；`ELR_EL2 = guest PC`；`eret`
  5. trap 到 `VBAR_EL2`（= 主机的 `vbar_el1`）后，读 `ESR_EL2`/`FAR_EL2`/`HPFAR_EL2` 填 `GuestExitInfo`，保存 guest 系统寄存器回 `VcpuArchState`，恢复 `HostSysregs`，写回 `HOST_VHE_FLAGS`
  6. `Wfi`/外部 IRQ 内部消化返回 `Ok(None)`，其余返回 `Some(exit)`

**教学要点**：`E2H` 切换是 world-switch 的核心。主机态用「EL1 命名寄存器别名到 EL2」的技巧；guest 态必须用真正 EL1 寄存器。所以每次进/出 guest 都要把这两套寄存器的值换过来——这正是 Linux `sysreg-sr.h` 做的事。

- [ ] **Step 1: `decode_esr_el2` + ktest**（同前，EC=0x16/0x24 断言）
- [ ] **Step 2: EL2 向量表 + world-switch 汇编**

`trap/el2.S` 参照 Linux `__kvm_hyp_vector`（16 项、128B stride、2KiB 对齐），保存 x0–x30/`ELR_EL2`/`SPSR_EL2`，调用 Rust `handle_el2_trap`，恢复后 `eret`。`trap/trap.rs` 按 `has_vhe()` 选择写 `vbar_el1`（别名到 `vbar_el2`）。

- [ ] **Step 3: `execute_once` 实现**（按 Interfaces 的 6 步）
- [ ] **Step 4: 最小 guest 示例**

`guest.S`：`mov x0,#0x9000000; mov x1,#'A'; str x1,[x0]; hvc #0; 1: b 1b`。`lib.rs` 仿 x86 100 行示例，遇到 `GuestExitInfo::Hvc { imm: 0 }` 结束并打印 `guest exited`。

- [ ] **Step 5: 验证 + 提交**

Run: `TARGET_ARCH=aarch64 SCHEME=aarch64-vhe ENABLE_KVM=0 make test_osdk`；Expected 输出 `guest exited`。

---

### Task 5: 虚拟 GICv3 与 guest timer（VHE 布局）

**Files:** `ostd/src/arch/arm/irq/chip/gicv3.rs`、`ostd/src/arch/arm/timer/mod.rs`、`ostd/src/arch/arm/vm/{types,guest_mode}.rs`、示例扩展

**Interfaces:**
- `gicv3::init_el2()`：参照 `__init_el2_gicv3`，置 `ICC_SRE_EL2.SRE|ENABLE`、读回确认、`ICH_HCR_EL2=0`
- `gicv3::inject_virq(virq: u32)`：写 `ICH_LR*_EL2`，置 `ICH_HCR_EL2.En`，配 `HCR_EL2.IMO=1` 路由
- `timer::init_el2()`：参照 `__init_el2_timers`，VHE 下写 `cnthctl_el2=3`（**不左移 10 位**）、`cntvoff_el2=0`；按 `timer_deadline` 编程 `CNTHP_*_EL2`

**教学要点**：VHE 下 `CNTHCTL_EL2` 的位布局与 `CNTKCTL_EL1` 相同，所以 Linux 对 VHE 直接写 `3`；nVHE 才写 `3<<10`。这正是「只支持 VHE」让我们能删掉的分支。

- [ ] **Step 1: vGIC 初始化 + LR 注入 ktest**
- [ ] **Step 2: `CNTHP_*_EL2` 编程 + `GuestExitInfo::HostIrq` 处理**
- [ ] **Step 3: 扩展示例**：guest 设定时器 → `wfi` → hypervisor 注入 vIRQ → guest handler 写 'B' → `hvc #0`
- [ ] **Step 4: ktest（aarch64 + x86）+ 提交**

---

## Deferred（不在本计划）

- `/dev/kvm` 控制面（RFC-0003 设计目标，x86 侧同样未实现）
- SMP/IPI：`boot/smp.rs:11-17`、`irq/ipi.rs:19-22` 仍 `unimplemented!()`；固定 `-smp 1`
- 嵌套 KVM（宿主 FEAT_NV2 + 内核 ≥6.16）
- nVHE / hVHE 兼容路径（用户明确不做）
- PSCI 完整仿真（Task 4 仅处理最小 HVC 退出）
