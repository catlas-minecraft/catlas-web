use serde::{Deserialize, Serialize};
use std::ops::Deref;

/// Required JSON field whose value may explicitly be `null`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Nullable<T>(pub Option<T>);

impl<T> Nullable<T> {
    pub const fn is_null(&self) -> bool {
        self.0.is_none()
    }

    pub const fn as_ref(&self) -> Option<&T> {
        self.0.as_ref()
    }

    pub fn into_inner(self) -> Option<T> {
        self.0
    }
}

impl<T> Deref for Nullable<T> {
    type Target = Option<T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> From<Option<T>> for Nullable<T> {
    fn from(value: Option<T>) -> Self {
        Self(value)
    }
}

impl<T> From<Nullable<T>> for Option<T> {
    fn from(value: Nullable<T>) -> Self {
        value.0
    }
}

#[cfg(feature = "openapi")]
mod openapi_impl {
    use super::Nullable;
    use poem_openapi::{
        registry::{MetaSchema, MetaSchemaRef, Registry},
        types::{ParseError, ParseFromJSON, ParseResult, ToJSON, Type},
    };
    use std::borrow::Cow;

    impl<T: Type> Type for Nullable<T> {
        const IS_REQUIRED: bool = true;

        type RawValueType = T::RawValueType;
        type RawElementValueType = T::RawElementValueType;

        fn name() -> Cow<'static, str> {
            format!("nullable_{}", T::name()).into()
        }

        fn schema_ref() -> MetaSchemaRef {
            T::schema_ref().merge(MetaSchema {
                nullable: true,
                ..MetaSchema::ANY
            })
        }

        fn register(registry: &mut Registry) {
            T::register(registry);
        }

        fn as_raw_value(&self) -> Option<&Self::RawValueType> {
            self.0.as_ref().and_then(Type::as_raw_value)
        }

        fn raw_element_iter<'a>(
            &'a self,
        ) -> Box<dyn Iterator<Item = &'a Self::RawElementValueType> + 'a> {
            match &self.0 {
                Some(value) => value.raw_element_iter(),
                None => Box::new(std::iter::empty()),
            }
        }
    }

    impl<T: ToJSON> ToJSON for Nullable<T> {
        fn to_json(&self) -> Option<serde_json::Value> {
            match &self.0 {
                Some(value) => value.to_json(),
                None => Some(serde_json::Value::Null),
            }
        }
    }

    impl<T: ParseFromJSON> ParseFromJSON for Nullable<T> {
        fn parse_from_json(value: Option<serde_json::Value>) -> ParseResult<Self> {
            match value {
                None => Err(ParseError::expected_input()),
                Some(serde_json::Value::Null) => Ok(Self(None)),
                Some(value) => T::parse_from_json(Some(value))
                    .map(|value| Self(Some(value)))
                    .map_err(ParseError::propagate),
            }
        }
    }
}
