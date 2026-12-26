use std::fmt;
use std::hash::Hash;

use crate::raw::root::RED4ext as red;

/// Entity identifier.
///
/// SDK: [ent::EntityID](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Scripting/Natives/entEntityID.hpp).
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct EntityId(red::ent::EntityID);

impl EntityId {
    /// Returns whether the identifier is nonzero; does not check entity existence.
    #[inline]
    pub const fn is_defined(self) -> bool {
        self.0.hash != 0
    }

    /// Returns whether a nonzero identifier is above the SDK's dynamic range.
    #[inline]
    pub const fn is_static(self) -> bool {
        self.0.hash != 0 && self.0.hash > red::ent::EntityID_DynamicUpperBound
    }

    /// Returns whether a nonzero identifier is in the SDK's dynamic range.
    #[inline]
    pub const fn is_dynamic(self) -> bool {
        self.0.hash != 0 && self.0.hash <= red::ent::EntityID_DynamicUpperBound
    }

    /// Returns whether the identifier is in the SDK's persistable range.
    /// This classifies the ID; it does not persist an entity.
    #[inline]
    pub const fn is_persistable(self) -> bool {
        self.0.hash >= red::ent::EntityID_PersistableLowerBound
            && self.0.hash < red::ent::EntityID_PersistableUpperBound
    }

    /// Returns whether the identifier is nonzero and outside the persistable range.
    #[inline]
    pub const fn is_transient(self) -> bool {
        self.0.hash != 0 && !self.is_persistable()
    }
}

impl PartialEq for EntityId {
    fn eq(&self, other: &Self) -> bool {
        self.0.hash == other.0.hash
    }
}

impl Eq for EntityId {}

impl PartialOrd for EntityId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for EntityId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.hash.cmp(&other.0.hash)
    }
}

impl Hash for EntityId {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash.hash(state);
    }
}

impl Default for EntityId {
    fn default() -> Self {
        Self(red::ent::EntityID { hash: 0 })
    }
}

impl From<u64> for EntityId {
    fn from(hash: u64) -> Self {
        Self(red::ent::EntityID { hash })
    }
}

impl From<EntityId> for u64 {
    fn from(EntityId(red::ent::EntityID { hash }): EntityId) -> Self {
        hash
    }
}

struct EntityFlags<'a>(&'a EntityId);

impl fmt::Debug for EntityFlags<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut attrs = f.debug_set();
        if self.0.is_defined() {
            if self.0.is_dynamic() {
                attrs.entry(&"dynamic");
            } else {
                attrs.entry(&"static");
            }
            if self.0.is_transient() {
                attrs.entry(&"transient");
            }
        }
        if self.0.is_persistable() {
            attrs.entry(&"persistable");
        }
        attrs.finish()
    }
}

impl fmt::Debug for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EntityId")
            .field("hash", &self.0.hash)
            .field("flags", &EntityFlags(self))
            .finish_non_exhaustive()
    }
}

/// Displays the numeric ID with `P` (persistable), `D` (dynamic), `T` (transient),
/// and `S` (static) flags, or `undefined` for zero.
impl std::fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.is_defined(), self.is_persistable()) {
            (true, persistable) => {
                write!(
                    f,
                    "{} {}",
                    self.0.hash,
                    match (persistable, self.is_dynamic(), self.is_transient()) {
                        (true, true, true) => "(P|D|T)",
                        (true, true, false) => "(P|D)",
                        (true, false, true) => "(P|S|T)",
                        (true, false, false) => "(P|S)",
                        (false, true, true) => "(D|T)",
                        (false, true, false) => "(D)",
                        (false, false, true) => "(S|T)",
                        (false, false, false) => "(S)",
                    }
                )
            }
            (false, false) => write!(f, "undefined"),
            (false, true) => write!(f, "undefined (P)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::EntityId;

    #[test]
    fn debug_formatting() {
        let id = EntityId::from(1);
        let debug = format!("{id:?}");
        assert!(debug.starts_with("EntityId {"));
        assert!(debug.contains("flags: {"));
    }

    #[test]
    fn boundaries_and_display() {
        use crate::raw::root::RED4ext as red;

        let zero = EntityId::default();
        assert!(!zero.is_defined());
        assert!(!zero.is_static());
        assert!(!zero.is_dynamic());
        assert!(!zero.is_transient());
        assert_eq!(format!("{zero}"), "undefined");

        let dynamic = EntityId::from(red::ent::EntityID_DynamicUpperBound);
        assert!(dynamic.is_dynamic());
        assert!(!dynamic.is_static());
        let static_id = EntityId::from(red::ent::EntityID_DynamicUpperBound + 1);
        assert!(static_id.is_static());
        assert!(!static_id.is_dynamic());

        let persistable = EntityId::from(red::ent::EntityID_PersistableLowerBound);
        assert!(persistable.is_persistable());
        assert!(!persistable.is_transient());
        let before = EntityId::from(red::ent::EntityID_PersistableLowerBound - 1);
        assert!(!before.is_persistable());
        assert!(before.is_transient());
        let upper = EntityId::from(red::ent::EntityID_PersistableUpperBound);
        assert!(!upper.is_persistable());
        assert_eq!(format!("{zero:?}").contains("persistable"), false);
    }
}
