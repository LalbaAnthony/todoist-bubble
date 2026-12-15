use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// A typed object with the full JSON Todoist sent for it, fields the app does not use included.
#[derive(Clone, Debug, PartialEq)]
pub struct WithRaw<T> {
    pub value: T,
    pub raw: Value,
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for WithRaw<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        match T::deserialize(&raw) {
            Ok(value) => Ok(Self { value, raw }),
            Err(err) => {
                let id = raw
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("without id");
                Err(D::Error::custom(format_args!("object {id}: {err}")))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::Label;

    #[test]
    fn keeps_every_field() {
        let json = json!({
            "id": "2156154810",
            "name": "Food",
            "color": "lime_green",
            "item_order": 0,
            "order_key": "a1V",
            "is_deleted": false,
            "is_favorite": false
        });
        let label: WithRaw<Label> =
            serde_json::from_value(json.clone()).expect("the label deserializes");
        assert_eq!(label.value.name, "Food");
        assert_eq!(label.raw, json);
    }

    #[test]
    fn names_the_object_in_errors() {
        let json = json!({"id": "2156154810", "name": "Food", "is_deleted": false});
        let err =
            serde_json::from_value::<WithRaw<Label>>(json).expect_err("item_order is missing");
        assert!(err.to_string().contains("object 2156154810"), "{err}");
    }
}
