//! Defines the optional arguments and the reply of the FT.PROFILE command.

use super::common::Entries;
use crate::errors::ParsingError;
use crate::types::{FromRedisValue, Value, from_redis_value};
use crate::{RedisWrite, ToRedisArgs};
use std::collections::HashMap;

/// Optional arguments for the FT.PROFILE command.
///
/// # Example
///
/// ```rust
/// use redis::search::ProfileOptions;
///
/// let profile = ProfileOptions::new().limited();
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct ProfileOptions {
    limited: bool,
}

impl ProfileOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Leave the details of the large iterators out of the profile.
    pub fn limited(mut self) -> Self {
        self.limited = true;
        self
    }
}

impl ToRedisArgs for ProfileOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if self.limited {
            out.write_arg(b"LIMITED");
        }
    }
}

/// The reply of the FT.PROFILE command: the results of the profiled command, and the
/// execution details of each shard that ran it.
///
/// `T` is the reply type of the profiled command:
/// [`SearchReply`](crate::search::SearchReply) for a search and
/// [`AggregateReply`](crate::search::AggregateReply) for an aggregation.
///
/// Parsing fails if the reply does not have a results part and a profile part.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProfileReply<T> {
    /// The reply of the profiled command.
    pub results: T,
    /// The execution details of each shard.
    pub shards: Vec<ProfileShard>,
    /// The execution details of the node that merged the shards' results, in the layout
    /// that the server sent.
    pub coordinator: Option<Value>,
}

/// The execution details of one shard, from the FT.PROFILE reply.
///
/// The server sends different entries in different versions, so each typed field is `None`
/// when the server did not send it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProfileShard {
    /// The total run time, in milliseconds.
    pub total_profile_time: Option<f64>,
    /// The time to parse the query, in milliseconds.
    pub parsing_time: Option<f64>,
    /// The time to create the execution plan, in milliseconds.
    pub pipeline_creation_time: Option<f64>,
    /// The warnings that the shard raised. Empty when there are none.
    pub warnings: Vec<String>,
    /// The tree of index iterators, in the layout that the server sent.
    pub iterators_profile: Option<Value>,
    /// The chain of result processors, in the layout that the server sent.
    pub result_processors_profile: Option<Value>,
    /// The entries that have no typed field, keyed by the server's entry name.
    pub other: HashMap<String, Value>,
}

fn parse_warnings(warning: Option<Value>) -> Result<Vec<String>, ParsingError> {
    let mut warnings: Vec<String> = match warning {
        None => Vec::new(),
        Some(list @ (Value::Array(_) | Value::Set(_))) => from_redis_value(list)?,
        Some(single) => vec![from_redis_value(single)?],
    };
    // The server sends the text "None" in place of an empty value.
    warnings.retain(|warning| warning != "None");
    Ok(warnings)
}

impl FromRedisValue for ProfileShard {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let mut entries = Entries::new("FT.PROFILE shard", v)?;
        let warnings = parse_warnings(entries.optional("Warning")?).map_err(|err| {
            ParsingError::from(format!("FT.PROFILE shard `Warning`: {}", err.description))
        })?;
        Ok(Self {
            total_profile_time: entries.optional("Total profile time")?,
            parsing_time: entries.optional("Parsing time")?,
            pipeline_creation_time: entries.optional("Pipeline creation time")?,
            warnings,
            iterators_profile: entries.optional("Iterators profile")?,
            result_processors_profile: entries.optional("Result processors profile")?,
            other: entries.into_other(),
        })
    }
}

impl<T: FromRedisValue> FromRedisValue for ProfileReply<T> {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let (results, profile) = match v {
            Value::Array(parts) => {
                let [results, profile] = <[Value; 2]>::try_from(parts).map_err(|_| {
                    ParsingError::from("FT.PROFILE reply does not have two elements")
                })?;
                (results, profile)
            }
            map @ Value::Map(_) => {
                let mut entries = Entries::new("FT.PROFILE reply", map)?;
                (entries.required("Results")?, entries.required("Profile")?)
            }
            _ => {
                return Err(ParsingError::from(
                    "FT.PROFILE reply is not an array or a map",
                ));
            }
        };
        let mut profile = Entries::new("FT.PROFILE profile", profile)?;
        Ok(Self {
            results: from_redis_value(results)?,
            shards: profile.required("Shards")?,
            coordinator: profile.optional("Coordinator")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::test_support::parse_fixture;
    use crate::search::{AggregateReply, SearchDocumentId, SearchReply};

    fn parse<T: FromRedisValue>(fixture: &str) -> ProfileReply<T> {
        ProfileReply::from_redis_value(parse_fixture(fixture)).unwrap()
    }

    fn shard(entries: Vec<(&str, Value)>) -> Result<ProfileShard, ParsingError> {
        let entries = entries
            .into_iter()
            .map(|(name, value)| (Value::SimpleString(name.into()), value))
            .collect();
        ProfileShard::from_redis_value(Value::Map(entries))
    }

    fn text(value: &str) -> Value {
        Value::SimpleString(value.into())
    }

    #[test]
    fn test_profile_options() {
        assert!(ProfileOptions::new().to_redis_args().is_empty());
        assert_eq!(
            ProfileOptions::new().limited().to_redis_args(),
            vec![b"LIMITED".to_vec()]
        );
    }

    #[test]
    fn test_search_profile_with_a_text_warning_entry() {
        for fixture in [
            include_str!("fixtures/redis_8_0_search_resp2.txt"),
            include_str!("fixtures/redis_8_0_search_resp3.txt"),
        ] {
            let reply: ProfileReply<SearchReply> = parse(fixture);
            assert_eq!(reply.results.total_results, 3);
            let ids: Vec<_> = reply.results.results.iter().map(|row| &row.id).collect();
            assert_eq!(ids, ["product:1", "product:2"]);

            let [shard] = reply.shards.as_slice() else {
                panic!("expected one shard: {:?}", reply.shards);
            };
            assert_eq!(shard.total_profile_time, Some(0.0));
            assert_eq!(shard.parsing_time, Some(0.0));
            assert_eq!(shard.pipeline_creation_time, Some(0.0));
            assert!(shard.warnings.is_empty());
            assert!(shard.iterators_profile.is_some());
            assert!(shard.result_processors_profile.is_some());
            assert!(shard.other.is_empty());
            assert!(reply.coordinator.is_some());
        }
    }

    #[test]
    fn test_search_profile_with_a_list_warning_entry() {
        for fixture in [
            include_str!("fixtures/redis_8_10_search_resp2.txt"),
            include_str!("fixtures/redis_8_10_search_resp3.txt"),
        ] {
            let reply: ProfileReply<SearchReply> = parse(fixture);
            assert_eq!(reply.results.results.len(), 2);

            let [shard] = reply.shards.as_slice() else {
                panic!("expected one shard: {:?}", reply.shards);
            };
            assert!(shard.total_profile_time.unwrap() > 0.0);
            assert!(shard.parsing_time.unwrap() > 0.0);
            assert!(shard.pipeline_creation_time.unwrap() > 0.0);
            assert!(shard.warnings.is_empty());
            let mut other: Vec<_> = shard.other.keys().map(String::as_str).collect();
            other.sort_unstable();
            assert_eq!(other, ["Total GIL time", "Workers queue time"]);
        }
    }

    #[test]
    fn test_aggregate_profile() {
        for fixture in [
            include_str!("fixtures/redis_8_10_aggregate_resp2.txt"),
            include_str!("fixtures/redis_8_10_aggregate_resp3.txt"),
        ] {
            let reply: ProfileReply<AggregateReply> = parse(fixture);
            assert_eq!(reply.results.rows.len(), 2);
            assert_eq!(reply.shards.len(), 1);
        }
    }

    #[test]
    fn test_warnings_are_read_from_a_text_or_a_list() {
        let from_text = shard(vec![("Warning", text("Timeout limit was reached"))]).unwrap();
        assert_eq!(from_text.warnings, ["Timeout limit was reached"]);

        let list = Value::Array(vec![text("Timeout limit was reached"), text("Other")]);
        let from_list = shard(vec![("Warning", list)]).unwrap();
        assert_eq!(from_list.warnings, ["Timeout limit was reached", "Other"]);

        assert!(shard(vec![]).unwrap().warnings.is_empty());
    }

    #[test]
    fn test_row_type_that_does_not_match_the_results_is_an_error() {
        let fixture = parse_fixture(include_str!("fixtures/redis_8_10_search_resp3.txt"));
        ProfileReply::<SearchReply<SearchDocumentId>>::from_redis_value(fixture).unwrap_err();
    }

    #[test]
    fn test_reply_without_a_profile_part_is_an_error() {
        let error =
            ProfileReply::<AggregateReply>::from_redis_value(Value::Array(vec![Value::Array(
                vec![Value::Int(0)],
            )]))
            .unwrap_err();
        assert_eq!(
            error.description,
            "FT.PROFILE reply does not have two elements"
        );

        let error = ProfileReply::<AggregateReply>::from_redis_value(Value::Okay).unwrap_err();
        assert_eq!(
            error.description,
            "FT.PROFILE reply is not an array or a map"
        );
    }
}
