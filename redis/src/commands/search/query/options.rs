//! Defines the [optional arguments](https://redis.io/docs/latest/commands/ft.search/#optional-arguments)
//! of the FT.SEARCH command.

use crate::search::common::QueryParams;
use crate::search::{SearchLanguage, SortOrder};
use crate::{RedisWrite, ToRedisArgs, ToSingleRedisArg};

/// [Optional arguments](https://redis.io/docs/latest/commands/ft.search/#optional-arguments) for the FT.SEARCH command.
///
/// [`no_content`](Self::no_content) and [`with_scores`](Self::with_scores) change the layout of
/// the rows in the reply. Read the reply with the matching row type, as
/// [`SearchReply`](crate::search::SearchReply) describes.
///
/// # Example
///
/// ```rust
/// use redis::search::{SearchOptions, SortOrder};
///
/// let options = SearchOptions::new()
///     .return_fields(&["title", "price"])
///     .sort_by("price", SortOrder::Ascending)
///     .limit(0, 10);
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct SearchOptions {
    no_content: bool,
    verbatim: bool,
    with_scores: bool,
    in_keys: Vec<Vec<u8>>,
    in_fields: Vec<Vec<u8>>,
    return_args: Vec<Vec<u8>>,
    slop: Option<u64>,
    timeout: Option<u64>,
    in_order: bool,
    language: Option<SearchLanguage>,
    scorer: Option<String>,
    sort_by: Option<(String, SortOrder)>,
    limit: Option<(u64, u64)>,
    params: QueryParams,
    dialect: Option<u32>,
}

impl SearchOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return only the document IDs, without the document fields.
    ///
    /// The reply rows change to [`SearchDocumentId`](crate::search::SearchDocumentId), or to
    /// [`ScoredSearchDocumentId`](crate::search::ScoredSearchDocumentId) with
    /// [`with_scores`](Self::with_scores).
    pub fn no_content(mut self) -> Self {
        self.no_content = true;
        self
    }

    /// Search for the query terms as written, without stemming.
    pub fn verbatim(mut self) -> Self {
        self.verbatim = true;
        self
    }

    /// Return the relevance score of each document.
    ///
    /// The reply rows change to [`ScoredSearchDocument`](crate::search::ScoredSearchDocument), or
    /// to [`ScoredSearchDocumentId`](crate::search::ScoredSearchDocumentId) with
    /// [`no_content`](Self::no_content).
    pub fn with_scores(mut self) -> Self {
        self.with_scores = true;
        self
    }

    /// Limit the results to the given keys. Each call adds to the keys of earlier calls.
    pub fn in_keys<K: ToRedisArgs>(mut self, keys: K) -> Self {
        keys.write_redis_args(&mut self.in_keys);
        self
    }

    /// Search only in the given text attributes. Each call adds to the attributes of earlier
    /// calls.
    pub fn in_fields<F: ToRedisArgs>(mut self, fields: F) -> Self {
        fields.write_redis_args(&mut self.in_fields);
        self
    }

    /// Return only the given attributes of each document. Each call adds to the attributes of
    /// earlier calls and of [`return_field_as`](Self::return_field_as).
    pub fn return_fields<F: ToRedisArgs>(mut self, fields: F) -> Self {
        fields.write_redis_args(&mut self.return_args);
        self
    }

    /// Return the attribute `field` of each document under the name `alias`. Each call adds to
    /// the attributes of earlier calls and of [`return_fields`](Self::return_fields).
    pub fn return_field_as<F: ToSingleRedisArg, A: ToSingleRedisArg>(
        mut self,
        field: F,
        alias: A,
    ) -> Self {
        field.write_redis_args(&mut self.return_args);
        self.return_args.push(b"AS".to_vec());
        alias.write_redis_args(&mut self.return_args);
        self
    }

    /// Set the number of other terms that may come between the terms of a phrase.
    pub fn slop(mut self, slop: u64) -> Self {
        self.slop = Some(slop);
        self
    }

    /// Set the time limit of the query, in milliseconds.
    pub fn timeout(mut self, milliseconds: u64) -> Self {
        self.timeout = Some(milliseconds);
        self
    }

    /// Match the query terms only in the order the query gives them.
    pub fn in_order(mut self) -> Self {
        self.in_order = true;
        self
    }

    /// Set the language that stems the query terms.
    pub fn language(mut self, language: SearchLanguage) -> Self {
        self.language = Some(language);
        self
    }

    /// Set the scoring function, by name.
    pub fn scorer<S: Into<String>>(mut self, scorer: S) -> Self {
        self.scorer = Some(scorer.into());
        self
    }

    /// Sort the results by the value of `field`.
    pub fn sort_by<S: Into<String>>(mut self, field: S, order: SortOrder) -> Self {
        self.sort_by = Some((field.into(), order));
        self
    }

    /// Return `count` results, starting at the result with the index `offset`.
    pub fn limit(mut self, offset: u64, count: u64) -> Self {
        self.limit = Some((offset, count));
        self
    }

    /// Set the value of a parameter, which the query refers to as `$name`. Each call adds one
    /// parameter.
    ///
    /// A vector for a vector query is passed this way, as its bytes.
    pub fn param<N: ToSingleRedisArg, V: ToSingleRedisArg>(mut self, name: N, value: V) -> Self {
        self.params.push(name, value);
        self
    }

    /// Set the dialect version that parses the query.
    pub fn dialect(mut self, dialect: u32) -> Self {
        self.dialect = Some(dialect);
        self
    }
}

fn write_counted<W: ?Sized + RedisWrite>(out: &mut W, keyword: &[u8], args: &[Vec<u8>]) {
    if args.is_empty() {
        return;
    }
    out.write_arg(keyword);
    args.len().write_redis_args(out);
    for arg in args {
        out.write_arg(arg);
    }
}

impl ToRedisArgs for SearchOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if self.no_content {
            out.write_arg(b"NOCONTENT");
        }

        if self.verbatim {
            out.write_arg(b"VERBATIM");
        }

        if self.with_scores {
            out.write_arg(b"WITHSCORES");
        }

        write_counted(out, b"INKEYS", &self.in_keys);
        write_counted(out, b"INFIELDS", &self.in_fields);
        write_counted(out, b"RETURN", &self.return_args);

        if let Some(slop) = self.slop {
            out.write_arg(b"SLOP");
            slop.write_redis_args(out);
        }

        if let Some(timeout) = self.timeout {
            out.write_arg(b"TIMEOUT");
            timeout.write_redis_args(out);
        }

        if self.in_order {
            out.write_arg(b"INORDER");
        }

        if let Some(ref language) = self.language {
            out.write_arg(b"LANGUAGE");
            language.write_redis_args(out);
        }

        if let Some(ref scorer) = self.scorer {
            out.write_arg(b"SCORER");
            scorer.write_redis_args(out);
        }

        if let Some((ref field, order)) = self.sort_by {
            out.write_arg(b"SORTBY");
            field.write_redis_args(out);
            order.write_redis_args(out);
        }

        if let Some((offset, count)) = self.limit {
            out.write_arg(b"LIMIT");
            offset.write_redis_args(out);
            count.write_redis_args(out);
        }

        self.params.write_redis_args(out);

        if let Some(dialect) = self.dialect {
            out.write_arg(b"DIALECT");
            dialect.write_redis_args(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(SearchOptions::new().to_redis_args().len(), 0);
    }

    #[test]
    fn test_option_no_content() {
        assert_args!(SearchOptions::new().no_content(), "NOCONTENT");
    }

    #[test]
    fn test_option_verbatim() {
        assert_args!(SearchOptions::new().verbatim(), "VERBATIM");
    }

    #[test]
    fn test_option_with_scores() {
        assert_args!(SearchOptions::new().with_scores(), "WITHSCORES");
    }

    #[test]
    fn test_option_in_keys() {
        assert_args!(
            SearchOptions::new()
                .in_keys(&["doc:1", "doc:2"])
                .in_keys("doc:3"),
            "INKEYS",
            "3",
            "doc:1",
            "doc:2",
            "doc:3"
        );
    }

    #[test]
    fn test_option_in_fields() {
        assert_args!(
            SearchOptions::new().in_fields(&["title", "body"]),
            "INFIELDS",
            "2",
            "title",
            "body"
        );
    }

    #[test]
    fn test_option_return_fields() {
        assert_args!(
            SearchOptions::new().return_fields(&["title", "price"]),
            "RETURN",
            "2",
            "title",
            "price"
        );
    }

    #[test]
    fn test_option_return_field_as_counts_the_alias_arguments() {
        assert_args!(
            SearchOptions::new()
                .return_fields("title")
                .return_field_as("$.price", "price"),
            "RETURN",
            "4",
            "title",
            "$.price",
            "AS",
            "price"
        );
    }

    #[test]
    fn test_option_slop() {
        assert_args!(SearchOptions::new().slop(2), "SLOP", "2");
    }

    #[test]
    fn test_option_timeout() {
        assert_args!(SearchOptions::new().timeout(500), "TIMEOUT", "500");
    }

    #[test]
    fn test_option_in_order() {
        assert_args!(SearchOptions::new().in_order(), "INORDER");
    }

    #[test]
    fn test_option_language() {
        assert_args!(
            SearchOptions::new().language(SearchLanguage::German),
            "LANGUAGE",
            "GERMAN"
        );
    }

    #[test]
    fn test_option_scorer() {
        assert_args!(SearchOptions::new().scorer("BM25"), "SCORER", "BM25");
    }

    #[test]
    fn test_option_sort_by() {
        assert_args!(
            SearchOptions::new().sort_by("price", SortOrder::Descending),
            "SORTBY",
            "price",
            "DESC"
        );
    }

    #[test]
    fn test_option_limit() {
        assert_args!(SearchOptions::new().limit(10, 5), "LIMIT", "10", "5");
    }

    #[test]
    fn test_option_param() {
        assert_args!(
            SearchOptions::new().param("min", 10).param("max", 20),
            "PARAMS",
            "4",
            "min",
            "10",
            "max",
            "20"
        );
    }

    #[test]
    fn test_option_dialect() {
        assert_args!(SearchOptions::new().dialect(2), "DIALECT", "2");
    }

    /// Pins the order in which the options are written.
    #[test]
    fn test_all_options_are_written_in_order() {
        assert_args!(
            SearchOptions::new()
                .dialect(2)
                .param("min", 10)
                .limit(0, 5)
                .sort_by("price", SortOrder::Ascending)
                .scorer("BM25")
                .language(SearchLanguage::English)
                .in_order()
                .timeout(500)
                .slop(1)
                .return_fields("title")
                .in_fields("title")
                .in_keys("doc:1")
                .with_scores()
                .verbatim()
                .no_content(),
            "NOCONTENT",
            "VERBATIM",
            "WITHSCORES",
            "INKEYS",
            "1",
            "doc:1",
            "INFIELDS",
            "1",
            "title",
            "RETURN",
            "1",
            "title",
            "SLOP",
            "1",
            "TIMEOUT",
            "500",
            "INORDER",
            "LANGUAGE",
            "ENGLISH",
            "SCORER",
            "BM25",
            "SORTBY",
            "price",
            "ASC",
            "LIMIT",
            "0",
            "5",
            "PARAMS",
            "2",
            "min",
            "10",
            "DIALECT",
            "2"
        );
    }
}
