// SPDX-License-Identifier: MPL-2.0

//! AArch64 stage-2 page tables (IPA -> PA).
//!
//! The descriptor layout follows the Arm Architecture Reference Manual and
//! Linux's `stage2_pgtable.h`: `AttrIndx[5:2]`, `S2AP[7:6]`, `SH[9:8]`,
//! `AF[10]`, `XN[54]`. Bits `[58:55]` and bit 11 are ignored by stage-2
//! hardware and are used for OSTD metadata.

use crate::mm::{
    Paddr, PageProperty, PagingConstsTrait, PagingLevel, PodOnce,
    page_prop::{CachePolicy, PageFlags, PageTableFlags, PrivilegedPageFlags as PrivFlags},
    page_table::{PteScalar, PteTrait},
};

#[derive(Clone, Debug, Default)]
pub(crate) struct PagingConsts {}

impl PagingConstsTrait for PagingConsts {
    const BASE_PAGE_SIZE: usize = 4096;
    const NR_LEVELS: PagingLevel = 4;
    const ADDRESS_WIDTH: usize = 48;
    const VA_SIGN_EXT: bool = false;
    const HIGHEST_TRANSLATION_LEVEL: PagingLevel = 1;
    const PTE_SIZE: usize = size_of::<PageTableEntry>();
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug)]
    struct PteFlags: usize {
        const VALID       = 1 << 0;
        const TABLE       = 1 << 1;

        // Stage-2 hardware attributes.
        const READABLE    = 1 << 6;   // S2AP.R
        const WRITABLE    = 1 << 7;   // S2AP.W
        const SH_INNER    = 0b11 << 8; // SH[1:0] = inner shareable
        const ACCESSED    = 1 << 10;
        const DIRTY       = 1 << 51;  // DBM
        const NON_EXEC    = 1 << 54;  // XN (set means execute-never)

        // Software bits ignored by stage-2 hardware.
        const PRESENT     = 1 << 11;
        const AVAIL1      = 1 << 55;
        const AVAIL2      = 1 << 56;
        const USER        = 1 << 57;
        const GLOBAL      = 1 << 58;
    }
}

/// Parses a bit-flag bits `val` in the representation of `from` to `to` in bits.
macro_rules! parse_flags {
    ($val:expr, $from:expr, $to:expr) => {
        (($val as usize & $from.bits() as usize) >> $from.bits().ilog2() << $to.bits().ilog2())
    };
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod)]
pub(crate) struct PageTableEntry(usize);

impl PageTableEntry {
    const PHYS_MASK: usize = 0x0000_ffff_ffff_f000;

    fn is_present(&self) -> bool {
        self.0 & PteFlags::PRESENT.bits() != 0
    }

    fn is_last(&self, level: PagingLevel) -> bool {
        level == 1
    }

    fn prop(&self) -> PageProperty {
        let mut flags = parse_flags!(self.0, PteFlags::READABLE, PageFlags::R)
            | parse_flags!(self.0, PteFlags::WRITABLE, PageFlags::W)
            | parse_flags!(self.0, PteFlags::ACCESSED, PageFlags::ACCESSED)
            | parse_flags!(self.0, PteFlags::DIRTY, PageFlags::DIRTY)
            | parse_flags!(self.0, PteFlags::AVAIL2, PageFlags::AVAIL2);
        if self.0 & PteFlags::NON_EXEC.bits() == 0 {
            flags |= PageFlags::X.bits() as usize;
        }

        let priv_flags = parse_flags!(self.0, PteFlags::USER, PrivFlags::USER)
            | parse_flags!(self.0, PteFlags::GLOBAL, PrivFlags::GLOBAL)
            | parse_flags!(self.0, PteFlags::AVAIL1, PrivFlags::AVAIL1);

        let cache = match (self.0 >> 2) & 0xf {
            // Index 0 is Normal WBWA, index 1 is Device-nGnRnE in MAIR_EL2.
            1 => CachePolicy::Uncacheable,
            _ => CachePolicy::Writeback,
        };

        PageProperty {
            flags: PageFlags::from_bits(flags as u8).unwrap(),
            cache,
            priv_flags: PrivFlags::from_bits(priv_flags as u8).unwrap(),
        }
    }

    fn pt_flags(&self) -> PageTableFlags {
        let flags = parse_flags!(self.0, PteFlags::AVAIL1, PageTableFlags::AVAIL1)
            | parse_flags!(self.0, PteFlags::AVAIL2, PageTableFlags::AVAIL2);
        PageTableFlags::from_bits(flags as u8).unwrap()
    }

    fn new_page(paddr: Paddr, _level: PagingLevel, prop: PageProperty) -> Self {
        let mut flags = (PteFlags::VALID
            | PteFlags::TABLE
            | PteFlags::SH_INNER
            | PteFlags::ACCESSED
            | PteFlags::PRESENT)
            .bits()
            | parse_flags!(prop.flags.bits(), PageFlags::R, PteFlags::READABLE)
            | parse_flags!(prop.flags.bits(), PageFlags::W, PteFlags::WRITABLE)
            | parse_flags!(prop.flags.bits(), PageFlags::ACCESSED, PteFlags::ACCESSED)
            | parse_flags!(prop.flags.bits(), PageFlags::DIRTY, PteFlags::DIRTY)
            | parse_flags!(prop.flags.bits(), PageFlags::AVAIL2, PteFlags::AVAIL2)
            | parse_flags!(prop.priv_flags.bits(), PrivFlags::USER, PteFlags::USER)
            | parse_flags!(prop.priv_flags.bits(), PrivFlags::GLOBAL, PteFlags::GLOBAL)
            | parse_flags!(prop.priv_flags.bits(), PrivFlags::AVAIL1, PteFlags::AVAIL1);

        // Stage-2 uses XN (execute-never), the inverse of `PageFlags::X`.
        if !prop.flags.contains(PageFlags::X) {
            flags |= PteFlags::NON_EXEC.bits();
        }

        let attr = match prop.cache {
            CachePolicy::Uncacheable => 1,
            _ => 0,
        };
        flags |= attr << 2;

        Self(paddr & Self::PHYS_MASK | flags)
    }

    fn new_pt(paddr: Paddr, pt_flags: PageTableFlags) -> Self {
        let flags = (PteFlags::VALID | PteFlags::TABLE | PteFlags::PRESENT).bits()
            | parse_flags!(pt_flags.bits(), PageTableFlags::AVAIL1, PteFlags::AVAIL1)
            | parse_flags!(pt_flags.bits(), PageTableFlags::AVAIL2, PteFlags::AVAIL2);
        Self(paddr & Self::PHYS_MASK | flags)
    }
}

impl PodOnce for PageTableEntry {}

// SAFETY:
//  - `as_usize` and `from_usize` are not overridden;
//  - `from_repr` and `to_repr` preserve all bit patterns, including metadata;
//  - a zeroed PTE represents an absent entry.
unsafe impl PteTrait for PageTableEntry {
    fn from_repr(repr: &PteScalar, level: PagingLevel) -> Self {
        match repr {
            PteScalar::Absent => PageTableEntry(0),
            PteScalar::PageTable(paddr, flags) => Self::new_pt(*paddr, *flags),
            PteScalar::Mapped(paddr, prop) => Self::new_page(*paddr, level, *prop),
        }
    }

    fn to_repr(&self, level: PagingLevel) -> PteScalar {
        if !self.is_present() {
            return PteScalar::Absent;
        }

        let paddr = self.0 & Self::PHYS_MASK;
        if self.is_last(level) {
            PteScalar::Mapped(paddr, self.prop())
        } else {
            PteScalar::PageTable(paddr, self.pt_flags())
        }
    }
}

#[cfg(ktest)]
mod test {
    use crate::{mm::PageFlags, prelude::*};

    use super::*;

    #[crate::prelude::ktest]
    fn stage2_pte_encoding() {
        let prop = PageProperty {
            flags: PageFlags::R | PageFlags::W,
            cache: CachePolicy::Writeback,
            priv_flags: PrivFlags::empty(),
        };
        let pte = PageTableEntry::new_page(0x4000_0000, 1, prop);
        assert!(pte.is_present());
        assert!(pte.is_last(1));
        // S2AP = 0b11 (read/write), AF = 1, XN = 1 (not executable).
        assert_eq!(pte.0 & 0b1100_0000, 0b1100_0000);
        assert_ne!(pte.0 & (1 << 10), 0);
        assert_ne!(pte.0 & (1 << 54), 0);
        assert_eq!(pte.0 & 0x0000_ffff_ffff_f000, 0x4000_0000);

        let absent = PageTableEntry(0);
        assert!(!absent.is_present());
    }
}
