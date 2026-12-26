use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::{ManuallyDrop, size_of};
use std::ptr;

use crate::VoidPtr;
use crate::raw::root::RED4ext as red;

pub(crate) type NativeAllocator = red::Memory::IAllocator;
pub(crate) type Allocation = red::Memory::AllocationResult;

// MSVC x64 C++ member functions return structs via a hidden pointer passed after
// `this`, while Rust's bindgen vtable fields use the C ABI's hidden-pointer-first
// layout. Test mocks use the real member layout so the C++ bridge exercises it.
pub(crate) type MemberAlloc = unsafe extern "C" fn(*const NativeAllocator, *mut Allocation, u64);
pub(crate) type MemberAllocAligned =
    unsafe extern "C" fn(*const NativeAllocator, *mut Allocation, u64, u32);
pub(crate) type MemberRealloc =
    unsafe extern "C" fn(*const NativeAllocator, *mut Allocation, *mut Allocation, u64);
pub(crate) type MemberReallocAligned =
    unsafe extern "C" fn(*const NativeAllocator, *mut Allocation, *mut Allocation, u64, u32);

pub(crate) const fn member_sret<F, G>(f: F) -> G {
    assert!(size_of::<F>() == size_of::<G>());
    let f = ManuallyDrop::new(f);
    unsafe { std::mem::transmute_copy(&f) }
}

thread_local! {
    static FREES: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

#[repr(C)]
struct RawAllocatorVtable {
    realloc_aligned: unsafe extern "C" fn(*const (), VoidPtr, u32, u32) -> VoidPtr,
    free: unsafe extern "C" fn(*const (), VoidPtr),
    get_allocator: unsafe extern "C" fn(*const ()) -> *mut NativeAllocator,
}

unsafe extern "C" fn get_allocator(this: *const ()) -> *mut NativeAllocator {
    // RawBufferAllocator embeds an IAllocator (its vtable word), not a pointer
    // to an IAllocator, immediately after its own vtable word.
    unsafe { this.cast::<u64>().add(1).cast_mut().cast() }
}

unsafe extern "C" fn free_buffer(this: *const (), memory: VoidPtr) {
    let allocator = unsafe { get_allocator(this) };
    let mut allocation = Allocation { memory, size: 0 };
    unsafe { ((*(*allocator).vtable_).IAllocator_Free)(allocator, &mut allocation) };
}

unsafe extern "C" fn realloc_buffer(_: *const (), _: VoidPtr, _: u32, _: u32) -> VoidPtr {
    ptr::null_mut()
}

unsafe extern "C" fn alloc(_: *const NativeAllocator, out: *mut Allocation, _: u64) {
    unsafe { out.write(Allocation::default()) };
}

unsafe extern "C" fn alloc_aligned(
    _: *const NativeAllocator,
    out: *mut Allocation,
    _: u64,
    _: u32,
) {
    unsafe { out.write(Allocation::default()) };
}

unsafe extern "C" fn realloc(
    _: *const NativeAllocator,
    out: *mut Allocation,
    _: *mut Allocation,
    _: u64,
) {
    unsafe { out.write(Allocation::default()) };
}

unsafe extern "C" fn realloc_aligned(
    _: *const NativeAllocator,
    out: *mut Allocation,
    _: *mut Allocation,
    _: u64,
    _: u32,
) {
    unsafe { out.write(Allocation::default()) };
}

unsafe extern "C" fn free_allocation(_: *const NativeAllocator, allocation: *mut Allocation) {
    FREES.with(|frees| {
        frees
            .borrow_mut()
            .push(unsafe { (*allocation).memory } as usize)
    });
}

unsafe extern "C" fn sub_28(_: *const NativeAllocator, _: VoidPtr) {}

unsafe extern "C" fn get_handle(_: *const NativeAllocator) -> u32 {
    0
}

static ALLOCATOR_VTABLE: red::Memory::IAllocator__bindgen_vtable =
    red::Memory::IAllocator__bindgen_vtable {
        IAllocator_Alloc: member_sret(alloc as MemberAlloc),
        IAllocator_AllocAligned: member_sret(alloc_aligned as MemberAllocAligned),
        IAllocator_Realloc: member_sret(realloc as MemberRealloc),
        IAllocator_ReallocAligned: member_sret(realloc_aligned as MemberReallocAligned),
        IAllocator_Free: free_allocation,
        IAllocator_sub_28: sub_28,
        IAllocator_GetHandle: get_handle,
    };

/// Builds a `RawBuffer` that reports `data` as freed through the fake allocator.
pub(crate) fn owned_raw_buffer(data: VoidPtr) -> red::RawBuffer {
    static VTABLE: RawAllocatorVtable = RawAllocatorVtable {
        realloc_aligned: realloc_buffer,
        free: free_buffer,
        get_allocator,
    };
    red::RawBuffer {
        data,
        size: 1,
        alignment: 8,
        allocator: [
            ptr::from_ref(&VTABLE) as u64,
            ptr::from_ref(&ALLOCATOR_VTABLE) as u64,
        ],
    }
}

pub(crate) fn reset_frees() {
    FREES.with(|frees| frees.borrow_mut().clear());
}

pub(crate) fn frees() -> Vec<usize> {
    FREES.with(|frees| frees.borrow().clone())
}

pub(crate) fn allocator_vtable() -> *const red::Memory::IAllocator__bindgen_vtable {
    &ALLOCATOR_VTABLE
}

thread_local! {
    static HEAP_ALLOCATIONS: RefCell<HashMap<usize, Layout>> = RefCell::new(HashMap::new());
}

fn heap_allocate(size: u64, alignment: u32) -> Allocation {
    let Ok(size) = usize::try_from(size) else {
        return Allocation::default();
    };
    let Ok(layout) = Layout::from_size_align(size, alignment as usize) else {
        return Allocation::default();
    };
    let memory = unsafe { alloc_zeroed(layout) };
    if memory.is_null() {
        return Allocation::default();
    }
    HEAP_ALLOCATIONS.with(|allocs| allocs.borrow_mut().insert(memory as usize, layout));
    Allocation {
        memory: memory.cast(),
        size,
    }
}

unsafe extern "C" fn heap_alloc(_: *const NativeAllocator, out: *mut Allocation, size: u64) {
    unsafe { out.write(heap_allocate(size, 8)) };
}

unsafe extern "C" fn heap_alloc_aligned(
    _: *const NativeAllocator,
    out: *mut Allocation,
    size: u64,
    alignment: u32,
) {
    unsafe { out.write(heap_allocate(size, alignment)) };
}

unsafe extern "C" fn heap_realloc(
    _: *const NativeAllocator,
    out: *mut Allocation,
    _: *mut Allocation,
    _: u64,
) {
    unsafe { out.write(Allocation::default()) };
}

unsafe extern "C" fn heap_realloc_aligned(
    _: *const NativeAllocator,
    out: *mut Allocation,
    _: *mut Allocation,
    _: u64,
    _: u32,
) {
    unsafe { out.write(Allocation::default()) };
}

unsafe extern "C" fn heap_free(_: *const NativeAllocator, allocation: *mut Allocation) {
    let memory = unsafe { (*allocation).memory };
    let Some(layout) =
        HEAP_ALLOCATIONS.with(|allocs| allocs.borrow_mut().remove(&(memory as usize)))
    else {
        panic!("freeing untracked test allocation");
    };
    unsafe { dealloc(memory.cast(), layout) };
}

unsafe extern "C" fn heap_sub_28(_: *const NativeAllocator, _: VoidPtr) {}
unsafe extern "C" fn heap_get_handle(_: *const NativeAllocator) -> u32 {
    0
}

static HEAP_ALLOCATOR_VTABLE: red::Memory::IAllocator__bindgen_vtable =
    red::Memory::IAllocator__bindgen_vtable {
        IAllocator_Alloc: member_sret(heap_alloc as MemberAlloc),
        IAllocator_AllocAligned: member_sret(heap_alloc_aligned as MemberAllocAligned),
        IAllocator_Realloc: member_sret(heap_realloc as MemberRealloc),
        IAllocator_ReallocAligned: member_sret(heap_realloc_aligned as MemberReallocAligned),
        IAllocator_Free: heap_free,
        IAllocator_sub_28: heap_sub_28,
        IAllocator_GetHandle: heap_get_handle,
    };

pub(crate) fn heap_allocator_vtable() -> usize {
    ptr::from_ref(&HEAP_ALLOCATOR_VTABLE) as usize
}

pub(crate) fn reset_heap_allocations() {
    HEAP_ALLOCATIONS.with(|allocs| allocs.borrow_mut().clear());
}

pub(crate) fn heap_allocation_count() -> usize {
    HEAP_ALLOCATIONS.with(|allocs| allocs.borrow().len())
}
