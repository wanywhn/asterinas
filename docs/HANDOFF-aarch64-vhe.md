# 交接文档：AArch64 VHE Hypervisor（OSTD 层）

> 生成时间：2026-12-06。接续 Agent 请先读本文件与
> `docs/superpowers/plans/2026-12-02-aarch64-el2-hypervisor.md`。

## 一、已完成（4 个提交，均在 `main` 上）

| 提交 | 内容 | 验证状态 |
|---|---|---|
| `adec4439` | 新增 `aarch64-vhe` scheme；`bsp_boot.S` 接受 EL2 并置 `HCR_EL2=RW\|TGE\|E2H`；`boot/vhe.rs` 提供 `current_el()`/`has_vhe()` | ✅ 基线卡死 → 改后完整启动到 init；QEMU `-d cpu` 显示 EL2h |
| `59739466` | 放开 `ostd::vm` 的 aarch64 gate；建立 `ostd/src/arch/arm/vm/` 骨架（接口已冻结） | ✅ aarch64 编译通过、启动正常；x86 编译无回归 |
| `3d113712` | stage-2 PTE（`S2AP/SH/AF/XN/AttrIndx`）、`VTCR_EL2`/`VTTBR_EL2`、VHE TLBI（临时清 TGE） | ✅ 编译通过、启动正常。ktest 因环境网络问题未能运行（见下） |
| `bfa304ff` | **WIP**：`world_switch.S`、`trap.S` 的 guest-exit 分支、`_EL12` 寄存器编程 | ✅ 编译通过、正常启动回归通过；❌ **guest 端到端尚未验证** |

## 二、关键设计决策（不要推翻）

1. **VHE-only，不做 nVHE**：`HCR_EL2.E2H=1` 全程保持。guest HCR = `HCR_GUEST_FLAGS | HCR_E2H`（照 Linux `kvm_emulate.h:70-74` 的 `vcpu_reset_hcr`），只清 `TGE`、置 `VM`。因此不需要 hyp idmap。
2. **QEMU 参数**：`-cpu max -machine virt,gic-version=3,virtualization=on,secure=off -smp 1`。`cortex-a72` 是 ARMv8.0，**无 VHE**。
3. **寄存器访问约定**（Linux `arch/arm64/include/asm/kvm_hyp.h`）：
   - 宿主 EL2 状态：用普通 `_EL1` 名字（E2H=1 时自动别名到 EL2）——现有内核代码原样可用。
   - guest EL1 状态：用 `_EL12` 编码。LLVM assembler 只接受 `s3_5_cX_cY_cZ` 原始形式，不接受 `*_el12` 别名。
4. **SMP 暂不支持**：world switch 用单 CPU 全局 `GUEST_ACTIVE` / `HOST_SP` / `GUEST_CTX`，固定 `-smp 1`。
5. **framekernel 边界**：所有特权代码在 OSTD；`kernel/` 保持 safe Rust。

## 三、Linux 参照（openEuler 6.6，路径 `~/Workplace/git/kernel/openeuler_kernel/`）

| 主题 | 文件:行 |
|---|---|
| 主机/客户机 HCR | `arch/arm64/include/asm/kvm_arm.h:104-110`（`HCR_GUEST_FLAGS`、`HCR_HOST_VHE_FLAGS`） |
| `vcpu_reset_hcr`（VHE 保留 E2H） | `arch/arm64/include/asm/kvm_emulate.h:69-74` |
| VHE/nVHE 寄存器访问宏 | `arch/arm64/include/asm/kvm_hyp.h:22-40` |
| EL2 初始化 | `arch/arm64/include/asm/el2_setup.h`（`__init_el2_timers` VHE 分支、`__init_el2_gicv3`、`__init_el2_stage2`） |
| VHE TLBI 翻 TGE | `arch/arm64/kvm/hyp/vhe/tlb.c:60-73` |
| stage-2 PTE 位 | `arch/arm64/kvm/hyp/pgtable.c:46-70`、`arch/arm64/include/asm/stage2_pgtable.h` |
| VTCR/SL0 | `arch/arm64/kvm/hyp/pgtable.c:641-655`、`kvm_arm.h:148-224`（bit31 RES1、SL0=2 for 4-level 4K） |
| VHE 向量表 | `arch/arm64/kvm/hyp/hyp-entry.S:181`（`__kvm_hyp_vector`） |

## 四、剩余任务（计划中的 Task 4 尾巴 + Task 5）

1. **最小 guest 端到端验证**（Task 4 收尾）：在 `osdk/tests/examples_in_book/aarch64_hypervisor/` 添加 guest 汇编（`mov x0,#0x9000000; mov x1,#'A'; str x1,[x0]; hvc #0`）与 lib.rs，运行 `TARGET_ARCH=aarch64 SCHEME=aarch64-vhe ENABLE_KVM=0 make test_osdk`，期望打印字符后 `guest exited`。
2. **MAIR_EL12 / VBAR_EL12 遗留**：LLVM assembler 不接受 `s3_5_c10_c2_c0`（MAIR_EL12）与 `s3_5_c12_c0_c0`（VBAR_EL12）的 `mrs`（write 形式 `msr` 已被接受但当前未编程）。当前最小 guest 不需要；若 guest 启用自己的 MMU/异常向量，需解决编码问题（可用 `.inst` 原始指令或换 binutils）。
3. **Task 5：vGICv3 + guest timer**：`ICC_SRE_EL2.SRE|ENABLE`、`ICH_LR*_EL2` 注入；`CNTHCTL_EL2=3`（VHE 布局，不左移）、`CNTHP_*_EL2`、`CNTVOFF_EL2`。
4. **decode_esr_el2 单测**：`exit.rs` 的 ktest 尚未运行（ktest 环境问题）。
5. **SMP/IPI**（范围外）：`boot/smp.rs`、`irq/ipi.rs` 仍 `unimplemented!()`。
6. **kernel 层 `/dev/kvm`**（范围外）：RFC-0003 设计目标，x86 侧同样未实现。

## 五、环境与已知坑

- 本环境 `/bin/bash` 不存在，make 必须带 `SHELL=$(which bash)` 作为参数（**不是环境变量**）：
  `BASH_PATH=$(which bash); TARGET_ARCH=aarch64 SCHEME=aarch64-vhe ENABLE_KVM=0 make SHELL="$BASH_PATH" kernel`
- `make ktest` 会卡在 `Updating rsproxy-sparse index` / `Compiling core`（网络受限），**未能验证 ktest**；请在有网络的机器补跑。
- early console 日志需 cmdline 含 `earlycon`（`kernel/core/comps/cmdline/src/early.rs:48` 默认 `has_early_console=false`）。
- stage-2 TLBI 必须在 `HCR_EL2.TGE` 临时清零的状态下执行，结束写回 `RW|TGE|E2H`。
- `VTCR_EL2` bit31 是 RES1，必须为 1（已修正）。

## 六、交接检查清单（接续 Agent 请逐项确认）

- [ ] 编译：`TARGET_ARCH=aarch64 SCHEME=aarch64-vhe ENABLE_KVM=0 make SHELL=$(which bash) kernel`
- [ ] 启动：`... make SHELL=$(which bash) run_kernel AUTO_TEST=boot`（应出现 `running /init`）
- [ ] 最小 guest 示例跑通（当前缺失）
- [ ] 补跑 `make ktest`（aarch64 + x86 回归）
- [ ] 确认 `decode_esr_el2` 对 HVC/stage-2 abort 的解码
