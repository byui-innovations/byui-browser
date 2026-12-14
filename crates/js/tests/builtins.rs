use js::{Realm, Value, eval};

fn number(value: Value) -> f64 {
    match value {
        Value::Number(value) => value,
        other => panic!("expected number, got {other:?}"),
    }
}

#[test]
fn collections_are_available_in_a_persistent_realm() {
    let realm = Realm::new();
    assert_eq!(
        number(
            realm
                .evaluate_script("var map = new Map([[1, 'one']]); map.set(2, 'two'); map.size")
                .unwrap()
        ),
        2.0
    );
    assert_eq!(
        realm.evaluate_script("map.get(2)").unwrap(),
        Value::String("two".into())
    );
    assert_eq!(
        realm
            .evaluate_script("var set = new Set([1, 1, 2]); set.has(2)")
            .unwrap(),
        Value::Boolean(true)
    );
}

#[test]
fn standalone_vm_resolves_collection_globals() {
    assert_eq!(
        eval("var map = new Map(); map.set('key', 42); map.get('key')").unwrap(),
        Value::Number(42.0)
    );
    assert_eq!(
        eval("Reflect.get({ answer: 42 }, 'answer')").unwrap(),
        Value::Number(42.0)
    );
}

#[test]
fn symbols_have_identity() {
    assert_eq!(
        eval("var first = Symbol('x'); first === first").unwrap(),
        Value::Boolean(true)
    );
    assert_eq!(
        eval("Symbol('x') === Symbol('x')").unwrap(),
        Value::Boolean(false)
    );
}

#[test]
fn typed_arrays_store_bytes_and_reject_bad_lengths() {
    assert_eq!(
        eval("var bytes = new Uint8Array(2); bytes[0] = 257; bytes[0]").unwrap(),
        Value::Number(1.0)
    );
    assert!(eval("new Uint8Array(-1)").is_err());
    assert_eq!(
        eval("new ArrayBuffer(4).byteLength").unwrap(),
        Value::Number(4.0)
    );
}

#[test]
fn typed_arrays_copy_from_array_likes_and_set_ranges() {
    // The pattern protobuf serializers use to concatenate byte chunks.
    let realm = Realm::new();
    assert_eq!(
        realm
            .evaluate_script(
                "var out = new Uint8Array(6); out.set([1, 2]); out.set(new Uint8Array([3, 260]), 2);\
                 out.set({length: 1, 0: 9}, 5);\
                 var copy = new Uint8Array(out); var words = new Uint16Array(new Uint8Array([7, 8]));\
                 var threw = ''; try { out.set([1, 2], 5); } catch (e) { threw = e.name; }\
                 [Array.prototype.join.call(out, '-'), copy.length, copy[3], words.length, words[1], threw].join()",
            )
            .unwrap(),
        Value::String("1-2-3-4-0-9,6,4,2,8,RangeError".into())
    );
}

#[test]
fn numeric_typed_array_constructors_are_available() {
    assert_eq!(
        eval(
            "var a = new Int16Array(2); var b = new Int32Array(1); var c = new Float32Array([1.5]);\
             var d = new Float64Array([2.5]); [a.byteLength, b.byteLength, c[0], d[0]].join()"
        )
        .unwrap(),
        Value::String("4,4,1.5,2.5".into())
    );
}

#[test]
fn weak_map_internal_state_survives_constructor_and_prototype_calls() {
    assert_eq!(
        eval(
            "var store = new WeakMap();\
             function getter(value) { var state = store.get(value);\
               if (!state || state.type !== 'URLSearchParams') throw new TypeError('bad receiver');\
               return state; }\
             function Params() { store.set(this, {type: 'URLSearchParams', value: 'q=1'}); }\
             Params.prototype.read = function () { return getter(this).value; };\
             var params = new Params(); params.read()"
        )
        .unwrap(),
        Value::String("q=1".into())
    );
}

#[test]
fn weak_map_detached_methods_keep_the_explicit_receiver() {
    assert_eq!(
        eval(
            "var store = new WeakMap(); var key = {}; var get = store.get;\
             var has = store.has; var set = store.set;\
             set.call(store, key, 'state'); [has.call(store, key), get.call(store, key)].join()"
        )
        .unwrap(),
        Value::String("true,state".into())
    );
}

#[test]
fn host_weak_map_reports_native_function_source() {
    assert_eq!(
        eval("String(WeakMap).indexOf('[native code]') >= 0").unwrap(),
        Value::Boolean(true)
    );
}

#[test]
fn weak_map_supports_core_js_internal_state_pattern() {
    assert_eq!(
        eval(
            "var store = new WeakMap(); function set(it, metadata) { store.set(it, metadata); }\
             function Params() { set(this, {type: 'URLSearchParams'}); }\
             var params = new Params(); [store.has(params), store.get(params).type].join('|')"
        )
        .unwrap(),
        Value::String("true|URLSearchParams".into())
    );
    assert_eq!(
        eval(
            "var shared = {}; var store = shared.state || (shared.state = new WeakMap());\
             store.get = store.get; store.has = store.has; store.set = store.set;\
             function set(it, metadata) { metadata.facade = it; store.set(it, metadata); return metadata; }\
             function get(it) { return store.get(it) || {}; }\
             function Params() { set(this, {type: 'URLSearchParams'}); }\
             var params = new Params(); [store.has(params), get(params).type].join('|')"
        )
        .unwrap(),
        Value::String("true|URLSearchParams".into())
    );
    assert_eq!(
        eval(
            "function Params() {} Params.prototype.get = function () { return typeof this; };\
             new Params().get()"
        )
        .unwrap(),
        Value::String("object".into())
    );
    assert_eq!(
        eval(
            "var store = new WeakMap(); function set(it, metadata) { store.set(it, metadata); }\
             function get(it) { return store.get(it) || {}; }\
             function getterFor(TYPE) { return function (it) { var state;\
               if ((typeof it !== 'object' && typeof it !== 'function') ||\
                   (state = get(it)).type !== TYPE) throw new TypeError('bad');\
               return state; }; }\
             function Params() { set(this, {type: 'URLSearchParams'}); }\
             Params.prototype.get = function () { return getterFor('URLSearchParams')(this).type; };\
             new Params().get()"
        )
        .unwrap(),
        Value::String("URLSearchParams".into())
    );
}

#[test]
fn function_prototype_links_support_static_polyfills() {
    assert_eq!(
        eval(
            "function Parent() {} Parent.answer = 42; function Child() {}\
             Object.setPrototypeOf(Child, Parent); Child.answer"
        )
        .unwrap(),
        Value::Number(42.0)
    );
    assert_eq!(
        eval(
            "function Parent() {} function Child() {} Object.setPrototypeOf(Child, Parent);\
             Object.getPrototypeOf(Child) === Parent"
        )
        .unwrap(),
        Value::Boolean(true)
    );
}

#[test]
fn legacy_accessor_methods_define_and_find_accessors() {
    assert_eq!(
        eval(
            "var value = 1; var object = {}; object.__defineGetter__('answer', function () { return value; });\
             object.__defineSetter__('answer', function (next) { value = next; });\
             var getter = object.__lookupGetter__('answer'); var setter = object.__lookupSetter__('answer');\
             object.answer = 7; [getter instanceof Function, setter instanceof Function, object.answer,\
             Object.getOwnPropertyDescriptor(object, 'answer').enumerable].join()"
        )
        .unwrap(),
        Value::String("true,true,7,false".into())
    );
}
