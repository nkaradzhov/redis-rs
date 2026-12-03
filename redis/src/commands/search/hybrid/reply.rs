//! Defines the reply of the FT.HYBRID command.

use crate::errors::ParsingError;
use crate::search::common::Entries;
use crate::types::{FromRedisValue, Value};
use std::collections::HashMap;

/// The reply to `FT.HYBRID`.
///
/// Parsing fails if the reply has no total or no rows.
///
/// # Example
///
/// ```rust,no_run
/// use redis::{Commands, search::{HybridOptions, HybridReply, HybridSearch, HybridVectorSearch}};
///
/// # fn example(vector: Vec<u8>) -> redis::RedisResult<()> {
/// # let client = redis::Client::open("redis://127.0.0.1/")?;
/// # let mut con = client.get_connection()?;
/// let reply: HybridReply = con.ft_hybrid(
///     "products",
///     &HybridSearch::new("shoes"),
///     &HybridVectorSearch::new("@embedding", "$vector"),
///     &HybridOptions::new().param("vector", vector),
/// )?;
/// for row in &reply.results {
///     let key: String = redis::from_redis_value_ref(&row["__key"])?;
///     let score: f64 = redis::from_redis_value_ref(&row["__score"])?;
///     println!("{key}: {score}");
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct HybridReply {
    /// The number of documents that matched the query.
    pub total_results: u64,
    /// One entry for each row, with the values of the row by name.
    pub results: Vec<HashMap<String, Value>>,
    /// The warnings that the server attached to the reply.
    pub warnings: Vec<String>,
    /// The time that the server took to run the query, in milliseconds.
    pub execution_time: Option<f64>,
    /// The entries that have no field of their own.
    pub other: HashMap<String, Value>,
}

impl FromRedisValue for HybridReply {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let mut entries = Entries::new("FT.HYBRID reply", v)?;
        Ok(Self {
            total_results: entries.required("total_results")?,
            results: entries.required("results")?,
            warnings: entries.optional("warnings")?.unwrap_or_default(),
            execution_time: entries.optional("execution_time")?,
            other: entries.into_other(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::test_support::parse_fixture;

    fn text(row: &HashMap<String, Value>, name: &str) -> String {
        crate::from_redis_value_ref(&row[name]).unwrap()
    }

    #[test]
    fn test_resp2_and_resp3_replies_parse_to_the_same_rows() {
        let replies = [
            include_str!("fixtures/redis_resp2.txt"),
            include_str!("fixtures/redis_resp3.txt"),
        ]
        .map(|fixture| HybridReply::from_redis_value(parse_fixture(fixture)).unwrap());

        for reply in &replies {
            assert_eq!(reply.total_results, 3);
            let rows: Vec<_> = reply
                .results
                .iter()
                .map(|row| (text(row, "__key"), text(row, "title"), text(row, "score")))
                .collect();
            assert_eq!(
                rows,
                [
                    ("product:1", "running shoes", "0.0327868852459"),
                    ("product:2", "leather boots", "0.0320020481311"),
                    ("product:3", "wool hat", "0.0161290322581"),
                ]
                .map(|(key, title, score)| (
                    key.to_owned(),
                    title.to_owned(),
                    score.to_owned()
                ))
            );
            assert!(reply.warnings.is_empty());
            assert!(reply.execution_time.unwrap() > 0.0);
            assert!(reply.other.is_empty());
        }
        assert_eq!(replies[0].results, replies[1].results);
    }

    #[test]
    fn test_reply_without_results_is_an_error() {
        let reply = Value::Map(vec![(
            Value::SimpleString("total_results".into()),
            Value::Int(0),
        )]);
        let error = HybridReply::from_redis_value(reply).unwrap_err();
        assert_eq!(error.description, "FT.HYBRID reply has no `results` entry");
    }

    #[test]
    fn test_unknown_entries_are_kept() {
        let entry = |name: &str, value| (Value::SimpleString(name.into()), value);
        let reply = Value::Map(vec![
            entry("total_results", Value::Int(0)),
            entry("results", Value::Array(vec![])),
            entry("new_entry", Value::Int(7)),
        ]);
        let reply = HybridReply::from_redis_value(reply).unwrap();
        assert_eq!(reply.execution_time, None);
        assert_eq!(reply.other["new_entry"], Value::Int(7));
    }
}
