//! Defines the optional arguments and the reply of the FT.SPELLCHECK command.

use crate::errors::ParsingError;
use crate::types::{FromRedisValue, Value, from_redis_value};
use crate::{RedisWrite, ToRedisArgs, ToSingleRedisArg};

/// [Optional arguments](https://redis.io/docs/latest/commands/ft.spellcheck/#optional-arguments) for the FT.SPELLCHECK command.
///
/// # Example
///
/// ```rust
/// use redis::search::SpellCheckOptions;
///
/// let options = SpellCheckOptions::new()
///     .distance(2)
///     .include_terms("brands")
///     .exclude_terms("blocked_words");
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct SpellCheckOptions {
    distance: Option<u32>,
    terms: Vec<Vec<u8>>,
    dialect: Option<u32>,
}

impl SpellCheckOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the largest edit distance between a query term and a suggestion.
    pub fn distance(mut self, distance: u32) -> Self {
        self.distance = Some(distance);
        self
    }

    /// Also suggest the terms of the given dictionary. Each call adds one dictionary.
    pub fn include_terms<D: ToSingleRedisArg>(mut self, dictionary: D) -> Self {
        self.push_terms(b"INCLUDE", dictionary);
        self
    }

    /// Do not suggest the terms of the given dictionary. Each call adds one dictionary.
    pub fn exclude_terms<D: ToSingleRedisArg>(mut self, dictionary: D) -> Self {
        self.push_terms(b"EXCLUDE", dictionary);
        self
    }

    /// Set the dialect version that parses the query.
    pub fn dialect(mut self, dialect: u32) -> Self {
        self.dialect = Some(dialect);
        self
    }

    fn push_terms<D: ToSingleRedisArg>(&mut self, mode: &[u8], dictionary: D) {
        self.terms.push(b"TERMS".to_vec());
        self.terms.push(mode.to_vec());
        dictionary.write_redis_args(&mut self.terms);
    }
}

impl ToRedisArgs for SpellCheckOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if let Some(distance) = self.distance {
            out.write_arg(b"DISTANCE");
            distance.write_redis_args(out);
        }
        for arg in &self.terms {
            out.write_arg(arg);
        }
        if let Some(dialect) = self.dialect {
            out.write_arg(b"DIALECT");
            dialect.write_redis_args(out);
        }
    }
}

/// The reply to `FT.SPELLCHECK`.
///
/// # Example
///
/// ```rust,no_run
/// use redis::{Commands, search::{SpellCheckOptions, SpellCheckReply}};
///
/// # fn example() -> redis::RedisResult<()> {
/// # let client = redis::Client::open("redis://127.0.0.1/")?;
/// # let mut con = client.get_connection()?;
/// let reply: SpellCheckReply =
///     con.ft_spellcheck("products", "runing shoos", &SpellCheckOptions::new())?;
/// for term in &reply.terms {
///     match term.suggestions.first() {
///         Some(best) => println!("{}: did you mean {}?", term.term, best.suggestion),
///         None => println!("{}: no suggestion", term.term),
///     }
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SpellCheckReply {
    /// One entry for each misspelled term of the query, in the order of the server's reply.
    pub terms: Vec<SpellCheckTerm>,
}

/// One misspelled term of the query, and the suggestions for it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SpellCheckTerm {
    /// The term as the query wrote it.
    pub term: String,
    /// The suggestions for the term, in the order of the server's reply. Empty when the
    /// server found none.
    pub suggestions: Vec<SpellCheckSuggestion>,
}

/// One suggestion for a misspelled term.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SpellCheckSuggestion {
    /// The suggested term.
    pub suggestion: String,
    /// The share of the indexed documents that hold the suggested term. It is 0 for a term
    /// that comes only from a dictionary.
    pub score: f64,
}

fn layout_error() -> ParsingError {
    ParsingError::from("FT.SPELLCHECK reply does not have the expected layout")
}

impl FromRedisValue for SpellCheckSuggestion {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let (suggestion, score) = match v {
            Value::Array(parts) => {
                let [score, suggestion] =
                    <[Value; 2]>::try_from(parts).map_err(|_| layout_error())?;
                (suggestion, score)
            }
            Value::Map(entries) => {
                let [(suggestion, score)] =
                    <[(Value, Value); 1]>::try_from(entries).map_err(|_| layout_error())?;
                (suggestion, score)
            }
            _ => return Err(layout_error()),
        };
        Ok(Self {
            suggestion: from_redis_value(suggestion)?,
            score: from_redis_value(score)?,
        })
    }
}

impl FromRedisValue for SpellCheckReply {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        let terms: Vec<(Value, Value)> = match v {
            Value::Array(terms) => terms
                .into_iter()
                .map(|term| {
                    let [_marker, term, suggestions] =
                        from_redis_value::<[Value; 3]>(term).map_err(|_| layout_error())?;
                    Ok((term, suggestions))
                })
                .collect::<Result<_, ParsingError>>()?,
            Value::Map(entries) => {
                let [(_name, Value::Map(terms))] =
                    <[(Value, Value); 1]>::try_from(entries).map_err(|_| layout_error())?
                else {
                    return Err(layout_error());
                };
                terms
            }
            _ => return Err(layout_error()),
        };
        let terms = terms
            .into_iter()
            .map(|(term, suggestions)| {
                Ok(SpellCheckTerm {
                    term: from_redis_value(term)?,
                    suggestions: from_redis_value(suggestions)?,
                })
            })
            .collect::<Result<_, ParsingError>>()?;
        Ok(Self { terms })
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

    #[test]
    fn test_without_options_no_arguments_are_written() {
        assert!(SpellCheckOptions::new().to_redis_args().is_empty());
    }

    #[test]
    fn test_options() {
        assert_args!(
            SpellCheckOptions::new()
                .dialect(2)
                .exclude_terms("blocked")
                .include_terms("brands")
                .include_terms("names")
                .distance(3),
            "DISTANCE",
            "3",
            "TERMS",
            "EXCLUDE",
            "blocked",
            "TERMS",
            "INCLUDE",
            "brands",
            "TERMS",
            "INCLUDE",
            "names",
            "DIALECT",
            "2"
        );
    }

    #[test]
    fn test_resp2_and_resp3_replies_parse_to_the_same_terms() {
        let replies = [
            include_str!("fixtures/redis_resp2.txt"),
            include_str!("fixtures/redis_resp3.txt"),
        ]
        .map(|fixture| SpellCheckReply::from_redis_value(parse_fixture(fixture)).unwrap());

        let suggestion = |suggestion: &str, score| SpellCheckSuggestion {
            suggestion: suggestion.to_owned(),
            score,
        };
        let term = |term: &str, suggestions| SpellCheckTerm {
            term: term.to_owned(),
            suggestions,
        };
        let expected = vec![
            term(
                "shoos",
                vec![
                    suggestion("shoes", 0.3333333333333333),
                    suggestion("shoez", 0.0),
                ],
            ),
            term("bots", vec![suggestion("boots", 0.3333333333333333)]),
            term("zzzzzz", vec![]),
        ];
        for reply in replies {
            assert_eq!(reply.terms, expected);
        }
    }

    #[test]
    fn test_reply_with_another_layout_is_an_error() {
        let replies = [
            Value::Okay,
            Value::Array(vec![Value::Int(1)]),
            Value::Array(vec![Value::Array(vec![
                Value::SimpleString("TERM".into()),
                Value::SimpleString("shoos".into()),
            ])]),
            Value::Map(vec![(
                Value::SimpleString("results".into()),
                Value::Array(vec![]),
            )]),
        ];
        for reply in replies {
            let error = SpellCheckReply::from_redis_value(reply).unwrap_err();
            assert_eq!(
                error.description,
                "FT.SPELLCHECK reply does not have the expected layout"
            );
        }
    }
}
