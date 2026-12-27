//! Decoding of plain JavaScript objects.
//!
//! [`from_value`] reads what `serde_wasm_bindgen::from_value` reads, with two
//! rules for the objects that are read by property name, at every depth:
//!
//! - a property the target does not have is refused by name, so that a
//!   misspelled or misplaced option is never ignored; data records are exempt,
//!   see [`RECORD`];
//! - a property that is `null` or `undefined` counts as not stated, so that the
//!   target takes its default.
//!
//! Every function of the package decodes its arguments here.

use std::cell::RefCell;
use std::collections::HashMap;

use js_sys::{Array, Object, Reflect};
use serde::de::{self, DeserializeOwned, DeserializeSeed, Error as _, Visitor};
use serde_wasm_bindgen::{Deserializer as Plain, Error};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

type Result<T> = std::result::Result<T, Error>;

thread_local! {
    /// JavaScript strings of the field names, by the address of the name.
    static NAMES: RefCell<HashMap<(usize, usize), JsValue>> = RefCell::default();
    static PLAIN_PROTOTYPE: Object = Object::get_prototype_of(&Object::new());
}

fn js_name(name: &'static str) -> JsValue {
    NAMES.with_borrow_mut(|names| {
        names
            .entry((name.as_ptr() as usize, name.len()))
            .or_insert_with(|| JsValue::from_str(name))
            .clone()
    })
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
    })
}

/// [`from_value`] for a target that reads a part of `value`. The caller refuses
/// the unknown properties of `value` itself; those of nested objects are refused
/// here.
pub(crate) fn part_from_value<T: DeserializeOwned>(value: JsValue) -> Result<T> {
    T::deserialize(Checked {
        value,
        path: &Path::Part,
    })
}

/// A property that is known, but that the target does not read: another function
/// reads it from the same object, or a result of the package carries it.
#[derive(Default)]
pub(crate) struct ReadElsewhere;

impl<'de> de::Deserialize<'de> for ReadElsewhere {
    fn deserialize<D: de::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        deserializer
            .deserialize_ignored_any(de::IgnoredAny)
            .map(|_| Self)
    }
}

/// The value itself, to be decoded in a later step.
pub(crate) fn kept<'de, D: de::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<JsValue, D::Error> {
    serde_wasm_bindgen::preserve::deserialize(deserializer)
}

pub(crate) fn is_text(value: &JsValue) -> bool {
    value.is_string()
}

pub(crate) fn is_flag(value: &JsValue) -> bool {
    value.as_bool().is_some()
}

pub(crate) fn is_list(value: &JsValue) -> bool {
    value.is_object() && !is_object(value)
}

pub(crate) fn is_object(value: &JsValue) -> bool {
    value.is_object() && matches!(js_sys::try_iter(value), Ok(None))
}

/// `Deserialize` for an enum whose variant follows from the JavaScript type of
/// the value. Unlike an untagged enum it keeps the error of the variant, which
/// names an unknown property.
macro_rules! decode_by_type {
    ($name:ident $(<$param:ident>)?, $expected:literal, $($is:ident => $variant:ident),+ $(,)?) => {
        impl<'de $(, $param: serde::de::DeserializeOwned)?> serde::Deserialize<'de>
            for $name $(<$param>)?
        {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = $crate::decode::kept(deserializer)?;
                $(if $crate::decode::$is(&value) {
                    return $crate::decode::from_value(value)
                        .map(Self::$variant)
                        .map_err(serde::de::Error::custom);
                })+
                Err(serde::de::Error::custom(concat!("expected ", $expected)))
            }
        }
    };
}
pub(crate) use decode_by_type;

#[wasm_bindgen(typescript_custom_section)]
const NUMBER_LIST_TYPES: &str = r#"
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
pub(crate) fn unknown_key(object: &JsValue, known: &[&str]) -> Option<String> {
    Object::get_own_property_names(object.unchecked_ref::<Object>())
        .iter()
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
}

impl Path<'_> {
    fn text(&self) -> String {
        match self {
            Path::Root | Path::Part => String::new(),
            Path::Key(Path::Root | Path::Part, key) => (*key).to_string(),
            Path::Key(parent, key) => format!("{}.{key}", parent.text()),
            Path::Index(parent, index) => format!("{}[{index}]", parent.text()),
        }
    }
}

struct Checked<'p> {
    value: JsValue,
    path: &'p Path<'p>,
}

impl Checked<'_> {
    fn plain(self) -> Plain {
        Plain::from(self.value)
    }

    fn is_nullish(&self) -> bool {
        self.value.is_null() || self.value.is_undefined()
    }

    fn missing<V>(&self, expected: &dyn de::Expected) -> Result<V> {
        let found = if self.value.is_null() {
            "null"
        } else {
            "undefined"
        };
        Err(Error::invalid_type(de::Unexpected::Other(found), expected))
    }

    /// Whether `deserialize_any` reads the value as an object of properties.
    fn is_record(&self) -> bool {
        self.value.is_object()
            && !Array::is_array(&self.value)
            && !self.value.is_instance_of::<js_sys::Uint8Array>()
            && !self.value.is_instance_of::<js_sys::ArrayBuffer>()
            && matches!(js_sys::try_iter(&self.value), Ok(None))
    }
}

macro_rules! forward {
    ($($method:ident)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            de::Deserializer::$method(self.plain(), visitor)
        }
    )*};
}

impl<'de> de::Deserializer<'de> for Checked<'_> {
    type Error = Error;

    forward! {
        deserialize_bool deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64
        deserialize_i128 deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64
        deserialize_u128 deserialize_f32 deserialize_f64 deserialize_char deserialize_str
        deserialize_string deserialize_bytes deserialize_byte_buf deserialize_unit
        deserialize_identifier deserialize_ignored_any
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if Array::is_array(&self.value) {
            self.deserialize_seq(visitor)
        } else if self.is_record() {
            visitor.visit_map(Entries::new(&self.value, self.path, true))
        } else {
            self.plain().deserialize_any(visitor)
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.is_nullish() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        self.plain().deserialize_unit_struct(name, visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.is_nullish() {
            return self.missing(&visitor);
        }
        if let Some(array) = self.value.dyn_ref::<Array>() {
            return visitor.visit_seq(Items {
                iter: array.iter(),
                index: 0,
                path: self.path,
            });
        }
        match js_sys::try_iter(&self.value)? {
            Some(iter) if self.value.is_object() => {
                let items = iter.collect::<std::result::Result<Vec<_>, _>>()?;
                visitor.visit_seq(Items {
                    iter: items.into_iter(),
                    index: 0,
                    path: self.path,
                })
            }
            _ => self.plain().deserialize_seq(visitor),
        }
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

    /// A map whose keys are data; every key is kept.
    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        if self.is_nullish() {
            self.missing(&visitor)
        } else if self.is_record() {
            visitor.visit_map(Entries::new(&self.value, self.path, false))
        } else {
            self.plain().deserialize_map(visitor)
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        if !self.value.is_object() || Array::is_array(&self.value) {
            return self.plain().deserialize_struct(name, fields, visitor);
        }
        let mut found = 0;
        let result = visitor.visit_map(Fields {
            object: &self.value,
            fields: fields.iter(),
            next: None,
            found: &mut found,
            path: self.path,
        });
        if name == RECORD {
            return result;
        }
        // A plain object whose properties were all read needs no look at their names.
        let object: &Object = self.value.unchecked_ref();
        let all_read = Object::get_own_property_names(object).length() == found
            && PLAIN_PROTOTYPE.with(|plain| Object::is(plain, &Object::get_prototype_of(object)));
        if !all_read && !matches!(self.path, Path::Part) {
            if let Some(key) = unknown_key(&self.value, fields) {
                return Err(Error::custom(unknown_text(&self.path.text(), &key, fields)));
            }
        }
        result
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        if !self.is_record() {
            return self.plain().deserialize_enum(name, variants, visitor);
        }
        let entries = Object::entries(self.value.unchecked_ref());
        if entries.length() != 1 {
            return Err(Error::invalid_length(entries.length() as usize, &"1"));
        }
        let entry: Array = entries.get(0).unchecked_into();
        let tag = entry.get(0).as_string().unwrap_or_default();
        visitor.visit_enum(Variant {
            path: &Path::Key(self.path, &tag),
            tag: &tag,
            payload: entry.get(1),
        })
    }
}

/// The properties of a struct, in the order of its fields.
struct Fields<'a> {
    object: &'a JsValue,
    fields: std::slice::Iter<'static, &'static str>,
    next: Option<(&'static str, JsValue)>,
    found: &'a mut u32,
    path: &'a Path<'a>,
}

impl<'de> de::MapAccess<'de> for Fields<'_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        for field in self.fields.by_ref() {
            let key = js_name(field);
            let value = Reflect::get(self.object, &key)?;
            if value.is_undefined() || value.is_null() {
                if value.is_null() || Reflect::has(self.object, &key)? {
                    *self.found += 1;
                }
                continue;
            }
            *self.found += 1;
            self.next = Some((field, value));
            return seed
                .deserialize(de::value::StrDeserializer::<Error>::new(field))
                .map(Some);
        }
        Ok(None)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let (field, value) = self
            .next
            .take()
            .ok_or_else(|| Error::custom("a value without a key"))?;
        seed.deserialize(Checked {
            value,
            path: &Path::Key(self.path, field),
        })
    }
}

/// The own properties of an object whose names the target reads as they are.
struct Entries<'a> {
    entries: Array,
    index: u32,
    next: Option<(String, JsValue)>,
    skip_unstated: bool,
    path: &'a Path<'a>,
}

impl<'a> Entries<'a> {
    fn new(object: &JsValue, path: &'a Path<'a>, skip_unstated: bool) -> Self {
        Self {
            entries: Object::entries(object.unchecked_ref()),
            index: 0,
            next: None,
            skip_unstated,
            path,
        }
    }
}

impl<'de> de::MapAccess<'de> for Entries<'_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        while self.index < self.entries.length() {
            let entry: Array = self.entries.get(self.index).unchecked_into();
            self.index += 1;
            let (key, value) = (entry.get(0).as_string().unwrap_or_default(), entry.get(1));
            if self.skip_unstated && (value.is_null() || value.is_undefined()) {
                continue;
            }
            let name = seed.deserialize(de::value::StrDeserializer::<Error>::new(&key))?;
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
            path: &Path::Key(self.path, &key),
        })
    }
}

struct Items<'a, I> {
    iter: I,
    index: usize,
    path: &'a Path<'a>,
}

impl<'de, I: Iterator<Item = JsValue>> de::SeqAccess<'de> for Items<'_, I> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>> {
        let Some(value) = self.iter.next() else {
            return Ok(None);
        };
        let path = Path::Index(self.path, self.index);
        self.index += 1;
        seed.deserialize(Checked { value, path: &path }).map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        self.iter.size_hint().1
    }
}

struct Variant<'a> {
    tag: &'a str,
    payload: JsValue,
    path: &'a Path<'a>,
}

impl<'de, 'a> de::EnumAccess<'de> for Variant<'a> {
    type Error = Error;
    type Variant = Checked<'a>;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Checked<'a>)> {
        let tag = seed.deserialize(de::value::StrDeserializer::<Error>::new(self.tag))?;
        let payload = Checked {
            value: self.payload,
            path: self.path,
        };
        Ok((tag, payload))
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
