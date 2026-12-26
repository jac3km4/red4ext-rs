use std::ffi::{CStr, CString};
use std::hash::{Hash, Hasher};
use std::{fmt, ops, ptr};

use crate::raw::root::RED4ext as red;

/// Owns an engine string.
/// Text construction, cloning, and drop require initialized engine string functions.
/// Dereferences to [`CStr`]; display and conversion to [`String`] decode UTF-8 lossily.
/// Equality, ordering, and hashing use the bytes before the first NUL.
///
/// SDK: [CString](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/CString.hpp).
#[repr(transparent)]
pub struct RedString(red::CString);

impl RedString {
    /// Creates a new empty string.
    #[inline]
    pub fn new() -> Self {
        Self(unsafe { red::CString::new(ptr::null_mut()) })
    }
}

impl Default for RedString {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for RedString {
    #[inline]
    fn clone(&self) -> Self {
        Self::from(self.as_ref())
    }
}

impl ops::Deref for RedString {
    type Target = CStr;

    #[inline]
    fn deref(&self) -> &Self::Target {
        unsafe { CStr::from_ptr(self.0.c_str()) }
    }
}

impl From<&red::CString> for RedString {
    #[inline]
    fn from(value: &red::CString) -> Self {
        Self(unsafe { red::CString::new5(value) })
    }
}

impl From<&CStr> for RedString {
    #[inline]
    fn from(value: &CStr) -> Self {
        Self(unsafe { red::CString::new1(value.as_ptr(), ptr::null_mut()) })
    }
}

/// Copies UTF-8 bytes using the length-aware engine constructor.
/// An embedded NUL ends the visible [`CStr`] view.
impl From<&str> for RedString {
    #[inline]
    fn from(value: &str) -> Self {
        assert!(
            value.len() <= 0x3FFF_FFFF,
            "RedString length exceeds 30-bit SDK limit"
        );
        Self(unsafe {
            red::CString::new2(value.as_ptr().cast(), value.len() as u32, ptr::null_mut())
        })
    }
}

impl From<CString> for RedString {
    #[inline]
    fn from(value: CString) -> Self {
        value.as_c_str().into()
    }
}

/// Copies text up to the first NUL, discarding any remaining bytes.
impl From<String> for RedString {
    #[inline]
    fn from(value: String) -> Self {
        Self::from(value.split('\0').next().unwrap_or(""))
    }
}

impl From<RedString> for String {
    #[inline]
    fn from(value: RedString) -> Self {
        value.to_string_lossy().into_owned()
    }
}

impl AsRef<CStr> for RedString {
    #[inline]
    fn as_ref(&self) -> &CStr {
        self
    }
}

impl fmt::Debug for RedString {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.as_ref())
    }
}

impl fmt::Display for RedString {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_string_lossy())
    }
}

impl Drop for RedString {
    #[inline]
    fn drop(&mut self) {
        unsafe { self.0.destruct() }
    }
}

impl PartialEq for RedString {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_ref() == other.as_ref()
    }
}

impl Eq for RedString {}

impl PartialOrd for RedString {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RedString {
    #[inline]
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.as_ref().cmp(other.as_ref())
    }
}

impl Hash for RedString {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_ref().hash(state);
    }
}
