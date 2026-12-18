#pragma once

#include <cstdint>

#include <RED4ext/Memory/Allocators.hpp>

// Dispatches IAllocator::AllocAligned with the SDK's C++ member ABI.
extern "C" void* red4ext_rs_allocator_alloc_aligned(
    const RED4ext::Memory::IAllocator* allocator, uint64_t size, uint32_t alignment) noexcept;

// The caller transfers one ResourceReference<T> owner, with the pinned SDK layout.
extern "C" void red4ext_rs_destroy_resource_ref(void* resource_ref) noexcept;
