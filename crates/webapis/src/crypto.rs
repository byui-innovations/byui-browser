//! The script-visible Web Crypto API entry point.

use std::sync::Arc;

use getrandom::fill;
use js::{HostFunction, JsError, JsResult, Object, Realm, Value};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

const MAX_RANDOM_VALUES_BYTES: usize = 65_536;

fn random_bytes(length: usize) -> JsResult<Vec<u8>> {
    let mut bytes = vec![0; length];
    fill(&mut bytes)
        .map_err(|error| JsError::runtime(format!("secure random source failed: {error}")))?;
    Ok(bytes)
}

fn get_random_values(arguments: &[Value]) -> JsResult<Value> {
    let Some(Value::Array(array)) = arguments.first() else {
        return Err(JsError::runtime(
            "crypto.getRandomValues() requires an array",
        ));
    };
    let length = match array.get("length") {
        Some(Value::Number(length)) if length.is_finite() && length >= 0.0 => length as usize,
        _ => 0,
    };
    if length > MAX_RANDOM_VALUES_BYTES {
        return Err(JsError::runtime(
            "crypto.getRandomValues() array exceeds the 65536-byte quota",
        ));
    }
    for (index, byte) in random_bytes(length)?.into_iter().enumerate() {
        array.set(index.to_string(), Value::Number(f64::from(byte)));
    }
    Ok(Value::Array(array.clone()))
}

fn random_uuid(arguments: &[Value]) -> JsResult<Value> {
    let _ = arguments;
    let mut bytes = random_bytes(16)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let uuid = format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    );
    Ok(Value::String(uuid))
}

fn random_bytes_api(arguments: &[Value]) -> JsResult<Value> {
    let Some(Value::Number(length)) = arguments.first() else {
        return Err(JsError::runtime(
            "crypto.randomBytes() requires a byte length",
        ));
    };
    if !length.is_finite() || *length < 0.0 || *length > 1_000_000.0 || length.fract() != 0.0 {
        return Err(JsError::runtime(
            "crypto.randomBytes() byte length is invalid",
        ));
    }
    let bytes = random_bytes(*length as usize)?;
    let array = Object::new();
    for (index, byte) in bytes.iter().enumerate() {
        array.set(index.to_string(), Value::Number(f64::from(*byte)));
    }
    array.set("length", Value::Number(bytes.len() as f64));
    Ok(Value::Array(array))
}

fn bytes_from_value(value: &Value) -> Vec<u8> {
    let object = match value {
        Value::Array(array) | Value::Object(array) => array,
        _ => return Vec::new(),
    };
    let length = match object.get("length") {
        Some(Value::Number(length)) if length.is_finite() && length >= 0.0 => length as usize,
        _ => 0,
    };
    (0..length)
        .map(|index| match object.get(&index.to_string()) {
            Some(Value::Number(value)) if value.is_finite() => value as i64 as u8,
            Some(Value::Boolean(true)) => 1,
            _ => 0,
        })
        .collect()
}

fn digest(arguments: &[Value]) -> JsResult<Value> {
    let algorithm = match arguments.first() {
        Some(Value::String(name)) => name.to_ascii_uppercase(),
        Some(Value::Object(options)) => options
            .get("name")
            .map(|value| value.to_string().to_ascii_uppercase())
            .unwrap_or_default(),
        _ => String::new(),
    };
    let bytes = bytes_from_value(arguments.get(1).unwrap_or(&Value::Undefined));
    let digest = match algorithm.as_str() {
        "SHA-1" => Sha1::digest(bytes).to_vec(),
        "SHA-256" => Sha256::digest(bytes).to_vec(),
        "SHA-384" => Sha384::digest(bytes).to_vec(),
        "SHA-512" => Sha512::digest(bytes).to_vec(),
        _ => {
            return Err(JsError::runtime(format!(
                "crypto.subtle.digest() does not support {algorithm:?}"
            )));
        }
    };
    let result = Object::new();
    for (index, byte) in digest.into_iter().enumerate() {
        result.set(index.to_string(), Value::Number(f64::from(byte)));
    }
    result.set("length", Value::Number(result.len() as f64));
    Ok(js::runtime::resolved_promise(Value::Array(result)))
}

/// Registers the stable `window.crypto` object and its global alias.
///
/// `getRandomValues()` uses the operating system's cryptographically secure
/// random source and accepts this engine's ordinary JavaScript arrays because
/// typed arrays are not implemented yet. The Web Crypto specification requires
/// an integer typed array; callers should treat ordinary-array support as a
/// temporary engine limitation. `subtle.digest()` supports SHA-1, SHA-256,
/// SHA-384, and SHA-512 and resolves to an array-like byte buffer until native
/// `ArrayBuffer` values are exposed to Web APIs.
pub fn register_crypto(realm: &mut Realm, window: &Object) -> JsResult<()> {
    let crypto = Object::new();
    let subtle = Object::new();
    subtle.set_method("digest", Arc::new(digest));
    crypto.set_read_only("subtle", Value::Object(subtle));
    let get_random_values: HostFunction = Arc::new(get_random_values);
    crypto.set_method("getRandomValues", get_random_values);
    let random_uuid: HostFunction = Arc::new(random_uuid);
    crypto.set_method("randomUUID", random_uuid);
    crypto.set_method("randomBytes", Arc::new(random_bytes_api));
    window.set_read_only("crypto", Value::Object(crypto.clone()));
    realm.register_global_value("crypto", Value::Object(crypto))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::get_random_values;
    use js::{Object, Value};

    #[test]
    fn get_random_values_enforces_the_spec_quota() {
        let array = Object::new();
        array.set("length", Value::Number(65_537.0));

        assert!(get_random_values(&[Value::Array(array)]).is_err());
    }
}
