// SPDX-License-Identifier: MPL-2.0

//! Architecture-specific guest physical memory support.

// The generic `ostd::vm::GuestPhysMemSpace` only needs these types to satisfy
// the page-table traits. Reuse the stage-1 definitions for now so the API can
// be exercised on AArch64; Task 3 replaces them with stage-2 descriptors.
pub(crate) use crate::arch::mm::{PageTableEntry, PagingConsts};

use crate::{
    mm::{Frame, frame::meta::AnyFrameMeta},
    prelude::*,
    smp::PendingIpis,
    sync::RcuDrop,
};

/// Architecture-specific state of a guest physical memory space.
pub(crate) struct ArchGuestPhysMemSpace;

impl ArchGuestPhysMemSpace {
    /// Creates the architecture-specific state of a guest physical memory space.
    pub(crate) fn new() -> Result<Self> {
        Ok(Self)
    }

    /// Invalidates guest translations and retains the frames until every CPU has flushed.
    pub(crate) fn invalidate(&self, _frames: &[RcuDrop<Frame<dyn AnyFrameMeta>>]) -> PendingIpis {
        PendingIpis::new_empty()
    }
}
