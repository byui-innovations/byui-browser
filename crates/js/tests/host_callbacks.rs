//! Callbacks the host invokes outside a script evaluation still see the
//! realm's globals, including bound functions and `Reflect.apply`.

use std::sync::Arc;

use js::{Function, JsErrorCategory, Realm, Value};

#[test]
fn bound_callbacks_called_by_the_host_see_realm_globals() {
    let mut realm = Realm::new();
    realm
        .register_global_value("hostValue", Value::Number(7.0))
        .unwrap();
    let Ok(Value::Function(bound)) = realm.evaluate_script(
        "var seen = 0; (function (n) { seen = hostValue + n + this.k; }).bind({k: 1}, 2)",
    ) else {
        panic!("bound function");
    };
    realm
        .script_evaluator()
        .call_with_this_reentrant(&bound, Value::Undefined, &[])
        .unwrap();
    assert_eq!(realm.evaluate_script("seen"), Ok(Value::Number(10.0)));
}

#[test]
fn host_callbacks_flatten_long_bound_chains_without_native_recursion() {
    let realm = Realm::new();
    let Ok(Value::Function(bound)) = realm.evaluate_script(
        "var f = function (value) { return value + 1; };\
         for (var i = 0; i < 128; i++) f = f.bind(undefined); f",
    ) else {
        panic!("bound function");
    };
    let value = realm
        .script_evaluator()
        .call_with_this_reentrant(&bound, Value::Undefined, &[Value::Number(1.0)])
        .unwrap();
    assert_eq!(value, Value::Number(2.0));
}

#[test]
fn reflect_apply_calls_with_receiver_and_arguments() {
    assert_eq!(
        js::eval("Reflect.apply(function (a, b) { return this.x + a + b; }, {x: 1}, [2, 3])"),
        Ok(Value::Number(6.0))
    );
}

#[test]
fn recursive_reentrant_scripts_return_a_limit_error() {
    let mut realm = Realm::new();
    let evaluator = realm.script_evaluator();
    let reenter = Function::from_host(
        "reenter",
        Arc::new(move |_| evaluator.evaluate_script_reentrant("reenter()")),
    );
    realm
        .register_global_value("reenter", Value::Function(reenter))
        .unwrap();

    let error = realm.evaluate_script("reenter()").unwrap_err();
    assert_eq!(error.category, JsErrorCategory::Limit);
    assert_eq!(error.message, "Maximum call stack size exceeded");
}

#[test]
fn nested_callback_vms_inherit_the_outer_script_budget() {
    let mut realm = Realm::new();
    realm.set_execution_limits(js::runtime::ExecutionLimits {
        step_limit: 2_000,
        ..js::runtime::ExecutionLimits::default()
    });

    let error = realm
        .evaluate_script("[1].forEach(function () { while (true) {} })")
        .unwrap_err();
    assert_eq!(error.category, JsErrorCategory::Limit);
    assert_eq!(error.message, "Script exceeded the evaluation step limit");
}

#[test]
fn reflect_apply_accepts_array_like_arguments() {
    assert_eq!(
        js::eval(
            "Reflect.apply(function (a, b) { return this.base + a + b; },\
             { base: 1 }, { 0: 2, 1: 3, length: 2 })"
        ),
        Ok(js::Value::Number(6.0))
    );
}
