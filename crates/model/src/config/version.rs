//! The versioned wire form of the documents (#499): a [`Config`] and a
//! [`SeriesConfig`] are written with a top-level `version` and read with or
//! without one. Every other field keeps the encoding the derived impls give
//! it, so documents written before the field read back unchanged.

use super::{Config, DOCUMENT_VERSION};
use crate::data_config::SeriesConfig;
use serde::de::{self, DeserializeSeed, IntoDeserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// A `version` a reader accepts: `1` through [`DOCUMENT_VERSION`]. A newer
/// document is refused, naming both versions, instead of being read as a
/// document it is not.
struct Version;

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let version = u32::deserialize(deserializer)?;
        if (1..=DOCUMENT_VERSION).contains(&version) {
            Ok(Version)
        } else {
            Err(serde::de::Error::custom(format_args!(
                "unsupported document version {version}: this release reads versions 1 \
                 through {DOCUMENT_VERSION}"
            )))
        }
    }
}

/// A deserializer that hands the derived struct visitor the document's map
/// with its `version` entries checked ([`Version`]) and left out.
struct SkipVersion<D>(D);

impl<'de, D: Deserializer<'de>> Deserializer<'de> for SkipVersion<D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, D::Error> {
        self.0.deserialize_any(SkipVersionVisitor(visitor))
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        self.0
            .deserialize_struct(name, fields, SkipVersionVisitor(visitor))
    }

    fn is_human_readable(&self) -> bool {
        self.0.is_human_readable()
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map enum identifier ignored_any
    }
}

struct SkipVersionVisitor<V>(V);

impl<'de, V: Visitor<'de>> Visitor<'de> for SkipVersionVisitor<V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        self.0.expecting(formatter)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<V::Value, A::Error> {
        self.0.visit_map(SkipVersionMap(map))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<V::Value, A::Error> {
        self.0.visit_seq(seq)
    }
}

struct SkipVersionMap<A>(A);

impl<'de, A: MapAccess<'de>> MapAccess<'de> for SkipVersionMap<A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, A::Error> {
        let mut seed = Some(seed);
        loop {
            match self.0.next_key_seed(KeySeed(&mut seed))? {
                None => return Ok(None),
                Some(Some(key)) => return Ok(Some(key)),
                // A `version` key: check its value and read the next key.
                Some(None) => {
                    self.0.next_value::<Version>()?;
                }
            }
        }
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, A::Error> {
        self.0.next_value_seed(seed)
    }
}

/// A map key: `None` for `version`, else the derived field seed's value.
struct KeySeed<'a, K>(&'a mut Option<K>);

impl<'de, K: DeserializeSeed<'de>> DeserializeSeed<'de> for KeySeed<'_, K> {
    type Value = Option<K::Value>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_identifier(self)
    }
}

impl<'de, K: DeserializeSeed<'de>> KeySeed<'_, K> {
    fn field<E: de::Error, I: IntoDeserializer<'de, E>>(
        self,
        key: I,
    ) -> Result<Option<K::Value>, E> {
        let seed = self
            .0
            .take()
            .ok_or_else(|| E::custom("a map key was read twice"))?;
        seed.deserialize(key.into_deserializer()).map(Some)
    }
}

impl<'de, K: DeserializeSeed<'de>> Visitor<'de> for KeySeed<'_, K> {
    type Value = Option<K::Value>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a field name")
    }

    fn visit_str<E: de::Error>(self, key: &str) -> Result<Self::Value, E> {
        if key == "version" {
            Ok(None)
        } else {
            self.field(key)
        }
    }

    fn visit_borrowed_str<E: de::Error>(self, key: &'de str) -> Result<Self::Value, E> {
        if key == "version" {
            Ok(None)
        } else {
            self.field(key)
        }
    }

    fn visit_bytes<E: de::Error>(self, key: &[u8]) -> Result<Self::Value, E> {
        if key == b"version" {
            Ok(None)
        } else {
            self.field(key)
        }
    }

    fn visit_u64<E: de::Error>(self, key: u64) -> Result<Self::Value, E> {
        self.field(key)
    }
}

/// The derived (unversioned) impls under `version`: written first on a save,
/// and on a read checked and removed from the map before the derived
/// visitor sees it. The read does not buffer the document (no
/// `#[serde(flatten)]`), so a parse error keeps the line and column of the
/// value that caused it.
macro_rules! versioned {
    ($ty:ty, $body_ser:ident) => {
        struct $body_ser<'a>(&'a $ty);

        impl Serialize for $body_ser<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                <$ty>::serialize(self.0, serializer)
            }
        }

        impl Serialize for $ty {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                #[derive(Serialize)]
                struct Out<'a> {
                    version: u32,
                    #[serde(flatten)]
                    body: $body_ser<'a>,
                }
                Out {
                    version: DOCUMENT_VERSION,
                    body: $body_ser(self),
                }
                .serialize(serializer)
            }
        }

        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                <$ty>::deserialize(SkipVersion(deserializer))
            }
        }
    };
}

versioned!(Config, ConfigBodyOut);
versioned!(SeriesConfig, SeriesBodyOut);

/// A subplot's nested config, written without `version` (only the
/// document's top level carries one) and read with or without it.
pub(crate) mod nested {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(
        config: &Config,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        Config::serialize(config, serializer)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Config, D::Error> {
        Config::deserialize(deserializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::Subplot;

    fn config() -> Config {
        crate::default::default_config()
    }

    #[test]
    fn a_save_writes_the_version_first_and_only_at_the_top() {
        let mut config = config();
        config.subplots.push(Subplot {
            config: crate::default::default_config(),
            ..crate::defaults::subplot()
        });
        let text = serde_json::to_string(&config).unwrap();
        assert!(
            text.starts_with(&format!("{{\"version\":{DOCUMENT_VERSION},")),
            "{text}"
        );
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(value["subplots"][0]["config"].get("version").is_none());
        assert_eq!(serde_json::from_str::<Config>(&text).unwrap(), config);

        let series = SeriesConfig::line("a", "x", "y");
        let text = serde_json::to_string(&series).unwrap();
        assert!(
            text.starts_with(&format!("{{\"version\":{DOCUMENT_VERSION},")),
            "{text}"
        );
        assert_eq!(serde_json::from_str::<SeriesConfig>(&text).unwrap(), series);
    }

    #[test]
    fn a_document_without_a_version_reads_as_the_current_one() {
        let config = config();
        let mut value = serde_json::to_value(&config).unwrap();
        value.as_object_mut().unwrap().remove("version");
        assert_eq!(serde_json::from_value::<Config>(value).unwrap(), config);

        let series = SeriesConfig::line("a", "x", "y");
        let mut value = serde_json::to_value(&series).unwrap();
        value.as_object_mut().unwrap().remove("version");
        assert_eq!(
            serde_json::from_value::<SeriesConfig>(value).unwrap(),
            series
        );
    }

    #[test]
    fn a_newer_or_invalid_version_is_refused() {
        for version in [
            serde_json::json!(DOCUMENT_VERSION + 1),
            serde_json::json!(0),
        ] {
            let mut value = serde_json::to_value(config()).unwrap();
            value["version"] = version.clone();
            let error = serde_json::from_value::<Config>(value)
                .unwrap_err()
                .to_string();
            assert!(error.contains("unsupported document version"), "{error}");
            let mut value = serde_json::to_value(SeriesConfig::line("a", "x", "y")).unwrap();
            value["version"] = version;
            let error = serde_json::from_value::<SeriesConfig>(value)
                .unwrap_err()
                .to_string();
            assert!(error.contains("unsupported document version"), "{error}");
        }
        let mut value = serde_json::to_value(config()).unwrap();
        value["version"] = serde_json::json!("1");
        assert!(serde_json::from_value::<Config>(value).is_err());
    }

    #[test]
    fn a_parse_error_keeps_its_position() {
        let error = serde_json::from_str::<Config>("{\n  \"version\": 1,\n  \"chart_area\": 1\n}")
            .unwrap_err();
        // The value's line, not the document's end (line 4), where a
        // buffered read would report it.
        assert_eq!(error.line(), 3, "{error}");
    }
}
