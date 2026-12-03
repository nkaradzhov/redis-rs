//! Defines the reply of the FT.SEARCH command.

use crate::errors::ParsingError;
use crate::search::common::Entries;
use crate::types::{FromRedisValue, Value, from_redis_value};
use std::collections::HashMap;

/// The reply to `FT.SEARCH`.
///
/// The type parameter `R` is the layout of each row. The options sent with the query decide
/// the layout, so pick the row type that matches them:
///
/// | Options | Row type |
/// |---------|----------|
/// | neither | [`SearchDocument`] |
/// | [`with_scores`](crate::search::SearchOptions::with_scores) | [`ScoredSearchDocument`] |
/// | [`no_content`](crate::search::SearchOptions::no_content) | [`SearchDocumentId`] |
/// | both | [`ScoredSearchDocumentId`] |
///
/// Parsing fails when the rows do not have the layout of `R`.
///
/// # Example
///
/// ```rust,no_run
/// use redis::{Commands, search::{ScoredSearchDocument, SearchOptions, SearchReply}};
///
/// # fn example() -> redis::RedisResult<()> {
/// # let client = redis::Client::open("redis://127.0.0.1/")?;
/// # let mut con = client.get_connection()?;
/// let reply: SearchReply = con.ft_search("products", "shoes", &SearchOptions::new())?;
/// for document in &reply.results {
///     println!("{} has {} fields", document.id, document.fields.len());
/// }
///
/// let options = SearchOptions::new().with_scores();
/// let scored: SearchReply<ScoredSearchDocument> = con.ft_search("products", "shoes", &options)?;
/// for document in &scored.results {
///     println!("{} scored {}", document.id, document.score);
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SearchReply<R = SearchDocument> {
    /// The number of documents that match the query. It can be larger than the number of rows
    /// in `results`.
    pub total_results: u64,
    /// One row for each returned document.
    pub results: Vec<R>,
    /// The warnings that the server attached to the reply.
    pub warnings: Vec<String>,
    /// The entries that have no field of their own.
    pub other: HashMap<String, Value>,
}

/// A row of a [`SearchReply`].
///
/// This trait is sealed: the row types of this module are its only implementations.
pub trait SearchRow: sealed::RowLayout {}

mod sealed {
    use super::{HashMap, Value};

    /// The parts that the server sends for one row. A part that the row type does not read
    /// keeps its default value.
    #[derive(Default)]
    pub struct RowParts {
        pub id: String,
        pub score: f64,
        pub fields: HashMap<String, Value>,
    }

    pub trait RowLayout: Sized {
        const HAS_SCORE: bool;
        const HAS_FIELDS: bool;

        fn from_parts(parts: RowParts) -> Self;
    }
}

use sealed::{RowLayout, RowParts};

/// A document with its fields. The row type of a query with neither
/// [`with_scores`](crate::search::SearchOptions::with_scores) nor
/// [`no_content`](crate::search::SearchOptions::no_content).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SearchDocument {
    /// The key of the document.
    pub id: String,
    /// The returned fields of the document, by name.
    pub fields: HashMap<String, Value>,
}

/// A document with its score and its fields. The row type of a query with
/// [`with_scores`](crate::search::SearchOptions::with_scores).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ScoredSearchDocument {
    /// The key of the document.
    pub id: String,
    /// The relevance score of the document.
    pub score: f64,
    /// The returned fields of the document, by name.
    pub fields: HashMap<String, Value>,
}

/// The key of a document. The row type of a query with
/// [`no_content`](crate::search::SearchOptions::no_content).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SearchDocumentId {
    /// The key of the document.
    pub id: String,
}

/// The key of a document with its score. The row type of a query with both
/// [`no_content`](crate::search::SearchOptions::no_content) and
/// [`with_scores`](crate::search::SearchOptions::with_scores).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ScoredSearchDocumentId {
    /// The key of the document.
    pub id: String,
    /// The relevance score of the document.
    pub score: f64,
}

impl RowLayout for SearchDocument {
    const HAS_SCORE: bool = false;
    const HAS_FIELDS: bool = true;

    fn from_parts(parts: RowParts) -> Self {
        Self {
            id: parts.id,
            fields: parts.fields,
        }
    }
}

impl RowLayout for ScoredSearchDocument {
    const HAS_SCORE: bool = true;
    const HAS_FIELDS: bool = true;

    fn from_parts(parts: RowParts) -> Self {
        Self {
            id: parts.id,
            score: parts.score,
            fields: parts.fields,
        }
    }
}

impl RowLayout for SearchDocumentId {
    const HAS_SCORE: bool = false;
    const HAS_FIELDS: bool = false;

    fn from_parts(parts: RowParts) -> Self {
        Self { id: parts.id }
    }
}

impl RowLayout for ScoredSearchDocumentId {
    const HAS_SCORE: bool = true;
    const HAS_FIELDS: bool = false;

    fn from_parts(parts: RowParts) -> Self {
        Self {
            id: parts.id,
            score: parts.score,
        }
    }
}

impl SearchRow for SearchDocument {}
impl SearchRow for ScoredSearchDocument {}
impl SearchRow for SearchDocumentId {}
impl SearchRow for ScoredSearchDocumentId {}

const ROW: &str = "FT.SEARCH result";

/// Reads one row from a flat reply, where a row is a run of elements with no marker between
/// rows. The row type alone says how many elements the run has.
fn row_from_elements<R: RowLayout>(
    elements: &mut std::vec::IntoIter<Value>,
) -> Result<R, ParsingError> {
    fn next<T: FromRedisValue>(
        elements: &mut std::vec::IntoIter<Value>,
        name: &str,
    ) -> Result<T, ParsingError> {
        let element = elements
            .next()
            .ok_or_else(|| ParsingError::from(format!("{ROW} has no `{name}` element")))?;
        from_redis_value(element)
            .map_err(|err| ParsingError::from(format!("{ROW} `{name}`: {}", err.description)))
    }

    let mut parts = RowParts {
        id: next(elements, "id")?,
        ..Default::default()
    };
    if R::HAS_SCORE {
        parts.score = next(elements, "score")?;
    }
    if R::HAS_FIELDS {
        parts.fields = next(elements, "fields")?;
    }
    Ok(R::from_parts(parts))
}

fn row_from_map<R: RowLayout>(row: Value) -> Result<R, ParsingError> {
    // A map row names its parts, so a row with a part that the row type does not read could be
    // parsed. It is rejected, because the same mismatch fails for a flat reply.
    fn part<T: FromRedisValue + Default>(
        entries: &mut Entries,
        name: &str,
        expected: bool,
    ) -> Result<T, ParsingError> {
        match entries.optional(name)? {
            Some(value) if expected => Ok(value),
            None if !expected => Ok(T::default()),
            Some(_) => Err(ParsingError::from(format!(
                "{ROW} has a `{name}` entry, which the row type does not read"
            ))),
            None => Err(ParsingError::from(format!("{ROW} has no `{name}` entry"))),
        }
    }

    let mut entries = Entries::new(ROW, row)?;
    Ok(R::from_parts(RowParts {
        id: entries.required("id")?,
        score: part(&mut entries, "score", R::HAS_SCORE)?,
        fields: part(&mut entries, "extra_attributes", R::HAS_FIELDS)?,
    }))
}

impl<R: SearchRow> FromRedisValue for SearchReply<R> {
    fn from_redis_value(v: Value) -> Result<Self, ParsingError> {
        match v {
            Value::Array(elements) => {
                let mut elements = elements.into_iter();
                let total_results: u64 = elements
                    .next()
                    .ok_or_else(|| ParsingError::from("FT.SEARCH reply is empty".to_string()))
                    .and_then(from_redis_value)?;
                let mut results = Vec::new();
                while elements.len() > 0 {
                    results.push(row_from_elements(&mut elements)?);
                }
                // A row type that reads too few elements for each row can still parse every
                // element, for example IDs and scores read as IDs only. It then finds more rows
                // than the server counted.
                if results.len() as u64 > total_results {
                    return Err(ParsingError::from(format!(
                        "FT.SEARCH reply has {} results of this row type, but its total is {total_results}",
                        results.len()
                    )));
                }
                Ok(Self {
                    total_results,
                    results,
                    warnings: Vec::new(),
                    other: HashMap::new(),
                })
            }
            map @ Value::Map(_) => {
                let mut entries = Entries::new("FT.SEARCH reply", map)?;
                let rows: Vec<Value> = entries.required("results")?;
                Ok(Self {
                    total_results: entries.required("total_results")?,
                    results: rows
                        .into_iter()
                        .map(row_from_map)
                        .collect::<Result<_, _>>()?,
                    warnings: entries.optional("warning")?.unwrap_or_default(),
                    other: entries.into_other(),
                })
            }
            _ => Err(ParsingError::from(
                "FT.SEARCH reply is not an array or a map".to_string(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::test_support::parse_fixture;

    const DEFAULT: [&str; 2] = [
        include_str!("fixtures/redis_resp2_default.txt"),
        include_str!("fixtures/redis_resp3_default.txt"),
    ];
    const WITH_SCORES: [&str; 2] = [
        include_str!("fixtures/redis_resp2_with_scores.txt"),
        include_str!("fixtures/redis_resp3_with_scores.txt"),
    ];
    const NO_CONTENT: [&str; 2] = [
        include_str!("fixtures/redis_resp2_no_content.txt"),
        include_str!("fixtures/redis_resp3_no_content.txt"),
    ];
    const NO_CONTENT_WITH_SCORES: [&str; 2] = [
        include_str!("fixtures/redis_resp2_no_content_with_scores.txt"),
        include_str!("fixtures/redis_resp3_no_content_with_scores.txt"),
    ];

    fn parse<R: SearchRow>(fixture: &str) -> Result<SearchReply<R>, ParsingError> {
        SearchReply::from_redis_value(parse_fixture(fixture))
    }

    /// Parses the RESP2 and the RESP3 fixture of one layout, and checks that they hold the same
    /// values.
    fn parse_both<R: SearchRow + PartialEq + std::fmt::Debug>(
        fixtures: [&str; 2],
    ) -> SearchReply<R> {
        let resp2 = parse::<R>(fixtures[0]).unwrap();
        let mut resp3 = parse::<R>(fixtures[1]).unwrap();
        assert!(resp2.other.is_empty());
        assert_eq!(
            resp3.other.remove("format"),
            Some(Value::SimpleString("STRING".to_string()))
        );
        assert_eq!(resp3.other.remove("attributes"), Some(Value::Array(vec![])));
        assert_eq!(resp2, resp3);
        resp2
    }

    fn text(value: &str) -> Value {
        Value::BulkString(value.as_bytes().to_vec())
    }

    fn fields(title: &str, category: &str, price: &str) -> HashMap<String, Value> {
        HashMap::from([
            ("title".to_string(), text(title)),
            ("category".to_string(), text(category)),
            ("price".to_string(), text(price)),
        ])
    }

    #[test]
    fn test_default_reply() {
        let reply = parse_both::<SearchDocument>(DEFAULT);
        assert_eq!(reply.total_results, 3);
        assert!(reply.warnings.is_empty());
        assert_eq!(
            reply.results,
            vec![
                SearchDocument {
                    id: "product:1".to_string(),
                    fields: fields("running shoes", "shoes", "80"),
                },
                SearchDocument {
                    id: "product:2".to_string(),
                    fields: fields("leather boots", "shoes", "120"),
                },
                SearchDocument {
                    id: "product:3".to_string(),
                    fields: fields("wool hat", "hats", "25"),
                },
            ]
        );
    }

    #[test]
    fn test_reply_with_scores() {
        let reply = parse_both::<ScoredSearchDocument>(WITH_SCORES);
        assert_eq!(reply.total_results, 3);
        assert_eq!(
            reply.results[0],
            ScoredSearchDocument {
                id: "product:1".to_string(),
                score: 1.0,
                fields: fields("running shoes", "shoes", "80"),
            }
        );
        assert_eq!(reply.results.len(), 3);
    }

    #[test]
    fn test_reply_with_no_content() {
        let reply = parse_both::<SearchDocumentId>(NO_CONTENT);
        assert_eq!(reply.total_results, 3);
        let ids: Vec<_> = reply.results.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, vec!["product:1", "product:2", "product:3"]);
    }

    #[test]
    fn test_reply_with_no_content_and_scores() {
        let reply = parse_both::<ScoredSearchDocumentId>(NO_CONTENT_WITH_SCORES);
        assert_eq!(reply.total_results, 3);
        assert_eq!(
            reply.results[2],
            ScoredSearchDocumentId {
                id: "product:3".to_string(),
                score: 1.0,
            }
        );
        assert_eq!(reply.results.len(), 3);
    }

    #[test]
    fn test_reply_parsed_as_another_row_type_is_an_error() {
        for fixture in DEFAULT {
            parse::<ScoredSearchDocument>(fixture).unwrap_err();
            parse::<SearchDocumentId>(fixture).unwrap_err();
            parse::<ScoredSearchDocumentId>(fixture).unwrap_err();
        }
        for fixture in WITH_SCORES {
            parse::<SearchDocument>(fixture).unwrap_err();
            parse::<SearchDocumentId>(fixture).unwrap_err();
            parse::<ScoredSearchDocumentId>(fixture).unwrap_err();
        }
        for fixture in NO_CONTENT {
            parse::<SearchDocument>(fixture).unwrap_err();
            parse::<ScoredSearchDocument>(fixture).unwrap_err();
            parse::<ScoredSearchDocumentId>(fixture).unwrap_err();
        }
        for fixture in NO_CONTENT_WITH_SCORES {
            parse::<SearchDocument>(fixture).unwrap_err();
            parse::<ScoredSearchDocument>(fixture).unwrap_err();
            parse::<SearchDocumentId>(fixture).unwrap_err();
        }
    }

    #[test]
    fn test_flat_reply_on_a_resp3_connection() {
        let reply = parse::<SearchDocument>(include_str!("fixtures/valkey_default.txt")).unwrap();
        assert_eq!(reply.total_results, 3);
        assert_eq!(
            reply.results[0],
            SearchDocument {
                id: "product:3".to_string(),
                fields: fields("wool hat", "hats", "25"),
            }
        );
        assert_eq!(reply.results.len(), 3);
    }

    #[test]
    fn test_reply_with_only_a_total() {
        let reply =
            SearchReply::<SearchDocument>::from_redis_value(Value::Array(vec![Value::Int(7)]))
                .unwrap();
        assert_eq!(reply.total_results, 7);
        assert!(reply.results.is_empty());
    }

    #[test]
    fn test_map_reply_keeps_its_warnings() {
        let reply = SearchReply::<SearchDocument>::from_redis_value(Value::Map(vec![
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
    fn test_reply_that_ends_inside_a_row_is_an_error() {
        let error = SearchReply::<SearchDocument>::from_redis_value(Value::Array(vec![
            Value::Int(1),
            text("product:1"),
        ]))
        .unwrap_err();
        assert_eq!(
            error.description,
            "FT.SEARCH result has no `fields` element"
        );
    }

    #[test]
    fn test_reply_that_is_not_an_array_or_a_map_is_an_error() {
        let error = SearchReply::<SearchDocument>::from_redis_value(Value::Int(1)).unwrap_err();
        assert_eq!(
            error.description,
            "FT.SEARCH reply is not an array or a map"
        );
        SearchReply::<SearchDocument>::from_redis_value(Value::Array(vec![])).unwrap_err();
    }
}
