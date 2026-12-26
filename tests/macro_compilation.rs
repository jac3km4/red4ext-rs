use red4ext_rs as sdk;

fn add(a: i32, b: i32) -> i32 {
    a + b
}

#[repr(C)]
struct Example {
    base: sdk::types::IScriptable,
}

// The native base is first and there are no additional fields.
unsafe impl sdk::ScriptClass for Example {
    type Kind = sdk::class_kind::Native;

    const NAME: &'static str = "MacroCompilationExample";
}

impl Example {
    fn value(&self) -> i32 {
        42
    }
}

mod nested {
    use super::*;

    #[repr(C)]
    pub struct Example {
        base: sdk::types::IScriptable,
    }

    unsafe impl sdk::ScriptClass for Example {
        type Kind = sdk::class_kind::Native;

        const NAME: &'static str = "MacroCompilationNestedExample";
    }

    impl Example {
        pub fn value(&self) -> i32 {
            7
        }
    }

    pub fn add(a: i32, b: i32) -> i32 {
        a + b
    }
}

sdk::hooks! {
    pub static ADD_HOOK: fn(a: i32, b: i32) -> i32;
    static VOID_HOOK: fn(value: i32,);
}

#[test]
fn qualified_macros_need_no_macro_imports() {
    // Multiple exports and a trailing comma exercise recursive expansion.
    let _exports = sdk::exports![
        sdk::GlobalExport(sdk::global!(c"Add", add)),
        sdk::GlobalExport(sdk::global!(c"OtherAdd", add)),
    ];
    let _method = sdk::method!(c"Value", Example::value);
    let _event_final = sdk::method!(event final c"Value", nested::Example::value);
    let methods = sdk::methods![
        event final c"Value" => Example::value,
        c"OtherValue" => Example::value,
    ];
    let nested_methods = sdk::methods![c"NestedValue" => nested::Example::value];
    let static_methods = sdk::static_methods![
        c"Add" => Example::add,
        c"NestedAdd" => nested::add,
    ];
    assert_eq!(methods.len(), 2);
    assert_eq!(nested_methods.len(), 1);
    assert_eq!(static_methods.len(), 2);
    // Reference the hook statics without attaching or accessing the game.
    let _ = std::hint::black_box((&ADD_HOOK, &VOID_HOOK));
}

#[allow(dead_code)]
fn call_macro_trailing_comma_syntax() {
    let _unused = sdk::call!("GlobalName" (1i32, 2i32,) -> i32);
    let _unused = sdk::call!("Class"::"StaticName" (1i32,) -> i32);
    let _unused = sdk::call!(
        sdk::types::Ref::<sdk::types::IScriptable>::default(),
        "Method" (1i32,) -> i32
    );
}

impl Example {
    fn add(a: i32, b: i32) -> i32 {
        add(a, b)
    }
}
