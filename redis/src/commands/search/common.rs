//! Types that several Search commands share.

use crate::errors::ParsingError;
use crate::types::{FromRedisValue, Value, from_redis_value};
use crate::{RedisWrite, ToRedisArgs, ToSingleRedisArg};
use std::collections::HashMap;

/// The direction of a sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SortOrder {
    /// The smallest value comes first.
    Ascending,
    /// The largest value comes first.
    Descending,
}

impl ToRedisArgs for SortOrder {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        out.write_arg(match self {
            Self::Ascending => b"ASC",
            Self::Descending => b"DESC",
        });
    }
}

impl ToSingleRedisArg for SortOrder {}

/// The named values that a query refers to as `$name`.
///
/// The values are kept as bytes, so a vector blob passes through unchanged.
#[derive(Default, Clone, Debug)]
pub(crate) struct QueryParams {
    names_and_values: Vec<Vec<u8>>,
}

impl QueryParams {
    pub(crate) fn push<N: ToSingleRedisArg, V: ToSingleRedisArg>(&mut self, name: N, value: V) {
        name.write_redis_args(&mut self.names_and_values);
        value.write_redis_args(&mut self.names_and_values);
    }
}

impl ToRedisArgs for QueryParams {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if self.names_and_values.is_empty() {
            return;
        }
        out.write_arg(b"PARAMS");
        self.names_and_values.len().write_redis_args(out);
        for arg in &self.names_and_values {
            out.write_arg(arg);
        }
    }
}

/// The entries of a reply, keyed by name, from a RESP3 map or a RESP2 flat array.
pub(crate) struct Entries {
    reply: &'static str,
    entries: HashMap<String, Value>,
}

impl Entries {
    pub(crate) fn new(reply: &'static str, value: Value) -> Result<Self, ParsingError> {
        let entries = from_redis_value(value)
            .map_err(|err| ParsingError::from(format!("{reply}: {}", err.description)))?;
        Ok(Self { reply, entries })
    }

    pub(crate) fn optional<T: FromRedisValue>(
        &mut self,
        name: &str,
    ) -> Result<Option<T>, ParsingError> {
        self.entries
            .remove(name)
            .map(|value| {
                from_redis_value(value).map_err(|err| {
                    ParsingError::from(format!("{} `{name}`: {}", self.reply, err.description))
                })
            })
            .transpose()
    }

    pub(crate) fn required<T: FromRedisValue>(&mut self, name: &str) -> Result<T, ParsingError> {
        self.optional(name)?
            .ok_or_else(|| ParsingError::from(format!("{} has no `{name}` entry", self.reply)))
    }

    pub(crate) fn into_other(self) -> HashMap<String, Value> {
        self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sort_order_arguments() {
        assert_eq!(SortOrder::Ascending.to_redis_args(), vec![b"ASC".to_vec()]);
        assert_eq!(
            SortOrder::Descending.to_redis_args(),
            vec![b"DESC".to_vec()]
        );
    }

    #[test]
    fn test_without_params_no_arguments_are_written() {
        assert!(QueryParams::default().to_redis_args().is_empty());
    }

    #[test]
    fn test_params_are_written_with_their_count() {
        let mut params = QueryParams::default();
        params.push("a", 1);
        params.push("b", 2);
        assert_eq!(
            params.to_redis_args(),
            vec![
                b"PARAMS".to_vec(),
                b"4".to_vec(),
                b"a".to_vec(),
                b"1".to_vec(),
                b"b".to_vec(),
                b"2".to_vec(),
            ]
        );
    }

    #[test]
    fn test_binary_param_value_is_written_unchanged() {
        let blob: &[u8] = &[0x00, 0xff, b'\r', b'\n', 0x80];
        let mut params = QueryParams::default();
        params.push("blob", blob);
        assert_eq!(params.to_redis_args()[3], blob);
    }
}
