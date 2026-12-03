//! Defines the cursor arguments and the cursor reply of the FT.AGGREGATE and FT.CURSOR
//! commands.

use super::AggregateReply;
use crate::errors::ParsingError;
use crate::types::{FromRedisValue, Value, from_redis_value};
use crate::{RedisWrite, ToRedisArgs};

/// The arguments that make FT.AGGREGATE return its rows through a cursor.
///
/// # Example
///
/// ```rust
/// use redis::search::CursorOptions;
///
/// let cursor = CursorOptions::new().count(100).max_idle(30_000);
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct CursorOptions {
    count: Option<u64>,
    max_idle: Option<u64>,
}

impl CursorOptions {
    /// Create a cursor with the server's page size and idle time.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the number of rows that each read returns.
    pub fn count(mut self, count: u64) -> Self {
        self.count = Some(count);
        self
    }

    /// Set the time after which the server deletes an unused cursor, in milliseconds.
    pub fn max_idle(mut self, milliseconds: u64) -> Self {
        self.max_idle = Some(milliseconds);
        self
    }
}

impl ToRedisArgs for CursorOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        out.write_arg(b"WITHCURSOR");
        if let Some(count) = self.count {
            out.write_arg(b"COUNT");
            count.write_redis_args(out);
        }
        if let Some(max_idle) = self.max_idle {
            out.write_arg(b"MAXIDLE");
            max_idle.write_redis_args(out);
        }
    }
}

/// Optional arguments for the FT.CURSOR READ command.
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct CursorReadOptions {
    count: Option<u64>,
}

impl CursorReadOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the number of rows that this read returns, in place of the cursor's own page size.
    pub fn count(mut self, count: u64) -> Self {
        self.count = Some(count);
        self
    }
}

impl ToRedisArgs for CursorReadOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if let Some(count) = self.count {
            out.write_arg(b"COUNT");
            count.write_redis_args(out);
        }
    }
}

/// One page of rows from a cursor, with the ID to read the next page.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CursorReply {
    /// The rows of this page.
    pub results: AggregateReply,
    /// The ID of the cursor. It is 0 when the cursor has no more rows; the server has then
    /// deleted the cursor.
    pub cursor_id: u64,
}

impl FromRedisValue for CursorReply {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let Ok([results, cursor_id]) = <[Value; 2]>::try_from(match v {
            Value::Array(elements) => elements,
            _ => Vec::new(),
        }) else {
            return Err(ParsingError::from(
                "cursor reply is not an array of the results and the cursor ID",
            ));
        };
        Ok(Self {
            results: from_redis_value(results)?,
            cursor_id: from_redis_value(cursor_id)
                .map_err(|err| ParsingError::from(format!("cursor ID: {}", err.description)))?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::test_support::parse_fixture;
    use std::str;

    macro_rules! assert_args {
        ($value:expr, $($args:expr),+) => {
            let args = $value.to_redis_args();
            let strings: Vec<_> = args.iter()
                                      .map(|a| str::from_utf8(a.as_ref()).unwrap())
                                      .collect();
            assert_eq!(strings, vec![$($args),+]);
        }
    }

    fn parse(fixture: &str) -> CursorReply {
        CursorReply::from_redis_value(parse_fixture(fixture)).unwrap()
    }

    fn prices(reply: &CursorReply) -> Vec<String> {
        reply
            .results
            .rows
            .iter()
            .map(|row| crate::from_redis_value_ref(&row["price"]).unwrap())
            .collect()
    }

    #[test]
    fn test_cursor_options() {
        assert_args!(CursorOptions::new(), "WITHCURSOR");
        assert_args!(
            CursorOptions::new().count(100).max_idle(30_000),
            "WITHCURSOR",
            "COUNT",
            "100",
            "MAXIDLE",
            "30000"
        );
    }

    #[test]
    fn test_cursor_read_options() {
        assert!(CursorReadOptions::new().to_redis_args().is_empty());
        assert_args!(CursorReadOptions::new().count(5), "COUNT", "5");
    }

    #[test]
    fn test_first_page() {
        for fixture in [
            include_str!("fixtures/redis_resp2_cursor_first.txt"),
            include_str!("fixtures/redis_resp3_cursor_first.txt"),
        ] {
            let reply = parse(fixture);
            assert_ne!(reply.cursor_id, 0);
            assert_eq!(prices(&reply), vec!["25", "80"]);
        }
    }

    #[test]
    fn test_last_page_has_cursor_id_zero() {
        for fixture in [
            include_str!("fixtures/redis_resp2_cursor_read.txt"),
            include_str!("fixtures/redis_resp3_cursor_read.txt"),
        ] {
            let reply = parse(fixture);
            assert_eq!(reply.cursor_id, 0);
            assert_eq!(prices(&reply), vec!["120"]);
        }
    }

    #[test]
    fn test_reply_without_a_cursor_id_is_an_error() {
        let plain = parse_fixture(include_str!("fixtures/redis_resp2.txt"));
        CursorReply::from_redis_value(plain).unwrap_err();
        let error = CursorReply::from_redis_value(Value::Int(1)).unwrap_err();
        assert_eq!(
            error.description,
            "cursor reply is not an array of the results and the cursor ID"
        );
    }
}
