use const_combine::bounded::const_combine as combine;

use crate::NativeRepr;

/// Inline fixed-capacity array with a logical element count.
///
/// Conversion from `[T; N]` fills the array. [`NativeRepr`] names are supported
/// only for capacities 1 through 8.
///
/// SDK: [array RTTI](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/RTTITypes.hpp).
#[derive(Debug)]
#[repr(C)]
pub struct StaticArray<T, const N: usize> {
    entries: [T; N],
    size: u32,
}

const fn const_digit_str<const N: usize>() -> &'static str {
    match N {
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        7 => "7",
        8 => "8",
        _ => unimplemented!(),
    }
}

unsafe impl<T: NativeRepr, const N: usize> NativeRepr for StaticArray<T, N> {
    const NAME: &'static str = combine!(
        combine!(combine!("[", const_digit_str::<N>()), "]"),
        T::NAME
    );
}

impl<T, const N: usize> From<[T; N]> for StaticArray<T, N> {
    fn from(entries: [T; N]) -> Self {
        Self {
            size: u32::try_from(entries.len()).expect("StaticArray length exceeds u32"),
            entries,
        }
    }
}

impl<T: Copy, const N: usize> Copy for StaticArray<T, N> {}

impl<T: Clone, const N: usize> Clone for StaticArray<T, N> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            size: self.size,
        }
    }
}

impl<T: Default, const N: usize> Default for StaticArray<T, N> {
    fn default() -> Self {
        Self {
            entries: std::array::from_fn(|_| T::default()),
            size: 0,
        }
    }
}

impl<T: PartialEq, const N: usize> PartialEq for StaticArray<T, N> {
    fn eq(&self, other: &Self) -> bool {
        self.entries() == other.entries()
    }
}

impl<T: Eq, const N: usize> Eq for StaticArray<T, N> {}

impl<T, const N: usize> std::ops::Deref for StaticArray<T, N> {
    type Target = [T];

    fn deref(&self) -> &Self::Target {
        self.entries()
    }
}

impl<T, const N: usize> AsRef<[T]> for StaticArray<T, N> {
    fn as_ref(&self) -> &[T] {
        self.entries()
    }
}

impl<T, const N: usize> StaticArray<T, N> {
    /// Returns the elements within the logical size.
    #[inline]
    pub fn entries(&self) -> &[T] {
        &self.entries[..self.size as usize]
    }

    /// Returns the logical number of elements, not the capacity `N`.
    #[inline]
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Returns whether the logical size is zero.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }
}

#[cfg(test)]
mod tests {
    use super::StaticArray;

    #[test]
    fn conversion_and_slice_operations() {
        let array = StaticArray::from([1u16, 2, 3]);
        assert_eq!(array.size(), 3);
        assert!(!array.is_empty());
        assert_eq!(&*array, [1, 2, 3]);
        assert_eq!(array.as_ref(), [1, 2, 3]);
        assert_eq!(array, StaticArray::from([1u16, 2, 3]));
        assert!(StaticArray::<u8, 3>::default().is_empty());
        let copied = array;
        assert_eq!(copied, array);
    }
}
