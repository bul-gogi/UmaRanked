use crate::il2cpp::*;
use core::ffi::{c_void, CStr};
use serde_json::{Map, Number, Value};
use std::collections::HashSet;
use std::sync::Mutex;
use std::{ptr, slice};

const MAX_OBJECT_DEPTH: usize = 24;
const MAX_ARRAY_LENGTH: u32 = 2000;
const SKIPPED_FIELDS: &[&str] = &[
    "<SimData>k__BackingField",
    "<SimReader>k__BackingField",
    "succession_history_array",
];

static ENUM_CACHE: Mutex<Option<Map<String, Value>>> = Mutex::new(None);

fn should_skip_field(name: &str) -> bool {
    SKIPPED_FIELDS.iter().any(|skipped| *skipped == name)
}

unsafe fn decrypt_obscured(
    struct_ptr: *mut c_void,
    klass: *mut RawIl2CppClass,
    name: &str,
) -> Option<Value> {
    let mut hidden_off = None;
    let mut key_off = None;

    let mut iter: *mut c_void = ptr::null_mut();
    loop {
        let field = FN_CLASS_GET_FIELDS.unwrap()(klass, &mut iter);
        if field.is_null() {
            break;
        }
        if (FN_FIELD_GET_FLAGS.unwrap()(field) & FIELD_ATTRIBUTE_STATIC) != 0 {
            continue;
        }
        let fname = CStr::from_ptr(FN_FIELD_GET_NAME.unwrap()(field)).to_string_lossy();
        let offset = FN_FIELD_GET_OFFSET.unwrap()(field);
        // Boxed value-type field offsets include the 0x10 IL2CPP object header.
        if offset < 0x10 {
            continue;
        }
        let raw_off = offset - 0x10;
        match fname.as_ref() {
            "hiddenValue" => hidden_off = Some(raw_off),
            "currentCryptoKey" => key_off = Some(raw_off),
            _ => {}
        }
    }

    let (Some(h_off), Some(k_off)) = (hidden_off, key_off) else {
        return None;
    };
    let base = struct_ptr as *const u8;

    match name {
        "ObscuredInt" => {
            let hidden = *(base.add(h_off) as *const i32);
            let key = *(base.add(k_off) as *const i32);
            Some(Value::Number(Number::from(hidden ^ key)))
        }
        "ObscuredLong" => {
            let hidden = *(base.add(h_off) as *const i64);
            let key = *(base.add(k_off) as *const i64);
            Some(Value::Number(Number::from(hidden ^ key)))
        }
        "ObscuredBool" => {
            let hidden = *(base.add(h_off) as *const i32);
            let key = *(base.add(k_off) as *const i32);
            Some(Value::Bool((hidden ^ key) != 0))
        }
        "ObscuredFloat" => {
            let hidden = *(base.add(h_off) as *const i32);
            let key = *(base.add(k_off) as *const i32);
            let val = f32::from_bits((hidden as u32) ^ (key as u32));
            Number::from_f64(val as f64).map(Value::Number)
        }
        "ObscuredDouble" => {
            let hidden = *(base.add(h_off) as *const i64);
            let key = *(base.add(k_off) as *const i64);
            let val = f64::from_bits((hidden as u64) ^ (key as u64));
            Number::from_f64(val).map(Value::Number)
        }
        _ => None,
    }
}

unsafe fn resolve_enum(enum_ptr: *const u8, klass: *mut RawIl2CppClass) -> Value {
    let raw_val = *(enum_ptr as *const i32);
    let name = class_name(klass);

    let mut guard = ENUM_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(Map::new);

    if !cache.contains_key(&name) {
        let mut entries = Map::new();
        let mut iter: *mut c_void = ptr::null_mut();
        loop {
            let field = FN_CLASS_GET_FIELDS.unwrap()(klass, &mut iter);
            if field.is_null() {
                break;
            }
            let flags = FN_FIELD_GET_FLAGS.unwrap()(field);
            if (flags & FIELD_ATTRIBUTE_STATIC) != 0 && (flags & FIELD_ATTRIBUTE_LITERAL) != 0 {
                let mut val: i32 = 0;
                FN_FIELD_STATIC_GET_VALUE.unwrap()(field, &mut val as *mut i32 as *mut c_void);
                let fname = CStr::from_ptr(FN_FIELD_GET_NAME.unwrap()(field))
                    .to_string_lossy()
                    .into_owned();
                entries.insert(fname, Value::Number(Number::from(val)));
            }
        }
        cache.insert(name.clone(), Value::Object(entries));
    }

    if let Some(Value::Object(entries)) = cache.get(&name) {
        for (key, val) in entries {
            if val.as_i64() == Some(raw_val as i64) {
                return Value::String(key.clone());
            }
        }
    }

    Value::Number(Number::from(raw_val))
}

unsafe fn read_value(
    addr: *mut u8,
    type_enum: i32,
    ftype: *mut RawIl2CppType,
    depth: usize,
    visited: &mut HashSet<usize>,
) -> Value {
    match type_enum {
        0x2 => Value::Bool(*(addr as *const bool)),
        0x3 => Value::Number(Number::from(*(addr as *const u16))),
        0x4 => Value::Number(Number::from(*(addr as *const i8))),
        0x5 => Value::Number(Number::from(*(addr as *const u8))),
        0x6 => Value::Number(Number::from(*(addr as *const i16))),
        0x7 => Value::Number(Number::from(*(addr as *const u16))),
        0x8 => Value::Number(Number::from(*(addr as *const i32))),
        0x9 => Value::Number(Number::from(*(addr as *const u32))),
        0xA => Value::Number(Number::from(*(addr as *const i64))),
        0xB => Value::Number(Number::from(*(addr as *const u64))),
        0xC => Number::from_f64(*(addr as *const f32) as f64)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        0xD => Number::from_f64(*(addr as *const f64))
            .map(Value::Number)
            .unwrap_or(Value::Null),
        0xE | 0x12 | 0x15 | 0x1D => {
            let ptr = *(addr as *mut *mut RawIl2CppObject);
            convert_object_to_value(ptr, depth + 1, visited)
        }
        0x11 => {
            if ftype.is_null() {
                return Value::Null;
            }
            let klass = FN_CLASS_FROM_TYPE.unwrap()(ftype);
            if klass.is_null() {
                return Value::Null;
            }
            let name = class_name(klass);
            if name.starts_with("Obscured") {
                if let Some(val) = decrypt_obscured(addr as *mut c_void, klass, &name) {
                    return val;
                }
            }
            if FN_CLASS_IS_ENUM.unwrap()(klass) {
                return resolve_enum(addr, klass);
            }
            convert_struct(addr as *mut c_void, klass, depth + 1, visited)
        }
        _ => Value::Null,
    }
}

unsafe fn convert_struct(
    struct_ptr: *mut c_void,
    klass: *mut RawIl2CppClass,
    depth: usize,
    visited: &mut HashSet<usize>,
) -> Value {
    if depth > MAX_OBJECT_DEPTH {
        return Value::Null;
    }

    let mut map = Map::new();
    let mut iter: *mut c_void = ptr::null_mut();

    loop {
        let field = FN_CLASS_GET_FIELDS.unwrap()(klass, &mut iter);
        if field.is_null() {
            break;
        }
        if (FN_FIELD_GET_FLAGS.unwrap()(field) & FIELD_ATTRIBUTE_STATIC) != 0 {
            continue;
        }
        let name = CStr::from_ptr(FN_FIELD_GET_NAME.unwrap()(field))
            .to_string_lossy()
            .into_owned();
        if should_skip_field(&name) {
            continue;
        }
        let offset = FN_FIELD_GET_OFFSET.unwrap()(field);
        if offset < 0x10 {
            continue;
        }
        let ftype = FN_FIELD_GET_TYPE.unwrap()(field);
        if ftype.is_null() {
            continue;
        }
        let type_enum = FN_TYPE_GET_TYPE.unwrap()(ftype);
        let addr = (struct_ptr as *mut u8).add(offset - 0x10);
        map.insert(name, read_value(addr, type_enum, ftype, depth, visited));
    }

    Value::Object(map)
}

pub unsafe fn convert_object_to_value(
    obj: *mut RawIl2CppObject,
    depth: usize,
    visited: &mut HashSet<usize>,
) -> Value {
    if obj.is_null() || depth > MAX_OBJECT_DEPTH {
        return Value::Null;
    }

    let obj_addr = obj as usize;
    if !visited.insert(obj_addr) {
        return Value::Null;
    }

    let klass = FN_OBJECT_GET_CLASS.unwrap()(obj);
    if klass.is_null() {
        visited.remove(&obj_addr);
        return Value::Null;
    }

    let name = class_name(klass);

    if name == "String" {
        let len = *((obj as *const u8).add(0x10) as *const i32);
        let out = if len > 0 {
            let chars_ptr = (obj as *const u8).add(0x14) as *const u16;
            let slice = slice::from_raw_parts(chars_ptr, len as usize);
            String::from_utf16_lossy(slice)
        } else {
            String::new()
        };
        visited.remove(&obj_addr);
        return Value::String(out);
    }

    if name.ends_with("[]") {
        let val = convert_array(obj, klass, &name, depth, visited);
        visited.remove(&obj_addr);
        return val;
    }

    let mut map = Map::new();
    let mut current = klass;

    while !current.is_null() {
        let mut iter: *mut c_void = ptr::null_mut();
        loop {
            let field = FN_CLASS_GET_FIELDS.unwrap()(current, &mut iter);
            if field.is_null() {
                break;
            }
            if (FN_FIELD_GET_FLAGS.unwrap()(field) & FIELD_ATTRIBUTE_STATIC) != 0 {
                continue;
            }
            let fname = CStr::from_ptr(FN_FIELD_GET_NAME.unwrap()(field))
                .to_string_lossy()
                .into_owned();
            if should_skip_field(&fname) {
                continue;
            }
            let offset = FN_FIELD_GET_OFFSET.unwrap()(field);
            let ftype = FN_FIELD_GET_TYPE.unwrap()(field);
            if ftype.is_null() {
                continue;
            }
            let type_enum = FN_TYPE_GET_TYPE.unwrap()(ftype);
            let addr = (obj as *mut u8).add(offset);
            map.insert(fname, read_value(addr, type_enum, ftype, depth, visited));
        }

        current = FN_CLASS_GET_PARENT.unwrap()(current);
        if !current.is_null() {
            let parent_name = class_name(current);
            if parent_name == "Object" || parent_name == "ValueType" {
                break;
            }
        }
    }

    visited.remove(&obj_addr);
    Value::Object(map)
}

unsafe fn convert_array(
    obj: *mut RawIl2CppObject,
    klass: *mut RawIl2CppClass,
    name: &str,
    depth: usize,
    visited: &mut HashSet<usize>,
) -> Value {
    let len = FN_ARRAY_LENGTH.unwrap()(obj as *mut RawIl2CppArray);
    if len > MAX_ARRAY_LENGTH {
        return Value::Null;
    }
    let data = (obj as *mut u8).add(0x20);

    match name {
        "Int32[]" | "System.Int32[]" => {
            let s = slice::from_raw_parts(data as *const i32, len as usize);
            return Value::Array(s.iter().map(|v| Value::Number(Number::from(*v))).collect());
        }
        "Int64[]" | "System.Int64[]" => {
            let s = slice::from_raw_parts(data as *const i64, len as usize);
            return Value::Array(s.iter().map(|v| Value::Number(Number::from(*v))).collect());
        }
        "Single[]" | "System.Single[]" => {
            let s = slice::from_raw_parts(data as *const f32, len as usize);
            return Value::Array(
                s.iter()
                    .map(|v| {
                        Number::from_f64(*v as f64)
                            .map(Value::Number)
                            .unwrap_or(Value::Null)
                    })
                    .collect(),
            );
        }
        "Byte[]" | "System.Byte[]" => {
            let s = slice::from_raw_parts(data as *const u8, len as usize);
            return Value::Array(s.iter().map(|v| Value::Number(Number::from(*v))).collect());
        }
        "Boolean[]" | "System.Boolean[]" => {
            let s = slice::from_raw_parts(data as *const bool, len as usize);
            return Value::Array(s.iter().map(|v| Value::Bool(*v)).collect());
        }
        _ => {}
    }

    let elem_class = FN_CLASS_GET_ELEMENT_CLASS.unwrap()(klass);
    if elem_class.is_null() {
        return Value::Null;
    }

    if !FN_CLASS_IS_VALUETYPE.unwrap()(elem_class) {
        let mut out = Vec::with_capacity(len as usize);
        for i in 0..len as usize {
            let elem = *(data as *const *mut RawIl2CppObject).add(i);
            out.push(convert_object_to_value(elem, depth + 1, visited));
        }
        return Value::Array(out);
    }

    let mut align = 0u32;
    let stride = FN_CLASS_VALUE_SIZE.unwrap()(elem_class, &mut align) as usize;
    if stride == 0 {
        return Value::Null;
    }

    let elem_name = class_name(elem_class);
    let is_enum = FN_CLASS_IS_ENUM.unwrap()(elem_class);
    let is_obscured = elem_name.starts_with("Obscured");

    let mut out = Vec::with_capacity(len as usize);
    for i in 0..len as usize {
        let elem_ptr = data.add(i * stride);
        let val = if is_enum {
            resolve_enum(elem_ptr, elem_class)
        } else if is_obscured {
            decrypt_obscured(elem_ptr as *mut c_void, elem_class, &elem_name)
                .unwrap_or_else(|| convert_struct(elem_ptr as *mut c_void, elem_class, depth + 1, visited))
        } else {
            convert_struct(elem_ptr as *mut c_void, elem_class, depth + 1, visited)
        };
        out.push(val);
    }
    Value::Array(out)
}
