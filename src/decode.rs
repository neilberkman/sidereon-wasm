//! Decoding of plain JavaScript objects.
//!
//! Null and undefined omit options and map entries. Null can disable an SP3
//! speed or residual check (orbitClass/speedBound, residualToleranceM,
//! holdOutToleranceM or orbitResidualTolerance), the gapFit and
//! productDisagreementBoundM tests or a media ionosphere correction, delete
//! a RINEX header field or stand for data in a scenario.
//! Unknown options are refused by name. Data records (see [`RECORD`]) may
//! have extra properties.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use js_sys::{
    Array, ArrayBuffer, Float64Array, Function, Map, Number, Reflect, Set, Symbol, Uint8Array,
};
use serde::de::{self, DeserializeOwned, DeserializeSeed, Error as _, Visitor};
use serde_wasm_bindgen::{Deserializer as Plain, Error};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

type Result<T, E = Error> = std::result::Result<T, E>;

// A JavaScript exception must return through Rust so that borrowed handles are
// released. This includes accessors on array slots, iterator results and proxies.
#[wasm_bindgen]
extern "C" {
    // The usual description of an invalid value reads array slots and type tags.
    #[wasm_bindgen(catch, js_name = debugString)]
    fn debug_string(value: &JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_name = __recordIsArray)]
    fn record_is_array(value: &JsValue) -> Result<bool, JsValue>;

    #[wasm_bindgen(catch, js_namespace = Array, js_name = isArray)]
    pub(crate) fn is_array(value: &JsValue) -> Result<bool, JsValue>;

    #[wasm_bindgen(catch, js_namespace = Array, js_name = from)]
    pub(crate) fn array_from(value: &JsValue) -> Result<Array, JsValue>;

    #[wasm_bindgen(catch, js_namespace = Object, js_name = keys)]
    pub(crate) fn keys(value: &JsValue) -> Result<Array, JsValue>;

    #[wasm_bindgen(catch, js_namespace = Object, js_name = getOwnPropertyNames)]
    pub(crate) fn names(value: &JsValue) -> Result<Array, JsValue>;

    #[wasm_bindgen(catch, js_namespace = Object)]
    fn entries(value: &JsValue) -> Result<Array, JsValue>;

    #[wasm_bindgen(catch, js_namespace = Object)]
    pub(crate) fn assign(target: &JsValue, source: &JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_name = __fieldSet)]
    fn field_set(names: &Array) -> Result<Set, JsValue>;

    #[wasm_bindgen(catch, js_name = __isCollection)]
    fn is_collection(value: &JsValue) -> Result<bool, JsValue>;

    type Record;
    #[wasm_bindgen(catch, method, indexing_getter)]
    fn field(this: &Record, name: &JsValue) -> Result<JsValue, JsValue>;

    pub(crate) type InputArray;
    #[wasm_bindgen(catch, method, indexing_getter)]
    pub(crate) fn get(this: &InputArray, index: u32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, method, getter)]
    pub(crate) fn length(this: &InputArray) -> Result<u32, JsValue>;

    #[wasm_bindgen(catch, method)]
    fn every(this: &InputArray, predicate: &Function, receiver: &Set) -> Result<bool, JsValue>;

    type Step;
    #[wasm_bindgen(catch, method, getter)]
    fn done(this: &Step) -> Result<bool, JsValue>;
    #[wasm_bindgen(catch, method, getter)]
    fn value(this: &Step) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_name = String)]
    fn message(value: &JsValue) -> Result<JsValue, JsValue>;
}

/// A property that selects an input form. Leave primitives to the argument
/// decoder so its error names the argument. Propagate errors from objects.
pub(crate) fn member(value: &JsValue, key: &str) -> Result<JsValue, JsValue> {
    if value.is_object() || value.is_function() {
        Reflect::get(value, &key.into())
    } else {
        Ok(JsValue::UNDEFINED)
    }
}

/// A caller-owned array, read by index without invoking its iterator.
pub(crate) fn array<'a>(value: &'a JsValue, expected: &str) -> Result<&'a InputArray, JsValue> {
    if !is_array(value)? {
        return Err(crate::error::type_error(expected));
    }
    Ok(value.unchecked_ref())
}

pub(crate) fn describe(value: &JsValue) -> Result<String, JsValue> {
    let text = debug_string(value)?.as_string().unwrap_or_default();
    Ok(format!("JsValue({text})"))
}

// Even formatting a thrown value can invoke a getter.
pub(crate) fn diagnostic(error: Error) -> Error {
    message(&error.into())
        .unwrap_or_else(|_| "unreadable exception".into())
        .into()
}

// Copy through a fresh typed array. A subclass can override length or buffer.
pub(crate) fn numbers(value: &Float64Array) -> Result<Vec<f64>, JsValue> {
    let ctor = Float64Array::new_with_length(0).constructor();
    Ok(Reflect::construct(&ctor, &Array::of1(value))?
        .unchecked_into::<Float64Array>()
        .to_vec())
}

struct Names {
    fields: Vec<(&'static str, JsValue)>,
    known: Set,
    has: Function,
}

thread_local! {
    /// One lookup per record, by the address and length of its static field list.
    static NAMES: RefCell<HashMap<(usize, usize), Rc<Names>>> = RefCell::default();
}

fn js_names(fields: &'static [&'static str]) -> Result<Rc<Names>> {
    let key = (fields.as_ptr() as usize, fields.len());
    if let Some(names) = NAMES.with_borrow(|cache| cache.get(&key).cloned()) {
        return Ok(names);
    }
    // Constructing a Set may call back into this same decoder.
    let fields: Vec<_> = fields
        .iter()
        .map(|&field| (field, JsValue::from_str(field)))
        .collect();
    let keys = fields.iter().map(|(_, name)| name).collect::<Array>();
    let known = field_set(&keys)?;
    let has = Reflect::get(&known, &"has".into())?.unchecked_into();
    let names = Rc::new(Names { fields, known, has });
    Ok(NAMES.with_borrow_mut(|cache| cache.entry(key).or_insert(names).clone()))
}

/// The container name of a data record (`#[serde(rename(deserialize = "record"))]`):
/// a sample, station, message or result, which may have further properties. A
/// caller passes on records with properties of its own, and the result of one
/// function is the argument of another.
const RECORD: &str = "record";

/// Decode `value`, refusing properties that `T` does not have.
pub(crate) fn from_value<T: DeserializeOwned>(value: JsValue) -> Result<T> {
    T::deserialize(Checked {
        value,
        path: &Path::Root,
        mode: Mode::Options,
    })
    .map_err(diagnostic)
}

#[cfg(feature = "positioning")]
/// Epoch lists also need the original objects for exact times or extra
/// properties. Read each caller-owned slot or iterator just once.
pub(crate) fn rows<T: DeserializeOwned>(value: JsValue) -> Result<(Array, Vec<T>)> {
    #[derive(serde::Deserialize)]
    struct Row(#[serde(deserialize_with = "kept")] JsValue);

    let values: Vec<Row> = from_value(value)?;
    let rows: Array = values.into_iter().map(|row| row.0).collect();
    let decoded = from_value(rows.clone().into())?;
    Ok((rows, decoded))
}

/// [`from_value`] for a target that reads a part of `value`. The caller refuses
/// the unknown properties of `value` itself; those of nested objects are refused
/// here.
pub(crate) fn part_from_value<T: DeserializeOwned>(value: JsValue) -> Result<T> {
    T::deserialize(Checked {
        value,
        path: &Path::Part,
        mode: Mode::Options,
    })
    .map_err(diagnostic)
}

#[cfg(feature = "full")]
/// A data record whose entire schema belongs to the engine. Extra properties
/// are allowed at every depth and a present null is a value.
pub(crate) fn data_from_value<T: DeserializeOwned>(value: JsValue) -> Result<T> {
    T::deserialize(Checked {
        value,
        path: &Path::Root,
        mode: Mode::Data,
    })
    .map_err(diagnostic)
}

/// A property that is known, but that the target does not read: another function
/// reads it from the same object, or a result of the package carries it.
#[derive(Default)]
pub(crate) struct ReadElsewhere;

impl<'de> de::Deserialize<'de> for ReadElsewhere {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer
            .deserialize_ignored_any(de::IgnoredAny)
            .map(|_| Self)
    }
}

/// The value itself, to be decoded in a later step.
pub(crate) fn kept<'de, D: de::Deserializer<'de>>(deserializer: D) -> Result<JsValue, D::Error> {
    serde_wasm_bindgen::preserve::deserialize(deserializer)
}

pub(crate) const BY_TYPE: &str = "__sidereon_by_type";
pub(crate) struct ByType<T>(pub std::marker::PhantomData<T>);

/// Dispatch inside the checked decoder so the variant keeps its parent path
/// and the iterator method already read to select it.
macro_rules! decode_by_type {
    ($name:ident $(<$param:ident>)?, $expected:literal, $($is:ident => $variant:ident),+ $(,)?) => {
        impl<'de $(, $param: serde::de::DeserializeOwned)?> serde::Deserialize<'de>
            for $name $(<$param>)?
        {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                deserializer.deserialize_enum(
                    $crate::decode::BY_TYPE,
                    &[$(stringify!($is)),+],
                    $crate::decode::ByType::<Self>(std::marker::PhantomData),
                )
            }
        }

        impl<'de $(, $param: serde::de::DeserializeOwned)?> serde::de::Visitor<'de>
            for $crate::decode::ByType<$name $(<$param>)?>
        {
            type Value = $name $(<$param>)?;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str($expected)
            }

            fn visit_enum<A: serde::de::EnumAccess<'de>>(self, input: A) -> Result<Self::Value, A::Error> {
                use serde::de::VariantAccess;
                let (kind, value) = input.variant::<String>()?;
                match kind.as_str() {
                    $(stringify!($is) => value.newtype_variant().map($name::$variant),)+
                    _ => Err(serde::de::Error::custom(concat!("expected ", $expected))),
                }
            }
        }
    };
}
pub(crate) use decode_by_type;

#[wasm_bindgen(typescript_custom_section)]
const NUMBER_LIST_TYPES: &str = r#"
/** Named inputs omit null and undefined values. Each pair needs both slots. */
export type NamedValues<T> =
  | Record<string, T | null | undefined>
  | ReadonlyMap<string, T | null | undefined>
  | ReadonlySet<readonly [string, T | null | undefined]>;

/** Numbers as an array or as a typed array. */
export type NumberArray =
  | readonly number[]
  | Float64Array
  | Float32Array
  | Int32Array
  | Uint32Array
  | Int16Array
  | Uint16Array
  | Int8Array
  | Uint8Array;

/** A matrix as an array of rows. */
export type MatrixRows = ReadonlyArray<NumberArray>;
"#;

/// Refuse the first property of `object` that is not in `known`.
pub(crate) fn unknown_key(
    object: &JsValue,
    container: &str,
    known: &[&str],
) -> Result<Option<String>, JsValue> {
    let keys = names(object)?;
    if keys.length() == 0 && is_collection(object)? {
        return Err(crate::error::type_error(&format!(
            "{container} must be an object with named fields"
        )));
    }
    Ok(unknown_field(&keys, known))
}

fn unknown_field(keys: &Array, known: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|key| key.as_string())
        .find(|key| key != "__wbg_ptr" && !known.contains(&key.as_str()))
}

/// A known property that differs from `key` in case or underscores only.
fn meant<'a>(key: &str, known: &[&'a str]) -> Option<&'a str> {
    let plain = |text: &str| text.replace(['_', '-'], "").to_lowercase();
    let key = plain(key);
    known.iter().copied().find(|name| plain(name) == key)
}

/// The text that refuses property `key`, whose place is `path`.
pub(crate) fn unknown_text(path: &str, key: &str, known: &[&str]) -> String {
    let dot = if path.is_empty() || path.ends_with('.') {
        ""
    } else {
        "."
    };
    match meant(key, known) {
        Some(name) => format!("unknown property '{path}{dot}{key}'; did you mean '{name}'?"),
        None => format!("unknown property '{path}{dot}{key}'"),
    }
}

/// Where a value stands in the decoded argument.
enum Path<'a> {
    Root,
    /// An argument of which the target reads a part.
    Part,
    Key(&'a Path<'a>, &'a str),
    Index(&'a Path<'a>, usize),
    Entry(&'a Path<'a>, &'a JsValue),
    ByType(&'a Path<'a>, &'a JsValue),
}

impl Path<'_> {
    fn text(&self) -> String {
        match self {
            Path::Root | Path::Part => String::new(),
            Path::ByType(parent, _) => parent.text(),
            Path::Key(parent, key) => {
                let parent = parent.text();
                if parent.is_empty() {
                    (*key).to_string()
                } else {
                    format!("{parent}.{key}")
                }
            }
            Path::Entry(parent, key) => {
                Path::Key(parent, &key.as_string().unwrap_or_default()).text()
            }
            Path::Index(parent, index) => format!("{}[{index}]", parent.text()),
        }
    }
}

/// How to read properties below this value.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Nullish properties take their defaults.
    Options,
    /// Explicit values, with extra properties allowed throughout.
    Data,
}

struct Checked<'p> {
    mode: Mode,
    value: JsValue,
    path: &'p Path<'p>,
}

impl Checked<'_> {
    fn plain(self) -> Plain {
        Plain::from(self.value)
    }

    fn missing<V>(&self, expected: &dyn de::Expected) -> Result<V> {
        let found = if self.value.is_null() {
            "null"
        } else {
            "undefined"
        };
        Err(Error::invalid_type(de::Unexpected::Other(found), expected))
    }

    /// Describing an object can invoke getters. Only pass primitives to the
    /// scalar decoder, with a visitor that refuses even a unit value.
    #[cold]
    fn wrong_type(self, expected: &dyn de::Expected) -> Error {
        if self.value.is_instance_of::<Uint8Array>() || self.value.is_instance_of::<ArrayBuffer>() {
            return Error::invalid_type(de::Unexpected::Bytes(&[]), expected);
        }
        if self.value.is_object() || self.value.is_function() {
            return match describe(&self.value) {
                Ok(text) => Error::invalid_type(de::Unexpected::Other(&text), expected),
                Err(thrown) => thrown.into(),
            };
        }
        de::Deserializer::deserialize_unit(self.plain(), Expecting(expected)).unwrap_err()
    }

    fn iterator(&self) -> Result<Option<Values>> {
        match self.path {
            Path::ByType(_, method) => Values::with_method(&self.value, method),
            _ => Values::iterator(&self.value),
        }
    }

    fn has_iterator(&self) -> Result<bool> {
        match self.path {
            Path::ByType(_, method) => Ok(!method.is_null_or_undefined()),
            _ => Ok(Reflect::has(&self.value, &Symbol::iterator())?),
        }
    }

    fn require_record(&self) -> Result<()> {
        if record_is_array(&self.value)? {
            let path = self.path.text();
            let place = if path.is_empty() { "argument" } else { &path };
            return Err(Error::custom(format!(
                "{place} must be an object, got an array"
            )));
        }
        Ok(())
    }

    fn check_fields(&self, fields: &[&str], allowed: &Names) -> Result<()> {
        // Check all names together. Only translate individual keys on error.
        let keys = names(&self.value)?;
        if keys
            .unchecked_ref::<InputArray>()
            .every(&allowed.has, &allowed.known)?
        {
            return Ok(());
        }
        if let Some(key) = unknown_field(&keys, fields) {
            return Err(Error::custom(unknown_text(&self.path.text(), &key, fields)));
        }
        Ok(())
    }
}

struct Expecting<'a>(&'a dyn de::Expected);

impl<'de> Visitor<'de> for Expecting<'_> {
    type Value = std::convert::Infallible;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

macro_rules! forward {
    ($($method:ident)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            if self.value.is_object() || self.value.is_function() {
                return Err(self.wrong_type(&visitor));
            }
            de::Deserializer::$method(self.plain(), visitor)
        }
    )*};
}

impl<'de> de::Deserializer<'de> for Checked<'_> {
    type Error = Error;

    forward! {
        deserialize_bool deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64
        deserialize_i128 deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64
        deserialize_u128 deserialize_f32 deserialize_char deserialize_str
        deserialize_unit deserialize_identifier
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.value.as_string() {
            Some(s) => visitor.visit_string(s),
            None => Err(self.wrong_type(&visitor)),
        }
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.value.as_f64() {
            Some(n) => visitor.visit_f64(n),
            None => Err(self.wrong_type(&visitor)),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_unit()
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if is_array(&self.value)? {
            return self.deserialize_seq(visitor);
        }
        if !self.value.is_instance_of::<Uint8Array>() && !self.value.is_instance_of::<ArrayBuffer>()
        {
            return Err(self.wrong_type(&visitor));
        }
        let ctor = Uint8Array::new_with_length(0).constructor();
        let bytes =
            Reflect::construct(&ctor, &Array::of1(&self.value))?.unchecked_into::<Uint8Array>();
        visitor.visit_byte_buf(bytes.to_vec())
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_byte_buf(visitor)
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if is_array(&self.value)? {
            self.deserialize_seq(visitor)
        } else if self.value.is_null_or_undefined() {
            visitor.visit_unit()
        } else if let Some(flag) = self.value.as_bool() {
            visitor.visit_bool(flag)
        } else if self.value.is_bigint() {
            match i64::try_from(self.value) {
                Ok(n) => visitor.visit_i64(n),
                Err(value) => match u64::try_from(value) {
                    Ok(n) => visitor.visit_u64(n),
                    Err(_) => Err(Error::custom("Couldn't deserialize i64 or u64 from a BigInt outside i64::MIN..u64::MAX bounds")),
                },
            }
        } else if let Some(n) = self.value.as_f64() {
            if Number::is_safe_integer(&self.value) {
                visitor.visit_i64(n as i64)
            } else {
                visitor.visit_f64(n)
            }
        } else if let Some(text) = self.value.as_string() {
            visitor.visit_string(text)
        } else if self.value.is_instance_of::<Uint8Array>()
            || self.value.is_instance_of::<ArrayBuffer>()
        {
            self.deserialize_byte_buf(visitor)
        } else if self.value.is_object() && (!self.has_iterator()? || self.value.has_type::<Map>())
        {
            self.deserialize_map(visitor)
        } else {
            Err(self.wrong_type(&visitor))
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.value.is_null_or_undefined() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.mode == Mode::Options && self.value.is_null_or_undefined() {
            return self.missing(&visitor);
        }
        let iter = if is_array(&self.value)? {
            Values::array(self.value)?
        } else {
            let Some(mut iter) = self.iterator()? else {
                return Err(self.wrong_type(&visitor));
            };
            if self.mode == Mode::Options {
                // Finish reading the iterable before decoding its first element.
                let mut items = Vec::new();
                while let Some(item) = iter.next()? {
                    items.push(item);
                }
                Values::List(items.into_iter())
            } else {
                iter
            }
        };
        visitor.visit_seq(Items {
            iter,
            index: 0,
            path: self.path,
            mode: self.mode,
        })
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value> {
        // Also the form of a value that is kept as it is.
        self.plain().deserialize_tuple_struct(name, len, visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.mode == Mode::Options && self.value.is_null_or_undefined() {
            return self.missing(&visitor);
        }
        let entries = match self.iterator()? {
            Some(iter) => iter,
            None if self.value.is_object() => Values::array(entries(&self.value)?.into())?,
            None => return Err(self.wrong_type(&visitor)),
        };
        visitor.visit_map(Entries {
            parent: &self,
            entries,
            next: None,
        })
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        if !self.value.is_object() {
            return Err(self.wrong_type(&visitor));
        }
        self.require_record()?;
        let names = js_names(fields)?;
        let result = visitor.visit_map(Fields {
            parent: &self,
            fields: names.fields.iter(),
            found: false,
            next: None,
        });
        if name != RECORD && self.mode == Mode::Options && !matches!(self.path, Path::Part) {
            self.check_fields(fields, &names)?;
        }
        result
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        if name == BY_TYPE {
            let path = self.path;
            let dispatch = || {
                let mut method = JsValue::UNDEFINED;
                let tag = if self.value.is_string() {
                    "Text"
                } else if self.value.as_bool().is_some() {
                    "Flag"
                } else if self.value.is_object() {
                    method = Reflect::get(&self.value, &Symbol::iterator())?;
                    if method.is_null_or_undefined() {
                        "Object"
                    } else {
                        "List"
                    }
                } else {
                    "Other"
                };
                visitor.visit_enum(Variant {
                    tag,
                    payload: Checked {
                        path: &Path::ByType(path, &method),
                        ..self
                    },
                })
            };
            return dispatch().map_err(|err| {
                let place = path.text();
                if place.is_empty() {
                    err
                } else {
                    Error::custom(format!("{place}: {}", diagnostic(err)))
                }
            });
        }
        let (tag, payload) = if let Some(tag) = self.value.as_string() {
            (tag, JsValue::UNDEFINED)
        } else if self.value.is_object() {
            self.require_record()?;
            let entries = entries(&self.value)?;
            if entries.length() != 1 {
                return Err(Error::invalid_length(entries.length() as usize, &"1"));
            }
            let entry: Array = entries.get(0).unchecked_into();
            (entry.get(0).as_string().unwrap_or_default(), entry.get(1))
        } else {
            return Err(self.wrong_type(&visitor));
        };
        visitor.visit_enum(Variant {
            tag: &tag,
            payload: Checked {
                mode: self.mode,
                path: &Path::Key(self.path, &tag),
                value: payload,
            },
        })
    }
}

/// The properties of a struct, in the order of its fields.
struct Fields<'a> {
    parent: &'a Checked<'a>,
    fields: std::slice::Iter<'a, (&'static str, JsValue)>,
    found: bool,
    next: Option<(&'static str, JsValue)>,
}

impl Fields<'_> {
    fn next_field(&mut self) -> Result<Option<&'static str>> {
        let object = self.parent.value.unchecked_ref::<Record>();
        for (field, key) in self.fields.by_ref() {
            let value = object.field(key)?;
            if self.parent.mode == Mode::Options {
                if value.is_null_or_undefined() {
                    continue;
                }
            } else if value.is_undefined() && !Reflect::has(object, key)? {
                continue;
            }
            self.found = true;
            self.next = Some((field, value));
            return Ok(Some(field));
        }
        if !self.found && is_collection(object)? {
            let path = self.parent.path.text();
            let place = if path.is_empty() { "argument" } else { &path };
            return Err(Error::custom(format!(
                "{place} must be an object with named fields"
            )));
        }
        Ok(None)
    }
}

impl<'de> de::MapAccess<'de> for Fields<'_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        self.next_field()?
            .map(|field| seed.deserialize(de::value::StrDeserializer::<Error>::new(field)))
            .transpose()
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let (field, value) = self
            .next
            .take()
            .ok_or_else(|| Error::custom("a value without a key"))?;
        seed.deserialize(Checked {
            value,
            mode: self.parent.mode,
            path: &Path::Key(self.parent.path, field),
        })
    }
}

/// The same sequence and map visitors read arrays by index, collected lists
/// in order, and iterators one item at a time.
enum Values {
    Array(InputArray, std::ops::Range<u32>),
    List(std::vec::IntoIter<JsValue>),
    Iter(JsValue, Function),
}

impl Values {
    fn array(value: JsValue) -> Result<Self> {
        let array = value.unchecked_into::<InputArray>();
        let length = array.length()?;
        Ok(Self::Array(array, 0..length))
    }

    fn iterator(value: &JsValue) -> Result<Option<Self>> {
        let method = Reflect::get(value, &Symbol::iterator())?;
        Self::with_method(value, &method)
    }

    fn with_method(value: &JsValue, method: &JsValue) -> Result<Option<Self>> {
        let Some(method) = method.dyn_ref::<Function>() else {
            return Ok(None);
        };
        let iterator = method.call0(value)?;
        let next = Reflect::get(&iterator, &"next".into())?
            .dyn_into::<Function>()
            .map_err(|_| Error::custom("iterator.next must be a function"))?;
        Ok(Some(Self::Iter(iterator, next)))
    }

    fn next(&mut self) -> Result<Option<JsValue>> {
        Ok(match self {
            Self::Array(array, indices) => indices.next().map(|i| array.get(i)).transpose()?,
            Self::List(iter) => iter.next(),
            Self::Iter(iterator, next) => {
                let step = next.call0(iterator)?;
                if !step.is_object() {
                    return Err(Error::custom("iterator.next() must return an object"));
                }
                let step = step.unchecked_ref::<Step>();
                if step.done()? {
                    None
                } else {
                    Some(step.value()?)
                }
            }
        })
    }

    fn next_pair(&mut self, mode: Mode) -> Result<Option<(JsValue, JsValue)>> {
        while let Some(entry) = self.next()? {
            let pair = entry.unchecked_ref::<InputArray>();
            let (key, value) = (pair.get(0)?, pair.get(1)?);
            if (key.is_undefined() && !Reflect::has(&entry, &0.into())?)
                || (value.is_undefined() && !Reflect::has(&entry, &1.into())?)
            {
                return Err(Error::custom("expected a key-value pair"));
            }
            if mode == Mode::Data || !value.is_null_or_undefined() {
                return Ok(Some((key, value)));
            }
        }
        Ok(None)
    }
}

/// Records with user-defined names and a separate check for each value.
/// Read and check one property at a time, stopping on the first error.
pub(crate) fn properties(
    object: &JsValue,
    name: &str,
    mut visit: impl FnMut(String, JsValue) -> Result<(), JsValue>,
) -> Result<(), JsValue> {
    use crate::error::type_error;
    if !object.is_object() || is_array(object)? {
        return Err(type_error(&format!("{name} must be an object")));
    }
    let invalid = |e| type_error(&format!("invalid {name}: {}", diagnostic(e)));
    if let Some(mut iter) = Values::iterator(object).map_err(invalid)? {
        while let Some((key, value)) = iter.next_pair(Mode::Options).map_err(invalid)? {
            let key = key
                .as_string()
                .ok_or_else(|| type_error(&format!("{name} keys must be strings")))?;
            visit(key, value)?;
        }
    } else {
        for key in keys(object)?.iter() {
            let value = Reflect::get(object, &key)?;
            if !value.is_null_or_undefined() {
                visit(key.as_string().unwrap(), value)?;
            }
        }
    }
    Ok(())
}

struct Entries<'a> {
    parent: &'a Checked<'a>,
    entries: Values,
    next: Option<(JsValue, JsValue)>,
}

impl<'de> de::MapAccess<'de> for Entries<'_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        if let Some((key, value)) = self.entries.next_pair(self.parent.mode)? {
            // Keep the original key for the path. Convert it to text only on error.
            let name = seed.deserialize(Checked {
                value: key.clone(),
                path: self.parent.path,
                mode: self.parent.mode,
            })?;
            self.next = Some((key, value));
            return Ok(Some(name));
        }
        Ok(None)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let (key, value) = self
            .next
            .take()
            .ok_or_else(|| Error::custom("a value without a key"))?;
        seed.deserialize(Checked {
            value,
            mode: self.parent.mode,
            path: &Path::Entry(self.parent.path, &key),
        })
    }
}

struct Items<'a> {
    iter: Values,
    index: usize,
    path: &'a Path<'a>,
    mode: Mode,
}

impl<'de> de::SeqAccess<'de> for Items<'_> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        let Some(value) = self.iter.next()? else {
            return Ok(None);
        };
        let path = Path::Index(self.path, self.index);
        self.index += 1;
        seed.deserialize(Checked {
            value,
            path: &path,
            mode: self.mode,
        })
        .map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        match &self.iter {
            Values::List(iter) => Some(iter.len()),
            _ => None,
        }
    }
}

struct Variant<'a> {
    tag: &'a str,
    payload: Checked<'a>,
}

impl<'de, 'a> de::EnumAccess<'de> for Variant<'a> {
    type Error = Error;
    type Variant = Checked<'a>;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Checked<'a>)> {
        let tag = seed.deserialize(de::value::StrDeserializer::<Error>::new(self.tag))?;
        Ok((tag, self.payload))
    }
}

impl<'de> de::VariantAccess<'de> for Checked<'_> {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        de::Deserialize::deserialize(self)
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value> {
        de::Deserializer::deserialize_tuple(self, len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        de::Deserializer::deserialize_struct(self, "", fields, visitor)
    }
}
