use std::hash::Hash;
use std::marker::PhantomData;
use std::path::Path;

use thiserror::Error;

use crate::raw::root::RED4ext::{self as red};
use crate::{NativeRepr, fnv1a64};

/// Maximum normalized resource-path length in UTF-8 bytes.
pub const MAX_LENGTH: usize = 216;

/// A resource's archive-path hash, typed by the expected resource `T`.
///
/// Corresponds to REDscript `raRef<T>`. Stores no loaded resource and does not
/// start loading when constructed or copied. Equality compares path hashes.
///
/// SDK: [RaRef](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/ResourceReference.hpp).
#[derive(Debug, Default, Clone, Copy)]
#[repr(transparent)]
pub struct RaRef<T>(red::RaRef, PhantomData<T>);

impl<T> RaRef<T> {
    /// Creates a reference from an archive-relative path, such as `base/mod/item.ent`.
    ///
    /// Normalizes ASCII case and path separators before hashing. Returns an error
    /// for an empty, overlong, non-UTF-8, or noncanonical path. Does not check that
    /// the resource exists or has type `T`.
    pub fn new(path: impl AsRef<Path>) -> Result<Self, ResourcePathError> {
        Ok(Self(
            red::RaRef {
                path: red::ResourcePath {
                    hash: encode_path(path)?,
                },
            },
            PhantomData,
        ))
    }
}

impl<T> PartialEq for RaRef<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0.path.hash.eq(&other.0.path.hash)
    }
}

impl<T> Eq for RaRef<T> {}

impl<T> PartialOrd for RaRef<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for RaRef<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.path.hash.cmp(&other.0.path.hash)
    }
}

impl<T> Hash for RaRef<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.path.hash.hash(state);
    }
}

#[derive(Debug, Default)]
#[repr(transparent)]
/// An untyped resource-path token (`ResRef` in REDscript).
///
/// Like [`RaRef`], this identifies an archive resource without loading it.
/// Use it for script APIs expecting `ResRef` rather than a typed `raRef<T>`.
///
/// SDK: [ResRef](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Scripting/Natives/Generated/red/ResourceReferenceScriptToken.hpp).
pub struct ResRef(red::ResRef);

impl ResRef {
    /// Creates a token from an archive-relative path using [`RaRef::new`]'s
    /// normalization and validation rules. Does not check resource existence.
    pub fn new(path: impl AsRef<Path>) -> Result<Self, ResourcePathError> {
        Ok(Self(red::ResRef {
            resource: red::RaRef {
                path: red::ResourcePath {
                    hash: encode_path(path)?,
                },
            },
        }))
    }
}

impl PartialEq for ResRef {
    fn eq(&self, other: &Self) -> bool {
        self.0.resource.path.hash.eq(&other.0.resource.path.hash)
    }
}

impl Eq for ResRef {}

impl PartialOrd for ResRef {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ResRef {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.resource.path.hash.cmp(&other.0.resource.path.hash)
    }
}

impl Hash for ResRef {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.resource.path.hash.hash(state);
    }
}

impl Clone for ResRef {
    fn clone(&self) -> Self {
        Self(red::ResRef {
            resource: self.0.resource,
        })
    }
}

unsafe impl NativeRepr for ResRef {
    const NAME: &'static str = "redResourceReferenceScriptToken";
}

fn encode_path(path: impl AsRef<Path>) -> Result<u64, ResourcePathError> {
    let input = path
        .as_ref()
        .to_str()
        .ok_or(ResourcePathError::InvalidUnicode)?;
    let input = input
        .trim_start_matches(['\'', '\"'])
        .trim_end_matches(['\'', '\"'])
        .trim_start_matches(['/', '\\'])
        .trim_end_matches(['/', '\\']);

    let mut sanitized = String::new();
    for component in input.split(['/', '\\']).filter(|comp| !comp.is_empty()) {
        if component == "." || component == ".." || component.contains(':') {
            return Err(ResourcePathError::NotCanonical);
        }
        if !sanitized.is_empty() {
            sanitized.push('\\');
        }
        sanitized.push_str(&component.to_ascii_lowercase());
    }
    if sanitized.is_empty() {
        return Err(ResourcePathError::Empty);
    }
    if sanitized.len() > self::MAX_LENGTH {
        return Err(ResourcePathError::TooLong);
    }
    Ok(fnv1a64(sanitized.as_bytes()))
}

/// A resource path could not be normalized into a valid archive path.
#[derive(Debug, Error)]
pub enum ResourcePathError {
    /// No path components remain after normalization.
    #[error("resource path should not be empty")]
    Empty,
    /// The normalized path exceeds [`MAX_LENGTH`] UTF-8 bytes.
    #[error("resource path should be less than {} characters", self::MAX_LENGTH)]
    TooLong,
    /// The path contains components other than normal archive names, such as `..`.
    #[error(
        "resource path should be an absolute canonical path in an archive e.g. 'base\\mod\\character.ent'"
    )]
    NotCanonical,
    /// The input path cannot be represented as UTF-8.
    #[error("resource path should be valid UTF-8")]
    InvalidUnicode,
}

/// Creates a [`ResRef`](crate::types::ResRef) from slash-separated path literals,
/// returning a `Result` from path validation.
#[macro_export]
macro_rules! res_ref {
    ($base:expr, /$lit:literal $($tt:tt)*) => {
        $crate::res_ref!($base.join($lit), $($tt)*)
    };
    ($base:expr, ) => {
        $base
    };
    ($lit:literal $($tt:tt)*) => {
        $crate::types::ResRef::new(
            $crate::res_ref!(::std::path::Path::new($lit), $($tt)*)
        )
    };
}

#[derive(Debug)]
#[repr(transparent)]
/// A resource path with a shared loading token for resource type `T`.
///
/// Unlike [`RaRef`], this can retain a resource's loading state and loaded handle.
/// Nonempty references must be dropped while the game's resource systems are available.
/// Loading and resource access are not currently exposed by this wrapper.
///
/// SDK: [ResourceReference](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/ResourceReference.hpp).
pub struct ResourceRef<T>(red::ResourceReference<T>);

impl<T> Drop for ResourceRef<T> {
    fn drop(&mut self) {
        // SAFETY: This transparent wrapper owns one SDK resource reference. The
        // bridge uses the pinned SDK's T-independent token/handle destruction
        // ABI (documented in deps/bridge/README.md), including its allocators.
        unsafe {
            crate::raw::root::red4ext_rs_destroy_resource_ref(
                std::ptr::from_mut(&mut self.0).cast(),
            );
        }
    }
}

#[derive(Debug, Default, Copy, Clone)]
#[repr(transparent)]
/// An opaque engine message resource path for native API interoperability.
///
/// SDK: [MessageResourcePath](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/NativeTypes.hpp).
pub struct MessageResourcePath(red::MessageResourcePath);

#[cfg(test)]
mod tests {
    use super::{ResRef, ResourceRef, encode_path};
    use crate::fnv1a64;

    #[test]
    fn empty_resource_ref_drop() {
        // A default SDK reference has a null token and needs no game systems.
        let resource = ResourceRef::<u8>(Default::default());
        assert_eq!(std::mem::size_of_val(&resource), 0x18);
        drop(resource);
    }

    #[test]
    fn resource_path() {
        const TOO_LONG: &str = "base\\some\\archive\\path\\that\\is\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\very\\long\\and\\above\\216\\bytes";
        assert!(TOO_LONG.len() > super::MAX_LENGTH);
        assert!(encode_path(TOO_LONG).is_err());

        assert_eq!(
            encode_path("\'base/somewhere/in/archive/\'").unwrap(),
            fnv1a64(b"base\\somewhere\\in\\archive")
        );
        assert_eq!(
            encode_path("\"MULTI\\\\SOMEWHERE\\\\IN\\\\ARCHIVE\"").unwrap(),
            fnv1a64(b"multi\\somewhere\\in\\archive")
        );
        assert!(encode_path("..\\somewhere\\in\\archive\\custom.ent").is_err());
        assert!(encode_path("base\\somewhere\\in\\archive\\custom.ent").is_ok());
        assert!(encode_path("custom.ent").is_ok());
        assert!(encode_path(".custom.ent").is_ok());
    }

    #[test]
    fn res_path() {
        assert!(res_ref!("").is_err());
        assert!(res_ref!(".." / "somewhere" / "in" / "archive" / "custom.ent").is_err());
        assert!(res_ref!("base" / "somewhere" / "in" / "archive" / "custom.ent").is_ok());
        assert!(res_ref!("custom.ent").is_ok());
        assert!(res_ref!(".custom.ent").is_ok());

        assert_eq!(
            res_ref!("base" / "somewhere" / "in" / "archive" / "custom.ent").unwrap(),
            ResRef::new(std::path::Path::new(
                "base\\somewhere\\in\\archive\\custom.ent"
            ))
            .unwrap()
        );
        assert_eq!(
            res_ref!("custom.ent").unwrap(),
            ResRef::new(std::path::Path::new("custom.ent")).unwrap()
        );
        assert_eq!(
            res_ref!(".custom.ent").unwrap(),
            ResRef::new(std::path::Path::new(".custom.ent")).unwrap()
        );
    }

    #[test]
    fn rejects_noncanonical_components() {
        for path in [
            "base/./file.ent",
            "./file.ent",
            "base/../file.ent",
            "C:\\base\\file.ent",
            "base/file.ent:stream",
        ] {
            assert!(
                matches!(
                    encode_path(path),
                    Err(super::ResourcePathError::NotCanonical)
                ),
                "{path:?}"
            );
        }
        assert!(matches!(
            encode_path(""),
            Err(super::ResourcePathError::Empty)
        ));
    }
}
