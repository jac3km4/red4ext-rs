use std::sync::atomic::{AtomicU32, Ordering};

use super::IAllocator;
use crate::VoidPtr;
use crate::raw::root::RED4ext as red;

#[derive(Debug)]
#[repr(transparent)]
/// Opaque data buffer.
///
/// Drop releases raw storage through its native allocator, if present.
///
/// SDK: [DataBuffer](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Buffer.hpp).
pub struct DataBuffer(red::DataBuffer);

impl Drop for DataBuffer {
    fn drop(&mut self) {
        // DataBuffer's implicit SDK destructor destroys its RawBuffer member only.
        unsafe { self.0.buffer.destruct() }
    }
}

#[derive(Debug)]
#[repr(transparent)]
/// Opaque deferred data buffer.
///
/// Drop releases temporary storage and the shared reference to loaded data.
/// This wrapper does not expose the SDK's asynchronous loading operations.
///
/// SDK: [DeferredDataBuffer](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Buffer.hpp).
pub struct DeferredDataBuffer(red::DeferredDataBuffer);

impl Drop for DeferredDataBuffer {
    fn drop(&mut self) {
        // C++ members are destroyed in reverse declaration order: raw, then temp.
        unsafe {
            release_raw_buffer(&mut self.0.raw._base._base, |shared| {
                let dec_weak =
                    crate::fn_from_hash!(Handle_DecWeakRef, unsafe extern "C" fn(VoidPtr));
                dec_weak(std::ptr::from_mut(shared).cast());
            });
            self.0.temp.destruct();
        }
    }
}

// Mirrors SharedPtr::~SharedPtr, SharedPtrBase::DecRef/Destroy and Memory::Delete.
// The weak-release callback may free the control block, but must preserve instance.
unsafe fn release_raw_buffer(
    shared: &mut red::SharedPtrBase<red::RawBuffer>,
    dec_weak: impl FnOnce(&mut red::SharedPtrBase<red::RawBuffer>),
) {
    if shared.refCount.is_null() {
        return;
    }
    let strong = unsafe { AtomicU32::from_ptr(&raw mut (*shared.refCount).strongRefs) };
    if strong.fetch_sub(1, Ordering::SeqCst) != 1 {
        return;
    }
    dec_weak(shared);
    unsafe {
        // Memory::Delete captures the dynamic allocator before destroying the buffer.
        let allocator = (*shared.instance).GetAllocator().cast::<IAllocator>();
        (*shared.instance).destruct();
        (*allocator).free(shared.instance);
    }
    shared.instance = std::ptr::null_mut();
    shared.refCount = std::ptr::null_mut();
}

#[derive(Debug, Default, Clone, Copy)]
#[repr(transparent)]
/// Opaque, copyable shared data buffer value.
///
/// No buffer access or ownership operations are exposed.
///
/// SDK: [SharedDataBuffer](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Buffer.hpp).
pub struct SharedDataBuffer(red::SharedDataBuffer);

#[cfg(test)]
mod tests {
    use std::ptr;

    use super::*;
    use crate::test_support::{allocator_vtable, frees, owned_raw_buffer, reset_frees};

    #[test]
    fn data_buffer_destroys_owned_raw_member() {
        reset_frees();
        let mut byte = 0u8;
        let data = ptr::from_mut(&mut byte).cast();
        drop(DataBuffer(red::DataBuffer {
            buffer: owned_raw_buffer(data),
            unk20: 0,
        }));
        assert_eq!(frees(), [data as usize]);
    }

    #[test]
    fn raw_buffer_without_allocator_does_not_free_borrowed_data() {
        reset_frees();
        let mut byte = 0u8;
        let mut raw = owned_raw_buffer(ptr::from_mut(&mut byte).cast());
        raw.allocator = [0, 0];
        drop(DataBuffer(red::DataBuffer {
            buffer: raw,
            unk20: 0,
        }));
        assert!(frees().is_empty());
    }

    #[test]
    fn deferred_buffer_destroys_temp_and_releases_nonlast_shared_owner() {
        reset_frees();
        let mut byte = 0u8;
        let data = ptr::from_mut(&mut byte).cast();
        let mut count = red::RefCnt {
            strongRefs: 2,
            weakRefs: 1,
        };
        let mut raw = red::RawBuffer::default();
        let mut deferred = red::DeferredDataBuffer {
            temp: owned_raw_buffer(data),
            ..Default::default()
        };
        deferred.raw._base._base.instance = &mut raw;
        deferred.raw._base._base.refCount = &mut count;
        drop(DeferredDataBuffer(deferred));
        assert_eq!(count.strongRefs, 1);
        assert_eq!(count.weakRefs, 1);
        assert_eq!(frees(), [data as usize]);
    }

    #[test]
    fn last_shared_owner_destroys_payload_then_frees_object() {
        reset_frees();
        let mut byte = 0u8;
        let data = ptr::from_mut(&mut byte).cast();
        let mut raw = owned_raw_buffer(data);
        let allocator = unsafe { raw.GetAllocator() };
        assert_eq!(allocator, ptr::from_mut(&mut raw.allocator[1]).cast());
        assert_eq!(unsafe { (*allocator).vtable_ }, allocator_vtable());
        let object = ptr::from_mut(&mut raw);
        let mut count = red::RefCnt {
            strongRefs: 1,
            weakRefs: 2,
        };
        let mut shared = red::SharedPtrBase {
            instance: object,
            refCount: &mut count,
            ..Default::default()
        };
        unsafe {
            release_raw_buffer(&mut shared, |shared| {
                assert_eq!((*shared.refCount).strongRefs, 0);
                (*shared.refCount).weakRefs -= 1;
            });
        }
        assert_eq!(count.strongRefs, 0);
        assert_eq!(count.weakRefs, 1);
        assert!(shared.instance.is_null());
        assert!(shared.refCount.is_null());
        assert_eq!(frees(), [data as usize, object as usize]);
    }

    #[test]
    fn empty_native_members_need_no_engine() {
        drop(DataBuffer(red::DataBuffer::default()));
        drop(DeferredDataBuffer(red::DeferredDataBuffer::default()));
        let mut shared = red::SharedPtrBase::default();
        unsafe { release_raw_buffer(&mut shared, |_| panic!("empty weak release")) };
    }
}
