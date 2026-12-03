//! Defines the reply of the FT.AGGREGATE command.

use crate::errors::ParsingError;
use crate::search::common::Entries;
use crate::types::{FromRedisValue, Value, from_redis_value};
use std::collections::HashMap;

/// The reply to `FT.AGGREGATE`.
///
/// # Example
///
/// ```rust,no_run
/// use redis::{Commands, search::{AggregateOptions, AggregateReply}};
///
/// # fn example() -> redis::RedisResult<()> {
/// # let client = redis::Client::open("redis://127.0.0.1/")?;
/// # let mut con = client.get_connection()?;
/// let options = AggregateOptions::new().load("@price");
/// let reply: AggregateReply = con.ft_aggregate("products", "*", &options)?;
/// for row in &reply.rows {
///     let price: f64 = redis::from_redis_value_ref(&row["price"])?;
///     println!("{price}");
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct AggregateReply {
    /// The number of results that the server reports. The server does not always report the
    /// exact number, so count `rows` to learn how many rows the reply holds.
    pub total_results: u64,
    /// One entry for each row, with the values of the row by name.
    pub rows: Vec<HashMap<String, Value>>,
    /// The warnings that the server attached to the reply.
    pub warnings: Vec<String>,
    /// The entries that have no field of their own.
    pub other: HashMap<String, Value>,
}

impl FromRedisValue for AggregateReply {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        const ROW: &str = "FT.AGGREGATE row";
        match v {
            Value::Array(elements) => {
                let mut elements = elements.into_iter();
                let total_results = elements
                    .next()
                    .ok_or_else(|| ParsingError::from("FT.AGGREGATE reply is empty"))
                    .and_then(from_redis_value)?;
                let rows = elements
                    .map(|row| {
                        from_redis_value(row).map_err(|err| {
                            ParsingError::from(format!("{ROW}: {}", err.description))
                        })
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Self {
                    total_results,
                    rows,
                    warnings: Vec::new(),
                    other: HashMap::new(),
                })
            }
            map @ Value::Map(_) => {
                let mut entries = Entries::new("FT.AGGREGATE reply", map)?;
                let results: Vec<Value> = entries.required("results")?;
                let rows = results
                    .into_iter()
                    .map(|row| {
                        let values = Entries::new(ROW, row)?.optional("extra_attributes")?;
                        Ok(values.unwrap_or_default())
                    })
                    .collect::<Result<_, ParsingError>>()?;
                Ok(Self {
                    total_results: entries.required("total_results")?,
                    rows,
                    warnings: entries.optional("warning")?.unwrap_or_default(),
                    other: entries.into_other(),
                })
            }
            _ => Err(ParsingError::from(
                "FT.AGGREGATE reply is not an array or a map",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::test_support::parse_fixture;

    fn parse(fixture: &str) -> AggregateReply {
        AggregateReply::from_redis_value(parse_fixture(fixture)).unwrap()
    }

    fn text(value: &str) -> Value {
        Value::BulkString(value.as_bytes().to_vec())
    }

    fn row(category: &str, total: &str, count: &str) -> HashMap<String, Value> {
        HashMap::from([
            ("category".to_string(), text(category)),
            ("total".to_string(), text(total)),
            ("count".to_string(), text(count)),
        ])
    }

    #[test]
    fn test_redis_reply() {
        let reply = parse(include_str!("fixtures/redis_resp2.txt"));
        assert_eq!(reply.total_results, 2);
        assert_eq!(
            reply.rows,
            vec![row("shoes", "200", "2"), row("hats", "25", "1")]
        );
        assert!(reply.warnings.is_empty());
        assert!(reply.other.is_empty());
    }

    #[test]
    fn test_redis_resp2_and_resp3_replies_are_equal() {
        let resp2 = parse(include_str!("fixtures/redis_resp2.txt"));
        let mut resp3 = parse(include_str!("fixtures/redis_resp3.txt"));
        assert_eq!(
            resp3.other.remove("format"),
            Some(Value::SimpleString("STRING".to_string()))
        );
        assert_eq!(resp3.other.remove("attributes"), Some(Value::Array(vec![])));
        assert_eq!(resp2, resp3);
    }

    #[test]
    fn test_valkey_reply() {
        let reply = parse(include_str!("fixtures/valkey.txt"));
        assert_eq!(reply.total_results, 2);
        assert_eq!(
            reply.rows,
            vec![row("shoes", "200", "2"), row("hats", "25", "1")]
        );
    }

    #[test]
    fn test_map_reply_keeps_its_warnings() {
        let reply = AggregateReply::from_redis_value(Value::Map(vec![
            (text("total_results"), Value::Int(0)),
            (text("results"), Value::Array(vec![])),
            (
                text("warning"),
                Value::Array(vec![text("Timeout limit was reached")]),
            ),
        ]))
        .unwrap();
        assert_eq!(reply.warnings, vec!["Timeout limit was reached"]);
    }

    #[test]
    fn test_row_that_is_not_a_map_is_an_error() {
        let error =
            AggregateReply::from_redis_value(Value::Array(vec![Value::Int(1), Value::Int(2)]))
                .unwrap_err();
        assert!(error.description.starts_with("FT.AGGREGATE row: "));
    }

    #[test]
    fn test_reply_that_is_not_an_array_or_a_map_is_an_error() {
        let error = AggregateReply::from_redis_value(Value::Int(1)).unwrap_err();
        assert_eq!(
            error.description,
            "FT.AGGREGATE reply is not an array or a map"
        );
        AggregateReply::from_redis_value(Value::Array(vec![])).unwrap_err();
    }
}
