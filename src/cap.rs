pub const MAX_CAPS_PER_TASK: usize = 9;
pub const FAULT_TASK_ID: usize = 2;
pub type CapHandle = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum CapObject {
    Empty,
    TaskEndpoint(usize),
    Irq(u32),
    SysInfo,
    FaultTrigger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapRights(u8);

impl CapRights {
    pub const NONE: Self = Self(0);
    pub const SEND: Self = Self(1);
    pub const RECV: Self = Self(2);
    pub const IRQ_CLAIM: Self = Self(4);
    pub const SYSINFO: Self = Self(8);
    pub const GRANT: Self = Self(16);
    pub const REBOOT: Self = Self(32);

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, required: Self) -> bool {
        self.0 & required.0 == required.0
    }

    pub const fn intersects(self, rights: Self) -> bool {
        self.0 & rights.0 != 0
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn attenuate(self, requested: usize) -> Self {
        Self(self.0 & requested as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capability {
    pub object: CapObject,
    pub rights: CapRights,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct CapSnapshot {
    pub slot: u64,
    pub object_kind: u64,
    pub target_id: u64,
    pub rights_mask: u64,
}

impl CapSnapshot {
    fn new(slot: usize, capability: Capability) -> Self {
        let (object_kind, target_id) = match capability.object {
            CapObject::Empty => unreachable!("empty capabilities are not observable"),
            CapObject::TaskEndpoint(id) => (1, id),
            CapObject::Irq(irq) => (2, irq as usize),
            CapObject::SysInfo => (3, 0),
            CapObject::FaultTrigger => (4, FAULT_TASK_ID),
        };
        Self {
            slot: slot as u64,
            object_kind,
            target_id: target_id as u64,
            rights_mask: u64::from(capability.rights.bits()),
        }
    }
}

impl Capability {
    pub const EMPTY: Self = Self::new(CapObject::Empty, CapRights::NONE);

    pub const fn new(object: CapObject, rights: CapRights) -> Self {
        Self { object, rights }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapError {
    Invalid,
    Denied,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CSpace {
    pub slots: [Capability; MAX_CAPS_PER_TASK],
}

impl CSpace {
    pub const EMPTY: Self = Self {
        slots: [Capability::EMPTY; MAX_CAPS_PER_TASK],
    };

    fn get(&self, handle: CapHandle) -> Result<Capability, CapError> {
        let cap = *self.slots.get(handle).ok_or(CapError::Invalid)?;
        if cap.object == CapObject::Empty {
            return Err(CapError::Invalid);
        }
        Ok(cap)
    }

    pub fn resolve(&self, handle: CapHandle, right: CapRights) -> Result<CapObject, CapError> {
        let cap = self.get(handle)?;
        if !cap.rights.contains(right) {
            return Err(CapError::Denied);
        }
        Ok(cap.object)
    }

    pub fn endpoint(
        &self,
        handle: CapHandle,
        right: CapRights,
        allow_fault: bool,
    ) -> Result<usize, CapError> {
        let cap = self.get(handle)?;
        let target = match cap.object {
            CapObject::TaskEndpoint(id) => id,
            CapObject::FaultTrigger if allow_fault => FAULT_TASK_ID,
            _ => return Err(CapError::Invalid),
        };
        if !cap.rights.contains(right) {
            return Err(CapError::Denied);
        }
        Ok(target)
    }

    pub fn irq(&self, handle: CapHandle) -> Result<u32, CapError> {
        let cap = self.get(handle)?;
        let CapObject::Irq(irq) = cap.object else {
            return Err(CapError::Invalid);
        };
        if !cap.rights.contains(CapRights::IRQ_CLAIM) {
            return Err(CapError::Denied);
        }
        Ok(irq)
    }

    pub fn sysinfo(&self, handle: CapHandle) -> Result<(), CapError> {
        let cap = self.get(handle)?;
        if cap.object != CapObject::SysInfo {
            return Err(CapError::Invalid);
        }
        if !cap.rights.contains(CapRights::SYSINFO) {
            return Err(CapError::Denied);
        }
        Ok(())
    }

    pub fn has_sysinfo(&self) -> bool {
        self.slots
            .iter()
            .any(|cap| cap.object == CapObject::SysInfo && cap.rights.contains(CapRights::SYSINFO))
    }

    pub fn has_any_right(&self, rights: CapRights) -> bool {
        self.slots
            .iter()
            .any(|cap| cap.object != CapObject::Empty && cap.rights.intersects(rights))
    }

    pub fn snapshot(&self, slot: usize) -> Result<CapSnapshot, CapError> {
        let capability = self.get(slot)?;
        Ok(CapSnapshot::new(slot, capability))
    }

    pub fn receiver_handle(&self, peer: usize) -> Option<CapHandle> {
        self.slots.iter().position(|cap| {
            cap.rights.contains(CapRights::RECV)
                && (matches!(cap.object, CapObject::TaskEndpoint(id) if id == peer)
                    || (cap.object == CapObject::FaultTrigger && peer == FAULT_TASK_ID))
        })
    }
}

pub fn grant_capability(
    source: &CSpace,
    source_handle: CapHandle,
    destination: &mut CSpace,
    requested: usize,
) -> Result<CapHandle, CapError> {
    let object = source.resolve(source_handle, CapRights::GRANT)?;
    let rights = source.slots[source_handle].rights.attenuate(requested);
    let slot = destination
        .slots
        .iter_mut()
        .position(|cap| cap.object == CapObject::Empty)
        .ok_or(CapError::Full)?;
    destination.slots[slot] = Capability::new(object, rights);
    Ok(slot)
}

#[cfg(test)]
pub fn test_cspace() -> CSpace {
    let mut space = CSpace::EMPTY;
    for id in 0..crate::task::MAX_TASKS {
        space.slots[id] = Capability::new(
            CapObject::TaskEndpoint(id),
            CapRights::SEND.union(CapRights::RECV),
        );
    }
    space.slots[4] = Capability::new(CapObject::Irq(10), CapRights::IRQ_CLAIM);
    space.slots[5] = Capability::new(CapObject::SysInfo, CapRights::NONE);
    space
}

#[cfg(kani)]
mod verification {
    use super::*;

    #[kani::proof]
    fn grant_never_amplifies_rights() {
        let source_bits: u8 = kani::any();
        let requested: usize = kani::any();
        let source_slot: usize = kani::any();
        kani::assume(source_slot < MAX_CAPS_PER_TASK);
        let source_handle: usize = kani::any();
        let mut source = CSpace::EMPTY;
        source.slots[source_slot] = Capability::new(kani::any(), CapRights(source_bits));
        let mut destination = CSpace::EMPTY;
        for id in 0..MAX_CAPS_PER_TASK {
            if kani::any() {
                destination.slots[id] =
                    Capability::new(CapObject::TaskEndpoint(id), CapRights::NONE);
            }
        }
        let before = destination;
        if let Ok(handle) = grant_capability(&source, source_handle, &mut destination, requested) {
            assert_eq!(source_handle, source_slot);
            assert_eq!(before.slots[handle], Capability::EMPTY);
            let granted = destination.slots[handle].rights.0;
            assert_eq!(granted & !source_bits, 0);
            assert_eq!(granted, source_bits & requested as u8);
            assert_eq!(
                destination.slots[handle].object,
                source.slots[source_slot].object
            );
        } else {
            assert_eq!(destination, before);
        }
    }

    #[kani::proof]
    fn invalid_empty_and_unauthorized_handles_are_rejected() {
        let handle: usize = kani::any();
        let mut space = CSpace::EMPTY;
        for slot in &mut space.slots {
            *slot = Capability::new(kani::any(), CapRights(kani::any()));
        }
        let result = space.resolve(handle, CapRights::SYSINFO);
        let endpoint = space.endpoint(handle, CapRights::SEND, true);
        let irq = space.irq(handle);
        let sysinfo = space.sysinfo(handle);
        let selected = space.slots.get(handle);
        if selected.is_none() || selected.unwrap().object == CapObject::Empty {
            assert_eq!(result, Err(CapError::Invalid));
            assert_eq!(endpoint, Err(CapError::Invalid));
            assert_eq!(irq, Err(CapError::Invalid));
            assert_eq!(sysinfo, Err(CapError::Invalid));
        } else {
            let cap = selected.unwrap();
            if cap.rights.contains(CapRights::SYSINFO) {
                assert_eq!(result, Ok(cap.object));
            } else {
                assert_eq!(result, Err(CapError::Denied));
                assert!(sysinfo.is_err());
            }
            if !cap.rights.contains(CapRights::SEND) {
                assert!(endpoint.is_err());
            }
            if !cap.rights.contains(CapRights::IRQ_CLAIM) {
                assert!(irq.is_err());
            }
        }
    }
}
