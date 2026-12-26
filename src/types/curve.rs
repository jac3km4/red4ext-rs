use std::marker::PhantomData;

use crate::raw::root::RED4ext as red;

#[derive(Debug)]
#[repr(transparent)]
/// Opaque typed curve data.
///
/// `T` identifies the curve's value type; point access and evaluation are not exposed.
/// Drop releases the curve's owned buffer through its native allocator, if present.
///
/// SDK: [CurveData](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/NativeTypes.hpp).
pub struct Curve<T>(red::CurveData, PhantomData<T>);

impl<T> Drop for Curve<T> {
    fn drop(&mut self) {
        // CurveData's implicit SDK destructor destroys its RawBuffer member.
        unsafe { self.0.buffer.destruct() }
    }
}

#[derive(Debug)]
#[repr(C, align(8))]
/// Opaque multichannel curve value.
///
/// `T` identifies the value type; channel access and evaluation are not exposed.
pub struct MultiChannelCurve<T>([u8; 56], PhantomData<T>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multichannel_curve_layout() {
        assert_eq!(std::mem::size_of::<MultiChannelCurve<f32>>(), 56);
        assert_eq!(std::mem::align_of::<MultiChannelCurve<f32>>(), 8);
    }

    #[test]
    fn curve_drops_owned_raw_buffer() {
        crate::test_support::reset_frees();
        let mut byte = 0u8;
        let data = std::ptr::from_mut(&mut byte).cast();
        let curve = Curve::<f32>(
            red::CurveData {
                buffer: crate::test_support::owned_raw_buffer(data),
                ..Default::default()
            },
            PhantomData,
        );
        drop(curve);
        assert_eq!(crate::test_support::frees(), [data as usize]);
    }

    #[test]
    fn empty_curve_drop_needs_no_engine() {
        drop(Curve::<f32>(red::CurveData::default(), PhantomData));
    }
}
