#![doc = include_str!("../README.md")]
use std::any::TypeId;
use std::collections::HashMap;
use std::ffi::CString;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock};
use std::{ffi, fmt, mem, ptr};

pub use export::{
    ClassExport, ClassExportBuilder, ExportList, ExportNil, Exportable, GlobalExport, StructExport,
    StructExportBuilder,
};
use raw::root::{RED4ext as red, versioning};
use sealed::sealed;
use types::StaticArray;
pub use widestring::{U16CStr, widecstr as wcstr};

mod class;
mod export;
mod invocable;
mod raw;
mod repr;
mod systems;
#[cfg(test)]
mod test_support;

/// Rust wrappers for engine types.
/// Engine-backed allocation, RTTI, and singleton access require a live game runtime.
///
/// SDK: [SDK types](https://github.com/WopsS/RED4ext.SDK/tree/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext).
pub mod types;

pub use class::{ClassKind, ScriptClass, ScriptClassOps, class_kind};
pub use invocable::{
    AsReceiver, FunctionType, GlobalInvocable, GlobalMetadata, InvokeError, MethodInvocable,
    MethodMetadata,
};
pub use repr::{FromRepr, IntoRepr, NativeRepr};
pub use systems::{RttiRegistrator, RttiSystem, RttiSystemMut};

/// Address hashes for runtime relocation. Resolve only inside a running game.
///
/// SDK: [AddressHashes](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Detail/AddressHashes.hpp).
///
/// # Example
/// Resolve a hash to an address:
/// ```rust
/// use red4ext_rs::addr_hashes;
///
/// fn exec_hash() -> usize {
///     addr_hashes::resolve(addr_hashes::CBaseFunction_ExecuteNative)
/// }
/// ```
pub mod addr_hashes {
    pub use super::red::Detail::AddressHashes::*;

    /// Resolves an SDK address hash to a runtime address in the running game.
    #[inline]
    pub fn resolve(hash: u32) -> usize {
        unsafe { super::red::UniversalRelocBase::Resolve(hash) }
    }
}

#[doc(hidden)]
pub mod internal {
    use super::{Plugin, PluginOps, RttiRegistrator, SdkEnv};
    pub use crate::red::v1::{EMainReason, PluginHandle, PluginInfo, Sdk};

    /// Handles the loader's `Query` callback, ignoring null output storage.
    ///
    /// # Safety
    /// `info` must be null or point to writable, properly aligned `PluginInfo` storage.
    pub unsafe fn plugin_query<P: PluginOps>(info: *mut PluginInfo) {
        if info.is_null() {
            return;
        }
        unsafe { info.write(P::info().into_raw()) };
    }

    /// Handles the loader's `Main` callback.
    ///
    /// # Safety
    /// `sdk` must be null or point to a valid `Sdk` for the duration of this call.
    pub unsafe fn plugin_main<P: PluginOps>(
        handle: PluginHandle,
        reason: EMainReason::Type,
        sdk: *const Sdk,
        on_rtti_register: impl FnOnce(),
    ) -> bool {
        let Some(sdk) = (unsafe { sdk.as_ref() }) else {
            return false;
        };
        let sdk = *sdk;
        match reason {
            EMainReason::Load => {
                P::load(SdkEnv::new(handle, sdk));
                on_rtti_register();
            }
            EMainReason::Unload => {
                P::unload(SdkEnv::new(handle, sdk));
            }
            _ => {}
        }
        true
    }

    /// Returns the plugin's supported loader API version.
    pub fn plugin_supports<P: Plugin>() -> u32 {
        P::API_VERSION.into()
    }

    /// Registers the plugin's exports with the engine RTTI callbacks.
    pub fn register_plugin_exports<P: Plugin>() {
        extern "C" fn on_register<P: Plugin>() {
            let exports = P::exports();
            crate::Exportable::register(&exports);
        }
        extern "C" fn on_post_register<P: Plugin>() {
            let exports = P::exports();
            crate::Exportable::post_register(&exports);
        }
        RttiRegistrator::add(Some(on_register::<P>), Some(on_post_register::<P>));
    }
}

#[doc(hidden)]
pub type VoidPtr = *mut std::os::raw::c_void;

/// Plugin metadata, exports, and load/unload callbacks.
/// Export the entry points with [`export_plugin_symbols!`].
///
/// SDK: [PluginInfo](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/PluginInfo.hpp).
pub trait Plugin {
    /// The name of the plugin.
    const NAME: &'static U16CStr;
    /// The author of the plugin.
    const AUTHOR: &'static U16CStr;
    /// The version of the plugin.
    const VERSION: SemVer;
    /// The RED4ext SDK version the plugin was built with.
    const SDK: SdkVersion = SdkVersion::LATEST;
    /// Loader runtime requirement. Runtime-independent does not guarantee ABI
    /// compatibility across game updates.
    const RUNTIME: RuntimeVersion = RuntimeVersion::RUNTIME_INDEPENDENT;
    /// The RED4ext API version.
    const API_VERSION: ApiVersion = ApiVersion::LATEST;

    /// Definitions registered during the SDK's RTTI registration callbacks.
    /// Use [`exports!`] to collect classes and functions. Called separately for
    /// registration and post-registration; return the same definitions each time.
    fn exports() -> impl Exportable {
        ExportNil
    }

    /// Called when the plugin is loaded.
    /// Game systems and RTTI registration may not yet be ready.
    ///
    /// SDK: [Load](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/EMainReason.hpp).
    fn on_load(_env: &SdkEnv) {}
    /// Called when the plugin is unloaded.
    /// Release plugin-owned runtime resources before returning.
    ///
    /// SDK: [Unload](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/EMainReason.hpp).
    fn on_unload(_env: &SdkEnv) {}
}

/// Result of a [`StateHandler`].
/// Only update callbacks outside `Running` use the result to control repetition.
///
/// SDK: [GameState](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/GameState.hpp).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum StateHandlerResult {
    /// Continue updating on subsequent frames.
    Running = 0,
    /// Stop updating. Return this for enter and exit callbacks.
    Finished = 1,
}

/// Access to the SDK environment for any [`Plugin`].
#[sealed]
pub trait PluginOps: Plugin {
    /// Returns the SDK environment initialized before [`Plugin::on_load`].
    /// Use it only while the plugin is loaded.
    ///
    /// # Panics
    /// Panics if called before the plugin is loaded.
    fn env() -> &'static SdkEnv;

    #[doc(hidden)]
    fn info() -> PluginInfo;
    #[doc(hidden)]
    fn load(env: SdkEnv);
    #[doc(hidden)]
    fn unload(env: SdkEnv);
}

static PLUGIN_ENVS: OnceLock<Mutex<HashMap<TypeId, &'static SdkEnv>>> = OnceLock::new();

fn plugin_envs() -> &'static Mutex<HashMap<TypeId, &'static SdkEnv>> {
    PLUGIN_ENVS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Logs an error through the plugin's logger without the `log` feature, from
/// code that has no [`SdkEnv`]: each plugin module holds its own registry, so
/// this reaches the plugin that is running.
#[cfg(not(feature = "log"))]
fn log_error(message: &str) {
    if let Ok(envs) = plugin_envs().lock() {
        for env in envs.values() {
            env.error(message);
        }
    }
}

#[sealed]
impl<P> PluginOps for P
where
    P: Plugin + 'static,
{
    fn env() -> &'static SdkEnv {
        plugin_envs()
            .lock()
            .expect("plugin environment registry poisoned")
            .get(&TypeId::of::<P>())
            .expect("plugin environment not initialized")
    }

    #[inline]
    fn info() -> PluginInfo {
        PluginInfo::new(
            Self::NAME,
            Self::AUTHOR,
            Self::SDK,
            Self::VERSION,
            Self::RUNTIME,
        )
    }

    fn load(env: SdkEnv) {
        let key = TypeId::of::<P>();
        let mut envs = plugin_envs()
            .lock()
            .expect("plugin environment registry poisoned");
        assert!(
            !envs.contains_key(&key),
            "plugin environment should not be initialized"
        );
        envs.insert(key, Box::leak(Box::new(env)));
        drop(envs);

        #[cfg(feature = "log")]
        if log::set_logger(Self::env()).is_ok() {
            log::set_max_level(log::LevelFilter::Trace);
        }

        Self::on_load(Self::env());
    }

    fn unload(env: SdkEnv) {
        Self::on_unload(&env);
        plugin_envs()
            .lock()
            .expect("plugin environment registry poisoned")
            .remove(&TypeId::of::<P>());
    }
}

/// Exports `Query`, `Main`, and `Supports` for a [`Plugin`].
/// Required once per plugin DLL.
///
/// SDK: [Plugin example](https://github.com/WopsS/RED4ext.SDK/tree/2216befc23924b46996a9335043aebb31ba6a757/examples).
#[macro_export]
macro_rules! export_plugin_symbols {
    ($trait:ty) => {
        // The exports will not work in tests, so they are disabled here.
        #[cfg(not(test))]
        const _: () = {
            #[unsafe(no_mangle)]
            #[allow(non_snake_case, unused_variables)]
            unsafe extern "C" fn Query(info: *mut $crate::internal::PluginInfo) {
                unsafe { $crate::internal::plugin_query::<$trait>(info) };
            }

            #[unsafe(no_mangle)]
            #[allow(non_snake_case, unused_variables)]
            unsafe extern "C" fn Main(
                handle: $crate::internal::PluginHandle,
                reason: $crate::internal::EMainReason::Type,
                sdk: *const $crate::internal::Sdk,
            ) -> bool {
                unsafe {
                    $crate::internal::plugin_main::<$trait>(handle, reason, sdk, || {
                        $crate::internal::register_plugin_exports::<$trait>();
                    })
                }
            }

            #[unsafe(no_mangle)]
            #[allow(non_snake_case, unused_variables)]
            extern "C" fn Supports() -> u32 {
                $crate::internal::plugin_supports::<$trait>()
            }
        };
    };
}

/// Logging through the SDK logger.
/// Without the `log` feature, pass [`SdkEnv`] first: `log::info!(env, "loaded")`.
/// With `log` enabled, this is the `log` crate: `log::info!("loaded")`.
///
/// SDK: [Logger](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/Logger.hpp).
#[cfg(not(feature = "log"))]
pub mod log {
    #[doc(inline)]
    pub use crate::{
        __debug as debug, __error as error, __info as info, __trace as trace, __warn as warn,
    };

    /// Logs an info message: `log::info!(env, "loaded")`.
    #[doc(hidden)]
    #[macro_export]
    macro_rules! __info {
        ($env:expr, $($arg:tt)*) => {
            $env.info(format_args!($($arg)*))
        };
    }

    /// Logs a warning: `log::warn!(env, "unexpected value")`.
    #[doc(hidden)]
    #[macro_export]
    macro_rules! __warn {
        ($env:expr, $($arg:tt)*) => {
            $env.warn(format_args!($($arg)*))
        };
    }

    /// Logs an error: `log::error!(env, "operation failed")`.
    #[doc(hidden)]
    #[macro_export]
    macro_rules! __error {
        ($env:expr, $($arg:tt)*) => {
            $env.error(format_args!($($arg)*))
        };
    }

    /// Logs a debug message: `log::debug!(env, "value: {}", 42)`.
    #[doc(hidden)]
    #[macro_export]
    macro_rules! __debug {
        ($env:expr, $($arg:tt)*) => {
            $env.debug(format_args!($($arg)*))
        };
    }

    /// Logs a trace message: `log::trace!(env, "entered callback")`.
    #[doc(hidden)]
    #[macro_export]
    macro_rules! __trace {
        ($env:expr, $($arg:tt)*) => {
            $env.trace(format_args!($($arg)*))
        };
    }
}

#[cfg(feature = "log")]
pub use log;

macro_rules! log_internal {
    ($self:ident, $level:ident, $msg:expr) => {
        if !$self.sdk.logger.is_null() {
            if let Some(logger) = unsafe { (*$self.sdk.logger).$level } {
                let str = truncated_cstring($msg.to_string());
                unsafe { logger($self.handle, str.as_ptr()) };
            }
        }
    };
}

/// Plugin-scoped SDK services: logging, hooks, and state listeners.
/// Available in lifecycle callbacks or through [`PluginOps::env`] after load.
///
/// SDK: [Sdk](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/Sdk.hpp).
#[derive(Debug)]
pub struct SdkEnv {
    handle: red::v1::PluginHandle,
    sdk: red::v1::Sdk,
}

impl SdkEnv {
    #[doc(hidden)]
    pub fn new(handle: red::v1::PluginHandle, sdk: red::v1::Sdk) -> Self {
        Self { handle, sdk }
    }

    /// Logs a message at the info level.
    /// You should generally use the [`info!`](crate::log::info) macro instead of calling this method directly.
    #[inline]
    pub fn info(&self, txt: impl fmt::Display) {
        log_internal!(self, Info, txt);
    }

    /// Logs a message at the warn level.
    /// You should generally use the [`warn!`](crate::log::warn) macro instead of calling this method directly.
    #[inline]
    pub fn warn(&self, txt: impl fmt::Display) {
        log_internal!(self, Warn, txt);
    }

    /// Logs a message at the error level.
    /// You should generally use the [`error!`](crate::log::error) macro instead of calling this method directly.
    #[inline]
    pub fn error(&self, txt: impl fmt::Display) {
        log_internal!(self, Error, txt);
    }

    /// Logs a message at the debug level.
    /// You should generally use the [`debug!`](crate::log::debug) macro instead of calling this method directly.
    #[inline]
    pub fn debug(&self, txt: impl fmt::Display) {
        log_internal!(self, Debug, txt);
    }

    /// Logs a message at the trace level.
    /// You should generally use the [`trace!`](crate::log::trace) macro instead of calling this method directly.
    #[inline]
    pub fn trace(&self, txt: impl fmt::Display) {
        log_internal!(self, Trace, txt);
    }

    /// Registers callbacks for entering, updating, or exiting a game state.
    /// Returns whether registration succeeded.
    ///
    /// # Example
    /// ```rust
    /// use red4ext_rs::{GameApp, SdkEnv, StateHandlerResult, StateListener, StateType};
    ///
    /// fn add_state_listener(env: &SdkEnv) {
    ///     let listener = StateListener::default()
    ///         .with_on_enter(on_enter)
    ///         .with_on_exit(on_exit);
    ///     env.add_listener(StateType::Running, listener);
    /// }
    ///
    /// unsafe extern "C" fn on_enter(app: &GameApp) -> StateHandlerResult {
    ///     // do something here...
    ///     StateHandlerResult::Finished
    /// }
    ///
    /// unsafe extern "C" fn on_exit(app: &GameApp) -> StateHandlerResult {
    ///     // do something here...
    ///     StateHandlerResult::Finished
    /// }
    /// ```
    #[inline]
    pub fn add_listener(&self, typ: StateType, mut listener: StateListener) -> bool {
        if self.sdk.gameStates.is_null() {
            return false;
        }
        unsafe {
            let Some(add) = (*self.sdk.gameStates).Add else {
                return false;
            };
            add(self.handle, typ as u32, &mut listener.0)
        }
    }

    /// Attaches a hook through the SDK.
    /// The detour's last argument is the trampoline; call it to run the original.
    /// Returns whether attachment succeeded; returns `false` if the hook is already
    /// attached or hooking is unavailable.
    ///
    /// SDK: [Hooking::Attach](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/Hooking.hpp).
    ///
    /// # Safety
    /// The target's ABI and signature must match `F1`; the detour must accept the
    /// same arguments plus the trampoline as `F2`. Keep both functions valid while
    /// attached. Attach and detach the same hook from one thread at a time.
    ///
    /// # Example
    /// ```rust
    /// use red4ext_rs::{SdkEnv, hooks};
    ///
    /// hooks! {
    ///    static ADD_HOOK: fn(a: u32, b: u32) -> u32;
    /// }
    ///
    /// fn attach_my_hook(env: &SdkEnv, addr: unsafe extern "C" fn(u32, u32) -> u32) {
    ///     unsafe { env.attach_hook(&ADD_HOOK, addr, detour) };
    /// }
    ///
    /// unsafe extern "C" fn detour(a: u32, b: u32, cb: unsafe extern "C" fn(u32, u32) -> u32) -> u32 {
    ///     // do something here...
    ///     cb(a, b)
    /// }
    /// ```
    pub unsafe fn attach_hook<F1, A1, R1, F2, A2, R2>(
        &self,
        hook: &Hook<F1, F2>,
        target: F1,
        detour: F2,
    ) -> bool
    where
        F1: FnPtr<A1, R1>,
        F2: FnPtr<A2, R2>,
    {
        if self.sdk.hooking.is_null() || !hook.target.load(Ordering::Acquire).is_null() {
            return false;
        }
        let Some(attach) = (unsafe { (*self.sdk.hooking).Attach }) else {
            return false;
        };
        hook.detour.store(detour.to_ptr(), Ordering::Release);
        hook.target_address
            .store(target.to_ptr(), Ordering::Release);
        let attached = unsafe {
            attach(
                self.handle,
                target.to_ptr(),
                hook.original.to_ptr(),
                hook.target.as_ptr(),
            )
        };
        if !attached {
            hook.target.store(ptr::null_mut(), Ordering::Release);
            hook.detour.store(ptr::null_mut(), Ordering::Release);
            hook.target_address
                .store(ptr::null_mut(), Ordering::Release);
        }
        attached
    }

    /// Detaches the hook previously attached with [`attach_hook`](Self::attach_hook)
    /// and clears its trampoline state. Returns whether detachment succeeded.
    ///
    /// SDK: [Hooking::Detach](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/Hooking.hpp).
    ///
    /// # Safety
    /// `hook` must identify a valid hooked function. Ensure detachment cannot
    /// invalidate a trampoline still in use by a detour.
    #[inline]
    pub unsafe fn detach_hook<F1, F2>(&self, hook: &Hook<F1, F2>) -> bool {
        if self.sdk.hooking.is_null() {
            return false;
        }
        let target = hook.target_address.load(Ordering::Acquire);
        if target.is_null() {
            return false;
        }
        unsafe {
            let Some(detach) = (*self.sdk.hooking).Detach else {
                return false;
            };
            let detached = detach(self.handle, target);
            if detached {
                hook.target.store(ptr::null_mut(), Ordering::Release);
                hook.detour.store(ptr::null_mut(), Ordering::Release);
                hook.target_address
                    .store(ptr::null_mut(), Ordering::Release);
            }
            detached
        }
    }
}

unsafe impl Send for SdkEnv {}
unsafe impl Sync for SdkEnv {}

#[cfg(feature = "log")]
impl log::Log for SdkEnv {
    fn enabled(&self, _metadata: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        match record.level() {
            log::Level::Error => self.error(record.args()),
            log::Level::Warn => self.warn(record.args()),
            log::Level::Info => self.info(record.args()),
            log::Level::Debug => self.debug(record.args()),
            log::Level::Trace => self.trace(record.args()),
        };
    }

    fn flush(&self) {}
}

/// A plugin or SDK semantic version, optionally including a prerelease.
///
/// SDK: [SemVer](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/SemVer.hpp).
#[derive(Debug, Clone, Copy)]
pub struct SemVer(red::v1::SemVer);

impl PartialEq for SemVer {
    fn eq(&self, other: &Self) -> bool {
        self.0.major == other.0.major
            && self.0.minor == other.0.minor
            && self.0.patch == other.0.patch
            && self.0.prerelease.type_ == other.0.prerelease.type_
            && self.0.prerelease.number == other.0.prerelease.number
    }
}

impl Eq for SemVer {}

impl SemVer {
    /// Creates a release version with no prerelease suffix.
    #[inline]
    pub const fn new(major: u8, minor: u16, patch: u32) -> Self {
        Self::exact(major, minor, patch, 0, 0)
    }

    /// Creates a version with an SDK prerelease type and sequence number.
    /// `type_` is 0 for a release, 1 for alpha, 2 for beta, or 3 for a release candidate.
    #[inline]
    pub const fn exact(major: u8, minor: u16, patch: u32, type_: u32, number: u32) -> Self {
        Self(red::v1::SemVer {
            major,
            minor,
            patch,
            prerelease: red::v1::SemVer_PrereleaseInfo { type_, number },
        })
    }
}

impl From<SemVer> for StaticArray<u16, 3> {
    fn from(value: SemVer) -> Self {
        Self::from([value.0.major as u16, value.0.minor, value.0.patch as u16])
    }
}

impl From<SemVer> for StaticArray<u16, 5> {
    fn from(value: SemVer) -> Self {
        Self::from([
            value.0.major as u16,
            value.0.minor,
            value.0.patch as u16,
            value.0.prerelease.type_ as u16,
            value.0.prerelease.number as u16,
        ])
    }
}

impl IntoRepr for SemVer {
    type Repr = StaticArray<u16, 3>;

    fn into_repr(self) -> Self::Repr {
        self.into()
    }
}

/// The game runtime version required by the plugin.
///
/// SDK: [Runtime](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/Runtime.hpp).
#[derive(Debug, Clone, Copy)]
pub struct RuntimeVersion(red::v1::FileVer);

impl PartialEq for RuntimeVersion {
    fn eq(&self, other: &Self) -> bool {
        self.0.major == other.0.major
            && self.0.minor == other.0.minor
            && self.0.build == other.0.build
            && self.0.revision == other.0.revision
    }
}

impl Eq for RuntimeVersion {}

impl RuntimeVersion {
    /// Disables the loader's game-version restriction; does not ensure ABI compatibility.
    pub const RUNTIME_INDEPENDENT: Self = Self(red::v1::FileVer {
        major: versioning::RUNTIME_INDEPENDENT,
        minor: versioning::RUNTIME_INDEPENDENT,
        build: versioning::RUNTIME_INDEPENDENT,
        revision: versioning::RUNTIME_INDEPENDENT,
    });
}

/// The SDK version used to build the plugin.
///
/// SDK: [Version](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Version.hpp).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SdkVersion(SemVer);

impl SdkVersion {
    /// The version of the RED4ext SDK bundled with this library.
    pub const LATEST: Self = Self(SemVer::new(
        versioning::SDK_MAJOR,
        versioning::SDK_MINOR,
        versioning::SDK_PATCH,
    ));
}

/// The loader API version.
///
/// SDK: [ApiVersion](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/ApiVersion.hpp).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiVersion(u32);

impl ApiVersion {
    /// The latest loader API version supported by the bundled SDK.
    pub const LATEST: Self = Self(versioning::API_VERSION_LATEST);
}

impl From<ApiVersion> for u32 {
    #[inline]
    fn from(api: ApiVersion) -> u32 {
        api.0
    }
}

#[doc(hidden)]
#[macro_export]
macro_rules! __hook_ret {
    () => {
        ()
    };
    ($ret:ty) => {
        $ret
    };
}

/// Defines a set of hooks that can be attached to target functions.
/// The hooks are defined as static variables and must be initialized with a call to
/// [`SdkEnv::attach_hook`].
///
/// # Example
/// ```rust
/// use red4ext_rs::hooks;
///
/// hooks! {
///    static ADD_HOOK: fn(a: u32, b: u32) -> u32;
/// }
/// ```
#[macro_export]
macro_rules! hooks {
    ($($vis:vis static $name:ident: fn($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?;)*) => {$(
        $vis static $name: $crate::Hook<
            unsafe extern "C" fn($($arg: $ty),*) -> $crate::__hook_ret!($($ret)?),
            unsafe extern "C" fn($($arg: $ty),*, cb: unsafe extern "C" fn($($arg: $ty),*) -> $crate::__hook_ret!($($ret)?)) -> $crate::__hook_ret!($($ret)?)
        > = {
            static TARGET: ::std::sync::atomic::AtomicPtr<::std::ffi::c_void> =
                ::std::sync::atomic::AtomicPtr::new(::std::ptr::null_mut());
            static DETOUR: ::std::sync::atomic::AtomicPtr<::std::ffi::c_void> =
                ::std::sync::atomic::AtomicPtr::new(::std::ptr::null_mut());

            unsafe extern "C" fn internal($($arg: $ty),*) -> $crate::__hook_ret!($($ret)?) {
                unsafe {
                    let target = TARGET.load(::std::sync::atomic::Ordering::Acquire);
                    let detour = DETOUR.load(::std::sync::atomic::Ordering::Acquire);
                    assert!(
                        !target.is_null() && !detour.is_null(),
                        "hook target and detour must be set before invocation"
                    );
                    let target: unsafe extern "C" fn($($arg: $ty),*) -> $crate::__hook_ret!($($ret)?) =
                        ::std::mem::transmute(target);
                    let detour: unsafe extern "C" fn($($arg: $ty),*, cb: unsafe extern "C" fn($($arg: $ty),*) -> $crate::__hook_ret!($($ret)?)) -> $crate::__hook_ret!($($ret)?) =
                        ::std::mem::transmute(detour);
                    detour($($arg,)* target)
                }
            }

            $crate::Hook::new(internal, &TARGET, &DETOUR)
        };
    )*};
}

/// Hook storage created by [`hooks!`] and passed to [`SdkEnv::attach_hook`].
#[derive(Debug)]
pub struct Hook<O, R> {
    original: O,
    target: &'static AtomicPtr<ffi::c_void>,
    detour: &'static AtomicPtr<ffi::c_void>,
    target_address: AtomicPtr<ffi::c_void>,
    _detour_type: PhantomData<R>,
}

#[doc(hidden)]
impl<O, R> Hook<O, R> {
    #[inline]
    pub const fn new(
        original: O,
        target: &'static AtomicPtr<ffi::c_void>,
        detour: &'static AtomicPtr<ffi::c_void>,
    ) -> Self {
        Self {
            original,
            target,
            detour,
            target_address: AtomicPtr::new(ptr::null_mut()),
            _detour_type: PhantomData,
        }
    }
}

/// An `unsafe extern "C"` function pointer accepted by the hooking API.
#[sealed]
pub trait FnPtr<Args, Ret> {
    /// Returns the function's address for the SDK hooking API.
    fn to_ptr(&self) -> VoidPtr;
}

macro_rules! impl_fn_ptr {
    ($($ty:ident),*) => {
        #[sealed]
        impl <$($ty,)* Ret> FnPtr<($($ty,)*), Ret> for unsafe extern "C" fn($($ty,)*) -> Ret {
            #[inline]
            fn to_ptr(&self) -> VoidPtr {
                *self as _
            }
        }
    }
}

impl_fn_ptr!();
impl_fn_ptr!(A);
impl_fn_ptr!(A, B);
impl_fn_ptr!(A, B, C);
impl_fn_ptr!(A, B, C, D);
impl_fn_ptr!(A, B, C, D, E);
impl_fn_ptr!(A, B, C, D, E, F);
impl_fn_ptr!(A, B, C, D, E, F, G);
impl_fn_ptr!(A, B, C, D, E, F, G, H);
impl_fn_ptr!(A, B, C, D, E, F, G, H, I);
impl_fn_ptr!(A, B, C, D, E, F, G, H, I, J);

/// A callback function to be called when a state is entered, updated, or exited.
pub type StateHandler = unsafe extern "C" fn(app: &GameApp) -> StateHandlerResult;

/// The game application passed to state callbacks.
///
/// SDK: [CGameApplication](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/GameApplication.hpp).
#[repr(transparent)]
pub struct GameApp(red::CGameApplication);

/// Callbacks for a game state. Register with [`SdkEnv::add_listener`].
///
/// SDK: [GameState](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Api/v1/GameState.hpp).
#[derive(Debug, Default)]
#[repr(transparent)]
pub struct StateListener(red::v1::GameState);

impl StateListener {
    /// Sets the callback invoked when the state activates. Return [`StateHandlerResult::Finished`];
    /// the SDK ignores the result.
    #[inline]
    pub fn with_on_enter(self, cb: StateHandler) -> Self {
        Self(red::v1::GameState {
            OnEnter: Some(state_handler(cb)),
            ..self.0
        })
    }

    /// Sets the callback invoked each frame until it returns [`StateHandlerResult::Finished`].
    /// In [`StateType::Running`], the result is ignored and updates continue.
    #[inline]
    pub fn with_on_update(self, cb: StateHandler) -> Self {
        Self(red::v1::GameState {
            OnUpdate: Some(state_handler(cb)),
            ..self.0
        })
    }

    /// Sets the callback invoked when the state ends. Return [`StateHandlerResult::Finished`];
    /// the SDK ignores the result.
    #[inline]
    pub fn with_on_exit(self, cb: StateHandler) -> Self {
        Self(red::v1::GameState {
            OnExit: Some(state_handler(cb)),
            ..self.0
        })
    }
}

fn state_handler(cb: StateHandler) -> unsafe extern "C" fn(*mut red::CGameApplication) -> bool {
    unsafe {
        mem::transmute::<StateHandler, unsafe extern "C" fn(*mut red::CGameApplication) -> bool>(cb)
    }
}

/// Game lifecycle states available for listener registration.
///
/// SDK: [Game state types](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/GameStates.hpp).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum StateType {
    /// Early engine initialization.
    BaseInitialization = red::EGameStateType::BaseInitialization,
    /// Game initialization before the main loop.
    Initialization = red::EGameStateType::Initialization,
    /// The main game loop, including menus.
    Running = red::EGameStateType::Running,
    /// Game shutdown.
    Shutdown = red::EGameStateType::Shutdown,
}

/// Information about a plugin.
#[derive(Debug)]
#[doc(hidden)]
#[repr(transparent)]
pub struct PluginInfo(red::v1::PluginInfo);

impl PluginInfo {
    #[doc(hidden)]
    #[inline]
    pub const fn new(
        name: &'static U16CStr,
        author: &'static U16CStr,
        sdk: SdkVersion,
        version: SemVer,
        runtime: RuntimeVersion,
    ) -> Self {
        Self(red::v1::PluginInfo {
            name: name.as_ptr(),
            author: author.as_ptr(),
            sdk: sdk.0.0,
            version: version.0,
            runtime: runtime.0,
        })
    }

    #[doc(hidden)]
    #[inline]
    pub fn into_raw(self) -> red::v1::PluginInfo {
        self.0
    }
}

const fn fnv1a64(bytes: &[u8]) -> u64 {
    const SEED: u64 = 0xCBF2_9CE4_8422_2325;

    let mut tail = bytes;
    let mut hash = SEED;
    while let [head, rem @ ..] = tail {
        tail = rem;
        hash = fnv1a64_step(hash, *head);
    }
    hash
}

const fn fnv1a64_step(hash: u64, byte: u8) -> u64 {
    const PRIME: u64 = 0x0100_0000_01b3;
    (hash ^ byte as u64).wrapping_mul(PRIME)
}

pub(crate) const fn fnv1a32(bytes: &[u8]) -> u32 {
    const PRIME: u32 = 0x0100_0193;
    const SEED: u32 = 0x811C_9DC5;

    let mut tail = bytes;
    let mut hash = SEED;
    loop {
        match tail.split_first() {
            Some((head, rem)) => {
                hash ^= *head as u32;
                hash = hash.wrapping_mul(PRIME);
                tail = rem;
            }
            None => break hash,
        }
    }
}

fn truncated_cstring(mut s: String) -> ffi::CString {
    s.truncate(s.find('\0').unwrap_or(s.len()));
    unsafe { CString::from_vec_unchecked(s.into_bytes()) }
}

/// Resolves and caches the runtime address of an SDK address hash, panicking if
/// it cannot be resolved.
macro_rules! addr_from_hash {
    ($name:ident) => {{
        static STATIC: ::once_cell::race::OnceNonZeroUsize =
            ::once_cell::race::OnceNonZeroUsize::new();
        STATIC
            .get_or_try_init(|| {
                ::std::num::NonZero::new($crate::addr_hashes::resolve($crate::addr_hashes::$name)).ok_or(())
            })
            .expect(::std::stringify!(should resolve $name hash))
            .get()
    }};
}

pub(crate) use addr_from_hash;

macro_rules! fn_from_hash {
    ($name:ident, $ty:ty) => {{
        $crate::fn_from_hash!($name, $ty, offset: 0)
    }};
    ($name:ident, $ty:ty, offset: $offset:expr) => {{
        unsafe fn inner() -> $ty {
            let addr = $crate::addr_from_hash!($name);
            unsafe {
                ::std::mem::transmute::<usize, $ty>(addr + $offset)
            }
        }
        inner()
    }};
}

pub(crate) use fn_from_hash;

#[cold]
#[track_caller]
fn check_invariant(success: bool, message: fmt::Arguments<'_>) {
    #[cfg(feature = "log")]
    if !success {
        log::error!(
            "invariant violated: {message}: {}",
            std::panic::Location::caller(),
        );
    }
    #[cfg(not(feature = "log"))]
    if !success {
        crate::log_error(&format!(
            "invariant violated: {message}: {}",
            std::panic::Location::caller()
        ));
    }
    assert!(success, "{message}");
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    use super::*;

    hooks! {
        static TEST_HOOK: fn(value: u32) -> u32;
        static VOID_HOOK: fn(value: u32);
    }

    static FAIL_ATTACH: AtomicBool = AtomicBool::new(false);
    static VOID_CALLS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn original_fn(value: u32) -> u32 {
        value * 2
    }

    unsafe extern "C" fn original_void(_: u32) {}

    unsafe extern "C" fn detour_one(value: u32, cb: unsafe extern "C" fn(u32) -> u32) -> u32 {
        (unsafe { cb(value) }) + 1
    }

    unsafe extern "C" fn detour_two(value: u32, cb: unsafe extern "C" fn(u32) -> u32) -> u32 {
        (unsafe { cb(value) }) + 100
    }

    unsafe extern "C" fn detour_void(value: u32, cb: unsafe extern "C" fn(u32)) {
        VOID_CALLS.fetch_add(1, Ordering::SeqCst);
        unsafe { cb(value) };
    }

    unsafe extern "C" fn fake_attach(
        _: red::v1::PluginHandle,
        target: *mut ffi::c_void,
        _: *mut ffi::c_void,
        original: *mut *mut ffi::c_void,
    ) -> bool {
        // Only TEST_HOOK's target can fail, as tests sharing this flag run in parallel.
        if target == original_fn as *mut () as *mut ffi::c_void
            && FAIL_ATTACH.load(Ordering::SeqCst)
        {
            return false;
        }
        let trampoline = if target == original_void as *mut () as *mut ffi::c_void {
            original_void as *mut () as *mut ffi::c_void
        } else {
            original_fn as *mut () as *mut ffi::c_void
        };
        unsafe { *original = trampoline };
        true
    }

    unsafe extern "C" fn fake_detach(_: red::v1::PluginHandle, _: *mut ffi::c_void) -> bool {
        true
    }

    fn fake_env() -> SdkEnv {
        // Leaked because SdkEnv keeps a raw pointer to it.
        let hooking = Box::leak(Box::new(red::v1::Hooking {
            Attach: Some(fake_attach),
            Detach: Some(fake_detach),
        }));
        let sdk = red::v1::Sdk {
            runtime: ptr::null_mut(),
            logger: ptr::null_mut(),
            hooking,
            gameStates: ptr::null_mut(),
            scripts: ptr::null_mut(),
        };
        SdkEnv::new(ptr::null_mut(), sdk)
    }

    #[test]
    fn hooks_attach_invoke_and_roll_back_failed_attachment() {
        FAIL_ATTACH.store(false, Ordering::SeqCst);
        let env = fake_env();
        let target: unsafe extern "C" fn(u32) -> u32 = original_fn;
        assert!(unsafe { env.attach_hook(&TEST_HOOK, target, detour_one) });
        let trampoline = TEST_HOOK.original;
        assert_eq!(unsafe { trampoline(10) }, 21);

        // Reattaching an active hook is rejected without replacing its detour.
        FAIL_ATTACH.store(true, Ordering::SeqCst);
        assert!(!unsafe { env.attach_hook(&TEST_HOOK, target, detour_two) });
        assert_eq!(unsafe { trampoline(10) }, 21);
        FAIL_ATTACH.store(false, Ordering::SeqCst);

        assert!(unsafe { env.detach_hook(&TEST_HOOK) });
        assert!(!unsafe { env.detach_hook(&TEST_HOOK) });

        FAIL_ATTACH.store(true, Ordering::SeqCst);
        assert!(!unsafe { env.attach_hook(&TEST_HOOK, target, detour_two) });
        FAIL_ATTACH.store(false, Ordering::SeqCst);
        assert!(unsafe { env.attach_hook(&TEST_HOOK, target, detour_two) });
        assert_eq!(unsafe { trampoline(10) }, 120);
        assert!(unsafe { env.detach_hook(&TEST_HOOK) });
    }

    #[test]
    fn void_hooks_attach_invoke_and_detach() {
        let env = fake_env();
        let target: unsafe extern "C" fn(u32) = original_void;
        assert!(unsafe { env.attach_hook(&VOID_HOOK, target, detour_void) });
        VOID_CALLS.store(0, Ordering::SeqCst);
        unsafe { (VOID_HOOK.original)(10) };
        assert_eq!(VOID_CALLS.load(Ordering::SeqCst), 1);
        assert!(unsafe { env.detach_hook(&VOID_HOOK) });
    }

    #[test]
    fn plugin_helpers_guard_null_and_report_metadata() {
        struct TestPlugin;
        impl Plugin for TestPlugin {
            const AUTHOR: &'static U16CStr = widestring::u16cstr!("author");
            const NAME: &'static U16CStr = widestring::u16cstr!("test");
            const VERSION: SemVer = SemVer::new(1, 2, 3);
        }

        assert_eq!(
            internal::plugin_supports::<TestPlugin>(),
            ApiVersion::LATEST.into()
        );
        unsafe { internal::plugin_query::<TestPlugin>(ptr::null_mut()) };
        let mut info = mem::MaybeUninit::<internal::PluginInfo>::uninit();
        unsafe { internal::plugin_query::<TestPlugin>(info.as_mut_ptr()) };
        let info = unsafe { info.assume_init() };
        assert!(!info.name.is_null());
        assert!(!info.author.is_null());

        assert!(!unsafe {
            internal::plugin_main::<TestPlugin>(
                ptr::null_mut(),
                internal::EMainReason::Load,
                ptr::null(),
                || panic!("RTTI callback should not run"),
            )
        });
    }

    #[test]
    fn truncated_cstring_stops_at_nul() {
        assert_eq!(
            truncated_cstring("abc\0def".to_string()).to_str().unwrap(),
            "abc"
        );
        assert_eq!(
            truncated_cstring("plain".to_string()).to_str().unwrap(),
            "plain"
        );
        assert_eq!(truncated_cstring("\0tail".to_string()).to_bytes(), b"");
    }

    #[test]
    fn versions_compare_and_convert() {
        assert_eq!(SemVer::new(1, 2, 3), SemVer::new(1, 2, 3));
        assert_ne!(SemVer::new(1, 2, 3), SemVer::exact(1, 2, 3, 1, 0));
        let repr = SemVer::new(1, 2, 3).into_repr();
        assert_eq!(repr.as_ref(), [1, 2, 3]);
        assert_eq!(ApiVersion::LATEST, ApiVersion::LATEST);
    }
}
