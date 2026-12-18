#include "bridge.hpp"

#include <cstddef>
#include <memory>
#include <type_traits>

#include <RED4ext/Buffer.hpp>
#include <RED4ext/Containers/DynArray.hpp>
#include <RED4ext/HashMap.hpp>
#include <RED4ext/ISerializable.hpp>
#include <RED4ext/NativeTypes.hpp>
#include <RED4ext/RTTISystem.hpp>
#include <RED4ext/RTTITypes.hpp>
#include <RED4ext/ResourceReference.hpp>
#include <RED4ext/Scripting/CProperty.hpp>
#include <RED4ext/Scripting/Functions.hpp>
#include <RED4ext/Scripting/IScriptable.hpp>
#include <RED4ext/Scripting/Natives/GameTime.hpp>
#include <RED4ext/Scripting/Natives/entEntityID.hpp>
#include <RED4ext/Scripting/Stack.hpp>

namespace
{
static_assert(sizeof(RED4ext::CName) == 0x8);
static_assert(sizeof(RED4ext::CString) == 0x20);
static_assert(sizeof(RED4ext::DynArray<void*>) == 0x10);
static_assert(sizeof(RED4ext::HashMap<uint64_t, void*>) == 0x30);
static_assert(sizeof(RED4ext::RawBuffer) == 0x20);
static_assert(sizeof(RED4ext::CurveData<float>) == 0x38);
static_assert(offsetof(RED4ext::CurveData<float>, buffer) == 0x8);
static_assert(sizeof(RED4ext::Variant) == 0x18);
static_assert(sizeof(RED4ext::GameTime) == 0x4);
static_assert(sizeof(RED4ext::ent::EntityID) == 0x8);

static_assert(sizeof(RED4ext::rtti::IType) == 0x10);
static_assert(offsetof(RED4ext::rtti::IType, unk8) == 0x8);
static_assert(sizeof(RED4ext::CClass) == 0x2D0);
static_assert(offsetof(RED4ext::CClass, parent) == 0x10);
static_assert(offsetof(RED4ext::CClass, props) == 0x28);
static_assert(offsetof(RED4ext::CClass, funcs) == 0x48);
static_assert(offsetof(RED4ext::CClass, flags) == 0x70);
static_assert(sizeof(RED4ext::CProperty) == 0x30);
static_assert(offsetof(RED4ext::CProperty, type) == 0x0);
static_assert(offsetof(RED4ext::CProperty, name) == 0x8);
static_assert(offsetof(RED4ext::CProperty, group) == 0x10);
static_assert(offsetof(RED4ext::CProperty, valueOffset) == 0x20);
static_assert(offsetof(RED4ext::CProperty, flags) == 0x28);
static_assert(sizeof(RED4ext::CBaseFunction) == 0xF0);
static_assert(offsetof(RED4ext::CBaseFunction, fullName) == 0x8);
static_assert(offsetof(RED4ext::CBaseFunction, bytecode) == 0x78);

static_assert(sizeof(RED4ext::CStackType) == 0x10);
static_assert(sizeof(RED4ext::CStack) == 0x58);
static_assert(offsetof(RED4ext::CStack, args) == 0x30);
static_assert(offsetof(RED4ext::CStack, result) == 0x40);
static_assert(sizeof(RED4ext::CStackFrame) == 0xA8);
static_assert(offsetof(RED4ext::CStackFrame, code) == 0x0);
static_assert(offsetof(RED4ext::CStackFrame, func) == 0x8);
static_assert(offsetof(RED4ext::CStackFrame, data) == 0x30);
static_assert(offsetof(RED4ext::CStackFrame, dataType) == 0x38);
static_assert(offsetof(RED4ext::CStackFrame, context) == 0x40);
static_assert(offsetof(RED4ext::CStackFrame, parent) == 0x48);
static_assert(offsetof(RED4ext::CStackFrame, currentParam) == 0x62);

static_assert(sizeof(RED4ext::ISerializable) == 0x30);
static_assert(sizeof(RED4ext::IScriptable) == 0x40);
static_assert(sizeof(RED4ext::CRTTISystem) == 0x238);
static_assert(offsetof(RED4ext::CRTTISystem, types) == 0x10);
static_assert(offsetof(RED4ext::CRTTISystem, typesByAsyncId) == 0x40);
static_assert(offsetof(RED4ext::CRTTISystem, typeAsyncIds) == 0x70);

using ErasedResourceRef = RED4ext::ResourceReference<RED4ext::CResource>;
using ErasedToken = RED4ext::ResourceToken<RED4ext::CResource>;

// ResourceToken<T> is NOT polymorphic. Its only T-dependent members are self
// (WeakPtr) and resource (Handle). The SDK already erases token types in
// ResourceLoader::tokens and ResourceToken::dependencies. Handle destruction
// uses ISerializable's virtual destructor and dynamic allocator. See README.md.
struct DerivedResource : RED4ext::CResource
{
};
using DerivedToken = RED4ext::ResourceToken<DerivedResource>;
static_assert(!std::is_polymorphic_v<ErasedToken>);
static_assert(std::has_virtual_destructor_v<RED4ext::ISerializable>);
static_assert(sizeof(ErasedResourceRef) == 0x18);
static_assert(alignof(ErasedResourceRef) == alignof(RED4ext::ResourceReference<DerivedResource>));
static_assert(sizeof(ErasedResourceRef) == sizeof(RED4ext::ResourceReference<DerivedResource>));
static_assert(offsetof(ErasedResourceRef, token) == 0x8);
static_assert(sizeof(ErasedToken) == sizeof(DerivedToken));
static_assert(alignof(ErasedToken) == alignof(DerivedToken));
static_assert(offsetof(ErasedToken, resource) == offsetof(DerivedToken, resource));
static_assert(offsetof(ErasedToken, self) == offsetof(DerivedToken, self));
}

extern "C" void* red4ext_rs_allocator_alloc_aligned(
    const RED4ext::Memory::IAllocator* allocator, uint64_t size, uint32_t alignment) noexcept
{
    return allocator->AllocAligned(size, alignment).memory;
}

extern "C" void red4ext_rs_destroy_resource_ref(void* resource_ref) noexcept
{
    std::destroy_at(static_cast<ErasedResourceRef*>(resource_ref));
}
