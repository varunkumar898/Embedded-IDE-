//! Stable, rename-proof typed object IDs for the EDA design database.

use serde::{Deserialize, Serialize};

macro_rules! define_id {
    ($name:ident) => {
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        pub struct $name(pub u64);

        impl $name {
            #[inline]
            pub const fn raw(self) -> u64 {
                self.0
            }
        }
    };
}

define_id!(SheetId);
define_id!(SheetInstanceId);
define_id!(SheetPinId);
define_id!(SymbolId);
define_id!(PinId);
define_id!(WireId);
define_id!(JunctionId);
define_id!(LabelId);
define_id!(PowerPortId);
define_id!(NoConnectId);
define_id!(BusId);
define_id!(NetId);
define_id!(NetClassId);
define_id!(FootprintId);
define_id!(PadId);
define_id!(TrackId);
define_id!(ViaId);
define_id!(ZoneId);
define_id!(KeepoutId);
define_id!(RuleId);

/// Monotonic ID allocator persisted with the design document so IDs never collide
/// or change when reference designators or net names are edited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdAllocator {
    next: u64,
}

impl Default for IdAllocator {
    fn default() -> Self {
        Self { next: 1 }
    }
}

impl IdAllocator {
    pub fn next_raw(&mut self) -> u64 {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        id
    }

    pub fn ensure_above(&mut self, id: u64) {
        if self.next <= id {
            self.next = id.saturating_add(1);
        }
    }
}
