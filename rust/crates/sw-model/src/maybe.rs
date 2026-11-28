//! `Maybe<T>`: a JSON value that can be absent, `null`, or a value.
//!
//! The page writes many keys as `null` (`editedAt: null`, `source: null`, `export: null`, …) and
//! leaves others out. `Option<T>` can't keep both apart, so a round trip would either add `"x":null`
//! or drop it. Use a `Maybe` field with
//! `#[serde(default, skip_serializing_if = "Maybe::is_absent")]`.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Maybe<T> {
    /// the key is not in the object
    #[default]
    Absent,
    /// `"key": null`
    Null,
    /// `"key": value`
    Some(T),
}

impl<T> Maybe<T> {
    pub fn is_absent(&self) -> bool {
        matches!(self, Maybe::Absent)
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Maybe::Null)
    }
    /// absent or null
    pub fn is_none(&self) -> bool {
        !matches!(self, Maybe::Some(_))
    }
    pub fn get(&self) -> Option<&T> {
        match self {
            Maybe::Some(v) => Some(v),
            _ => None,
        }
    }
    pub fn get_mut(&mut self) -> Option<&mut T> {
        match self {
            Maybe::Some(v) => Some(v),
            _ => None,
        }
    }
    pub fn into_option(self) -> Option<T> {
        match self {
            Maybe::Some(v) => Some(v),
            _ => None,
        }
    }
    pub fn as_ref(&self) -> Maybe<&T> {
        match self {
            Maybe::Absent => Maybe::Absent,
            Maybe::Null => Maybe::Null,
            Maybe::Some(v) => Maybe::Some(v),
        }
    }
    /// Sets a value (`Some`) or `null` (`None`); the key is written either way.
    pub fn set(&mut self, v: Option<T>) {
        *self = v.into();
    }
}

impl<T> From<Option<T>> for Maybe<T> {
    /// `None` becomes `null` (the key is kept)
    fn from(v: Option<T>) -> Self {
        match v {
            Some(v) => Maybe::Some(v),
            None => Maybe::Null,
        }
    }
}

impl<T: Serialize> Serialize for Maybe<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Maybe::Some(v) => v.serialize(s),
            _ => s.serialize_none(),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Maybe<T> {
    /// only called when the key is present (`#[serde(default)]` gives `Absent` otherwise)
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Option::<T>::deserialize(d)?.into())
    }
}
