//! Defines the arguments of the FT.HYBRID command.

use crate::search::aggregate::{AggregateGroupBy, AggregateSortBy, Step, write_counted};
use crate::search::common::QueryParams;
use crate::{RedisWrite, ToRedisArgs, ToSingleRedisArg};

fn write_yield_score_as<W: ?Sized + RedisWrite>(out: &mut W, name: &Option<String>) {
    if let Some(name) = name {
        out.write_arg(b"YIELD_SCORE_AS");
        name.write_redis_args(out);
    }
}

/// The text search of a hybrid query.
///
/// # Example
///
/// ```rust
/// use redis::search::HybridSearch;
///
/// let search = HybridSearch::new("running shoes").scorer("BM25").yield_score_as("text_score");
/// ```
#[must_use = "The search has no effect unless passed to a command"]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct HybridSearch {
    query: Vec<u8>,
    scorer: Option<String>,
    yield_score_as: Option<String>,
}

impl HybridSearch {
    /// Create a text search for `query`, which is written in the query language of FT.SEARCH.
    pub fn new<Q: ToSingleRedisArg>(query: Q) -> Self {
        Self {
            query: query.to_redis_args().concat(),
            scorer: None,
            yield_score_as: None,
        }
    }

    /// Set the function that scores the documents of the text search.
    pub fn scorer<S: Into<String>>(mut self, scorer: S) -> Self {
        self.scorer = Some(scorer.into());
        self
    }

    /// Return the score of the text search in each row, in a value with the given name.
    pub fn yield_score_as<N: Into<String>>(mut self, name: N) -> Self {
        self.yield_score_as = Some(name.into());
        self
    }
}

impl ToRedisArgs for HybridSearch {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        out.write_arg(b"SEARCH");
        out.write_arg(&self.query);
        if let Some(scorer) = &self.scorer {
            out.write_arg(b"SCORER");
            scorer.write_redis_args(out);
        }
        write_yield_score_as(out, &self.yield_score_as);
    }
}

/// A keyword and the arguments that follow it. The command writes the number of the
/// arguments between the two.
#[derive(Clone, Debug)]
struct CountedClause {
    keyword: &'static [u8],
    args: Vec<Vec<u8>>,
}

impl CountedClause {
    fn new(keyword: &'static [u8]) -> Self {
        Self {
            keyword,
            args: Vec::new(),
        }
    }

    fn arg<V: ToRedisArgs>(mut self, name: &[u8], value: V) -> Self {
        self.args.push(name.to_vec());
        value.write_redis_args(&mut self.args);
        self
    }
}

/// The vector search of a hybrid query.
///
/// # Example
///
/// ```rust
/// use redis::search::HybridVectorSearch;
///
/// let nearest = HybridVectorSearch::new("@embedding", "$vector")
///     .knn(10)
///     .filter("@condition:{new}")
///     .yield_score_as("vector_score");
/// let in_range = HybridVectorSearch::new("@embedding", "$vector").range(0.5);
/// ```
#[must_use = "The search has no effect unless passed to a command"]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct HybridVectorSearch {
    field: Vec<u8>,
    vector: Vec<u8>,
    method: Option<CountedClause>,
    filter: Option<String>,
    yield_score_as: Option<String>,
}

impl HybridVectorSearch {
    /// Create a vector search.
    ///
    /// `field` is the vector field, written as `@name`. `vector` is the query vector. Pass
    /// it as a reference to a parameter, such as `$vector`, and set the value of the parameter
    /// with [`HybridOptions::param`].
    pub fn new<F: ToSingleRedisArg, V: ToSingleRedisArg>(field: F, vector: V) -> Self {
        Self {
            field: field.to_redis_args().concat(),
            vector: vector.to_redis_args().concat(),
            method: None,
            filter: None,
            yield_score_as: None,
        }
    }

    /// Search for the `k` nearest vectors. This replaces an earlier choice of a KNN or a
    /// range search.
    pub fn knn(mut self, k: u64) -> Self {
        self.method = Some(CountedClause::new(b"KNN").arg(b"K", k));
        self
    }

    /// Search for the `k` nearest vectors, and set the number of candidates that an HNSW
    /// index examines. This replaces an earlier choice of a KNN or a range search.
    pub fn knn_with_ef_runtime(mut self, k: u64, ef_runtime: u64) -> Self {
        self.method = Some(
            CountedClause::new(b"KNN")
                .arg(b"K", k)
                .arg(b"EF_RUNTIME", ef_runtime),
        );
        self
    }

    /// Search for the vectors within the distance `radius`. This replaces an earlier choice
    /// of a KNN or a range search.
    pub fn range(mut self, radius: f64) -> Self {
        self.method = Some(CountedClause::new(b"RANGE").arg(b"RADIUS", radius));
        self
    }

    /// Search for the vectors within the distance `radius`, and set the factor by which
    /// the search can look beyond the radius. This replaces an earlier choice of a KNN or a
    /// range search.
    pub fn range_with_epsilon(mut self, radius: f64, epsilon: f64) -> Self {
        self.method = Some(
            CountedClause::new(b"RANGE")
                .arg(b"RADIUS", radius)
                .arg(b"EPSILON", epsilon),
        );
        self
    }

    /// Search only the documents that match `expression`, which is written in the query
    /// language of FT.SEARCH.
    pub fn filter<E: Into<String>>(mut self, expression: E) -> Self {
        self.filter = Some(expression.into());
        self
    }

    /// Return the score of the vector search in each row, in a value with the given name.
    pub fn yield_score_as<N: Into<String>>(mut self, name: N) -> Self {
        self.yield_score_as = Some(name.into());
        self
    }
}

impl ToRedisArgs for HybridVectorSearch {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        out.write_arg(b"VSIM");
        out.write_arg(&self.field);
        out.write_arg(&self.vector);
        if let Some(method) = &self.method {
            write_counted(out, method.keyword, &method.args);
        }
        if let Some(filter) = &self.filter {
            out.write_arg(b"FILTER");
            filter.write_redis_args(out);
        }
        write_yield_score_as(out, &self.yield_score_as);
    }
}

/// The method that merges the scores of the text search and the vector search.
///
/// # Example
///
/// ```rust
/// use redis::search::HybridCombine;
///
/// let by_rank = HybridCombine::rrf().constant(60.0).window(20);
/// let by_weight = HybridCombine::linear(0.7, 0.3).yield_score_as("score");
/// ```
#[must_use = "The method has no effect unless passed to `HybridOptions::combine`"]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct HybridCombine {
    method: CountedClause,
}

impl HybridCombine {
    /// Merge by Reciprocal Rank Fusion, which scores each document by its rank in the two
    /// result lists.
    pub fn rrf() -> Self {
        Self {
            method: CountedClause::new(b"RRF"),
        }
    }

    /// Merge by a weighted sum: `alpha` times the text score plus `beta` times the vector
    /// score.
    pub fn linear(alpha: f64, beta: f64) -> Self {
        Self {
            method: CountedClause::new(b"LINEAR")
                .arg(b"ALPHA", alpha)
                .arg(b"BETA", beta),
        }
    }

    /// Set the constant of Reciprocal Rank Fusion. A larger value lowers the weight of the
    /// top ranks.
    pub fn constant(mut self, constant: f64) -> Self {
        self.method = self.method.arg(b"CONSTANT", constant);
        self
    }

    /// Set the number of results that the merge takes from each of the two searches.
    pub fn window(mut self, window: u64) -> Self {
        self.method = self.method.arg(b"WINDOW", window);
        self
    }

    /// Return the combined score in each row, in a value with the given name.
    pub fn yield_score_as<N: AsRef<str>>(mut self, name: N) -> Self {
        self.method = self.method.arg(b"YIELD_SCORE_AS", name.as_ref());
        self
    }
}

/// [Optional arguments](https://redis.io/docs/latest/commands/ft.hybrid/#optional-arguments) for the FT.HYBRID command.
///
/// [`group_by`](Self::group_by), [`apply`](Self::apply), [`sort_by`](Self::sort_by),
/// [`filter`](Self::filter) and [`limit`](Self::limit) each add a step to a pipeline that
/// transforms the merged rows. The steps are written in the order of the calls, and a step
/// can be added more than once. The other setters each set one value.
///
/// # Example
///
/// ```rust
/// use redis::search::{AggregateSortBy, HybridCombine, HybridOptions, SortOrder};
///
/// let vector: Vec<u8> = [0.1f32, 0.2].iter().flat_map(|c| c.to_le_bytes()).collect();
/// let options = HybridOptions::new()
///     .combine(HybridCombine::linear(0.7, 0.3))
///     .load(&["@title", "@price"])
///     .sort_by(AggregateSortBy::new().property("@price", SortOrder::Ascending))
///     .limit(0, 10)
///     .param("vector", vector);
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct HybridOptions {
    combine: Option<HybridCombine>,
    load_all: bool,
    load: Vec<Vec<u8>>,
    steps: Vec<Step>,
    no_sort: bool,
    timeout: Option<u64>,
    params: QueryParams,
}

impl HybridOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the method that merges the scores of the two searches.
    pub fn combine(mut self, combine: HybridCombine) -> Self {
        self.combine = Some(combine);
        self
    }

    /// Return the given document attributes, each written as `@name`, in each row, and make
    /// them available to the steps. Each call adds to the attributes of earlier calls.
    ///
    /// Without this, a row holds the document key as `__key` and the combined score as
    /// `__score`. With it, a row holds only the loaded attributes; load `@__key` and
    /// `@__score` to keep those two.
    pub fn load<F: ToRedisArgs>(mut self, fields: F) -> Self {
        fields.write_redis_args(&mut self.load);
        self
    }

    /// Return all attributes of each document. This replaces the attributes given to
    /// [`load`](Self::load).
    pub fn load_all(mut self) -> Self {
        self.load_all = true;
        self
    }

    /// Add a step that groups the rows and reduces each group to one row.
    pub fn group_by(mut self, group: AggregateGroupBy) -> Self {
        self.steps.push(Step::GroupBy(group));
        self
    }

    /// Add a step that computes `expression` for each row and stores the result as `alias`.
    pub fn apply<E: Into<String>, A: Into<String>>(mut self, expression: E, alias: A) -> Self {
        self.steps.push(Step::Apply {
            expression: expression.into(),
            alias: alias.into(),
        });
        self
    }

    /// Add a step that sorts the rows. Without a sort step, the rows are in the order of the
    /// combined score, highest first.
    pub fn sort_by(mut self, sort: AggregateSortBy) -> Self {
        self.steps.push(Step::SortBy(sort));
        self
    }

    /// Do not sort the rows, not even by the combined score.
    pub fn no_sort(mut self) -> Self {
        self.no_sort = true;
        self
    }

    /// Add a step that keeps only the rows for which `expression` is true.
    pub fn filter<E: Into<String>>(mut self, expression: E) -> Self {
        self.steps.push(Step::Filter(expression.into()));
        self
    }

    /// Add a step that keeps `count` rows, starting at the row with the index `offset`.
    pub fn limit(mut self, offset: u64, count: u64) -> Self {
        self.steps.push(Step::Limit { offset, count });
        self
    }

    /// Set the time limit of the query, in milliseconds.
    pub fn timeout(mut self, milliseconds: u64) -> Self {
        self.timeout = Some(milliseconds);
        self
    }

    /// Set the value of a parameter, which the searches refer to as `$name`. Each call adds
    /// one parameter.
    pub fn param<N: ToSingleRedisArg, V: ToSingleRedisArg>(mut self, name: N, value: V) -> Self {
        self.params.push(name, value);
        self
    }
}

impl ToRedisArgs for HybridOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if let Some(combine) = &self.combine {
            out.write_arg(b"COMBINE");
            write_counted(out, combine.method.keyword, &combine.method.args);
        }

        if self.load_all {
            out.write_arg(b"LOAD");
            out.write_arg(b"*");
        } else if !self.load.is_empty() {
            write_counted(out, b"LOAD", &self.load);
        }

        for step in &self.steps {
            step.write_redis_args(out);
        }

        if self.no_sort {
            out.write_arg(b"NOSORT");
        }

        if let Some(timeout) = self.timeout {
            out.write_arg(b"TIMEOUT");
            timeout.write_redis_args(out);
        }

        self.params.write_redis_args(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{AggregateReducer, SortOrder};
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
    fn test_search() {
        assert_args!(HybridSearch::new("shoes"), "SEARCH", "shoes");
        assert_args!(
            HybridSearch::new("shoes")
                .scorer("BM25")
                .yield_score_as("text_score"),
            "SEARCH",
            "shoes",
            "SCORER",
            "BM25",
            "YIELD_SCORE_AS",
            "text_score"
        );
    }

    #[test]
    fn test_vector_search() {
        assert_args!(
            HybridVectorSearch::new("@embedding", "$v"),
            "VSIM",
            "@embedding",
            "$v"
        );
        assert_args!(
            HybridVectorSearch::new("@embedding", "$v")
                .filter("@price:[0 100]")
                .yield_score_as("vector_score"),
            "VSIM",
            "@embedding",
            "$v",
            "FILTER",
            "@price:[0 100]",
            "YIELD_SCORE_AS",
            "vector_score"
        );
    }

    #[test]
    fn test_vector_search_methods_are_written_with_their_count() {
        let search = || HybridVectorSearch::new("@embedding", "$v");
        assert_args!(
            search().knn(5),
            "VSIM",
            "@embedding",
            "$v",
            "KNN",
            "2",
            "K",
            "5"
        );
        assert_args!(
            search().knn_with_ef_runtime(5, 40),
            "VSIM",
            "@embedding",
            "$v",
            "KNN",
            "4",
            "K",
            "5",
            "EF_RUNTIME",
            "40"
        );
        assert_args!(
            search().range(0.5),
            "VSIM",
            "@embedding",
            "$v",
            "RANGE",
            "2",
            "RADIUS",
            "0.5"
        );
        assert_args!(
            search().range_with_epsilon(0.5, 0.25),
            "VSIM",
            "@embedding",
            "$v",
            "RANGE",
            "4",
            "RADIUS",
            "0.5",
            "EPSILON",
            "0.25"
        );
    }

    #[test]
    fn test_later_vector_search_method_replaces_the_earlier_one() {
        assert_args!(
            HybridVectorSearch::new("@embedding", "$v")
                .knn(5)
                .range(0.5),
            "VSIM",
            "@embedding",
            "$v",
            "RANGE",
            "2",
            "RADIUS",
            "0.5"
        );
    }

    #[test]
    fn test_binary_vector_is_written_unchanged() {
        let blob: &[u8] = &[0x00, 0xff, b'\r', b'\n', 0x80];
        let args = HybridVectorSearch::new("@embedding", blob).to_redis_args();
        assert_eq!(args[2], blob);
    }

    #[test]
    fn test_without_options_no_arguments_are_written() {
        assert!(HybridOptions::new().to_redis_args().is_empty());
    }

    #[test]
    fn test_combine_is_written_with_its_count() {
        assert_args!(
            HybridOptions::new().combine(HybridCombine::rrf()),
            "COMBINE",
            "RRF",
            "0"
        );
        assert_args!(
            HybridOptions::new().combine(
                HybridCombine::rrf()
                    .constant(60.5)
                    .window(20)
                    .yield_score_as("score")
            ),
            "COMBINE",
            "RRF",
            "6",
            "CONSTANT",
            "60.5",
            "WINDOW",
            "20",
            "YIELD_SCORE_AS",
            "score"
        );
        assert_args!(
            HybridOptions::new().combine(HybridCombine::linear(0.75, 0.25)),
            "COMBINE",
            "LINEAR",
            "4",
            "ALPHA",
            "0.75",
            "BETA",
            "0.25"
        );
    }

    #[test]
    fn test_load() {
        assert_args!(
            HybridOptions::new()
                .load("@title")
                .load(&["@price", "@__key"]),
            "LOAD",
            "3",
            "@title",
            "@price",
            "@__key"
        );
        assert_args!(HybridOptions::new().load("@title").load_all(), "LOAD", "*");
    }

    #[test]
    fn test_steps_are_written_in_call_order_between_combine_and_params() {
        assert_args!(
            HybridOptions::new()
                .param("v", "blob")
                .timeout(500)
                .limit(0, 5)
                .no_sort()
                .filter("@n > 1")
                .apply("@price * 2", "double")
                .sort_by(AggregateSortBy::new().property("@price", SortOrder::Descending))
                .group_by(
                    AggregateGroupBy::new("@condition")
                        .reduce(AggregateReducer::count().alias("n"))
                )
                .load("@condition")
                .combine(HybridCombine::rrf()),
            "COMBINE",
            "RRF",
            "0",
            "LOAD",
            "1",
            "@condition",
            "LIMIT",
            "0",
            "5",
            "FILTER",
            "@n > 1",
            "APPLY",
            "@price * 2",
            "AS",
            "double",
            "SORTBY",
            "2",
            "@price",
            "DESC",
            "GROUPBY",
            "1",
            "@condition",
            "REDUCE",
            "COUNT",
            "0",
            "AS",
            "n",
            "NOSORT",
            "TIMEOUT",
            "500",
            "PARAMS",
            "2",
            "v",
            "blob"
        );
    }
}
