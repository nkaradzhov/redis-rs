//! Defines the optional arguments of the FT.SUGADD and FT.SUGGET commands.

use crate::{RedisWrite, ToRedisArgs, ToSingleRedisArg};

/// Optional arguments for the FT.SUGADD command.
///
/// # Example
///
/// ```rust
/// use redis::search::SugAddOptions;
///
/// let options = SugAddOptions::new().increment().payload("product:1");
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct SugAddOptions {
    increment: bool,
    payload: Option<Vec<u8>>,
}

impl SugAddOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add the given score to the score of an existing suggestion. Without this, the given
    /// score replaces it.
    pub fn increment(mut self) -> Self {
        self.increment = true;
        self
    }

    /// Store a payload with the suggestion. FT.SUGGET returns it when
    /// [`SugGetOptions::with_payloads`] is set.
    pub fn payload<P: ToSingleRedisArg>(mut self, payload: P) -> Self {
        self.payload = Some(payload.to_redis_args().concat());
        self
    }
}

impl ToRedisArgs for SugAddOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if self.increment {
            out.write_arg(b"INCR");
        }
        if let Some(payload) = &self.payload {
            out.write_arg(b"PAYLOAD");
            out.write_arg(payload);
        }
    }
}

/// Optional arguments for the FT.SUGGET command.
///
/// [`with_scores`](Self::with_scores) and [`with_payloads`](Self::with_payloads) change the
/// layout of the reply. See `ft_sugget` for the reply type that matches each layout.
///
/// # Example
///
/// ```rust
/// use redis::search::SugGetOptions;
///
/// let options = SugGetOptions::new().fuzzy().with_scores().max(10);
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct SugGetOptions {
    fuzzy: bool,
    with_scores: bool,
    with_payloads: bool,
    max: Option<u64>,
}

impl SugGetOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Also return the suggestions that differ from the prefix by one character.
    pub fn fuzzy(mut self) -> Self {
        self.fuzzy = true;
        self
    }

    /// Return the score of each suggestion after the suggestion.
    pub fn with_scores(mut self) -> Self {
        self.with_scores = true;
        self
    }

    /// Return the payload of each suggestion after the suggestion and its score. A
    /// suggestion with no payload has a nil in that place.
    pub fn with_payloads(mut self) -> Self {
        self.with_payloads = true;
        self
    }

    /// Set the largest number of suggestions to return.
    pub fn max(mut self, max: u64) -> Self {
        self.max = Some(max);
        self
    }
}

impl ToRedisArgs for SugGetOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if self.fuzzy {
            out.write_arg(b"FUZZY");
        }
        if self.with_scores {
            out.write_arg(b"WITHSCORES");
        }
        if self.with_payloads {
            out.write_arg(b"WITHPAYLOADS");
        }
        if let Some(max) = self.max {
            out.write_arg(b"MAX");
            max.write_redis_args(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::test_support::parse_fixture;
    use crate::{FromRedisValue, Value};

    #[test]
    fn test_without_options_no_arguments_are_written() {
        assert!(SugAddOptions::new().to_redis_args().is_empty());
        assert!(SugGetOptions::new().to_redis_args().is_empty());
    }

    #[test]
    fn test_sugadd_options() {
        assert_eq!(
            SugAddOptions::new()
                .payload("product:1")
                .increment()
                .to_redis_args(),
            vec![b"INCR".to_vec(), b"PAYLOAD".to_vec(), b"product:1".to_vec()]
        );
    }

    #[test]
    fn test_binary_payload_is_written_unchanged() {
        let payload: &[u8] = &[0x00, 0xff, b'\r', b'\n'];
        let args = SugAddOptions::new().payload(payload).to_redis_args();
        assert_eq!(args[1], payload);
    }

    #[test]
    fn test_sugget_options() {
        assert_eq!(
            SugGetOptions::new()
                .max(5)
                .with_payloads()
                .with_scores()
                .fuzzy()
                .to_redis_args(),
            vec![
                b"FUZZY".to_vec(),
                b"WITHSCORES".to_vec(),
                b"WITHPAYLOADS".to_vec(),
                b"MAX".to_vec(),
                b"5".to_vec()
            ]
        );
    }

    // The fixtures hold the reply to FT.SUGGET with WITHSCORES and WITHPAYLOADS: a flat
    // list of suggestion, score and payload, where RESP2 sends the score as a string and
    // RESP3 as a double.
    const RESP2_REPLY: &str = "*6\n$13\nrunning shoes\n$18\n1.1094003915786743\n$-1\n\
                               $10\nrain boots\n$18\n0.3162277638912201\n$2\npb";
    const RESP3_REPLY: &str = "*6\n$13\nrunning shoes\n,1.1094003915786743\n_\n\
                               $10\nrain boots\n,0.3162277638912201\n$2\npb";

    #[test]
    fn test_reply_with_scores_and_payloads_parses_into_tuples() {
        for reply in [RESP2_REPLY, RESP3_REPLY] {
            let suggestions =
                Vec::<(String, f64, Option<String>)>::from_redis_value(parse_fixture(reply))
                    .unwrap();
            assert_eq!(
                suggestions,
                [
                    ("running shoes".to_owned(), 1.1094003915786743, None),
                    (
                        "rain boots".to_owned(),
                        0.3162277638912201,
                        Some("pb".to_owned())
                    ),
                ]
            );
        }
    }

    #[test]
    fn test_empty_reply_parses_into_an_empty_list() {
        let suggestions = Vec::<(String, f64)>::from_redis_value(Value::Array(vec![])).unwrap();
        assert!(suggestions.is_empty());
    }
}
