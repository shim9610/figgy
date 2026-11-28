//! The versioned wire form of the documents (#499): a [`Config`] and a
//! [`SeriesConfig`] are written with a top-level `version` and read with or
//! without one. Every other field keeps the encoding the derived impls give
//! it, so documents written before the field read back unchanged.

use super::{Config, DOCUMENT_VERSION};
use crate::data_config::SeriesConfig;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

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

/// `body` written by its derived (unversioned) impl after `version`.
macro_rules! versioned {
    ($ty:ty, $body_ser:ident, $body_de:ident) => {
        struct $body_ser<'a>(&'a $ty);

        impl Serialize for $body_ser<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                <$ty>::serialize(self.0, serializer)
            }
        }

        struct $body_de($ty);

        impl<'de> Deserialize<'de> for $body_de {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                <$ty>::deserialize(deserializer).map($body_de)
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
                #[derive(Deserialize)]
                struct In {
                    #[serde(default, rename = "version")]
                    _version: Option<Version>,
                    #[serde(flatten)]
                    body: $body_de,
                }
                In::deserialize(deserializer).map(|read| read.body.0)
            }
        }
    };
}

versioned!(Config, ConfigBodyOut, ConfigBodyIn);
versioned!(SeriesConfig, SeriesBodyOut, SeriesBodyIn);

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
}
