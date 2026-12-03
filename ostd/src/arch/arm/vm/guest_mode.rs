// SPDX-License-Identifier: MPL-2.0

use super::{GuestContext, GuestExitInfo};
use crate::{
    Error,
    arch::boot::vhe,
    prelude::*,
    vm::{GuestModeHooks, GuestPhysMemSpace},
};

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
    /// The world switch is implemented in a later task; for now this reports
    /// that guest execution is not available so callers never spin forever.
    pub(crate) fn execute_once<H: GuestModeHooks + ?Sized>(
        &self,
        _context: &mut GuestContext,
        _guest_mem: &GuestPhysMemSpace,
        _hooks: &H,
    ) -> Result<Option<GuestExitInfo>> {
        Err(Error::NotEnoughResources)
    }
}
