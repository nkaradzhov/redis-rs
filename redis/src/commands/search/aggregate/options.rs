//! Defines the [optional arguments](https://redis.io/docs/latest/commands/ft.aggregate/#optional-arguments)
//! of the FT.AGGREGATE command.

use crate::search::SortOrder;
use crate::search::common::QueryParams;
use crate::{RedisWrite, ToRedisArgs, ToSingleRedisArg};

pub(crate) fn write_counted<W: ?Sized + RedisWrite>(out: &mut W, keyword: &[u8], args: &[Vec<u8>]) {
    out.write_arg(keyword);
    args.len().write_redis_args(out);
    for arg in args {
        out.write_arg(arg);
    }
}

/// One function of a [`AggregateGroupBy`] step, which reduces the rows of each group to one
/// value.
///
/// A property is written as the query language writes it, such as `@price`.
///
/// # Example
///
/// ```rust
/// use redis::search::AggregateReducer;
///
/// let total = AggregateReducer::sum("@price").alias("total");
/// ```
#[must_use = "A reducer has no effect unless added to a group"]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct AggregateReducer {
    function: String,
    args: Vec<Vec<u8>>,
    alias: Option<String>,
}

impl AggregateReducer {
    /// Create a reducer from the name of a function and its arguments. Use it for a function
    /// that has no constructor of its own.
    pub fn new<F: Into<String>, A: ToRedisArgs>(function: F, args: A) -> Self {
        let mut reducer = Self {
            function: function.into(),
            args: Vec::new(),
            alias: None,
        };
        args.write_redis_args(&mut reducer.args);
        reducer
    }

    fn with_property<P: ToSingleRedisArg>(function: &str, property: P) -> Self {
        Self::new(function, property)
    }

    /// Count the rows of the group.
    pub fn count() -> Self {
        Self::new("COUNT", &[] as &[&str])
    }

    /// Count the distinct values of `property`.
    pub fn count_distinct<P: ToSingleRedisArg>(property: P) -> Self {
        Self::with_property("COUNT_DISTINCT", property)
    }

    /// Count the distinct values of `property`, with a small error and less memory.
    pub fn count_distinctish<P: ToSingleRedisArg>(property: P) -> Self {
        Self::with_property("COUNT_DISTINCTISH", property)
    }

    /// Add up the values of `property`.
    pub fn sum<P: ToSingleRedisArg>(property: P) -> Self {
        Self::with_property("SUM", property)
    }

    /// Take the smallest value of `property`.
    pub fn min<P: ToSingleRedisArg>(property: P) -> Self {
        Self::with_property("MIN", property)
    }

    /// Take the largest value of `property`.
    pub fn max<P: ToSingleRedisArg>(property: P) -> Self {
        Self::with_property("MAX", property)
    }

    /// Take the average of the values of `property`.
    pub fn avg<P: ToSingleRedisArg>(property: P) -> Self {
        Self::with_property("AVG", property)
    }

    /// Take the standard deviation of the values of `property`.
    pub fn stddev<P: ToSingleRedisArg>(property: P) -> Self {
        Self::with_property("STDDEV", property)
    }

    /// Take the value of `property` at the given quantile, from 0 to 1.
    pub fn quantile<P: ToSingleRedisArg>(property: P, quantile: f64) -> Self {
        let mut reducer = Self::with_property("QUANTILE", property);
        quantile.write_redis_args(&mut reducer.args);
        reducer
    }

    /// Collect the distinct values of `property` into a list.
    pub fn to_list<P: ToSingleRedisArg>(property: P) -> Self {
        Self::with_property("TOLIST", property)
    }

    /// Take the value of `property` from the first row of the group.
    pub fn first_value<P: ToSingleRedisArg>(property: P) -> Self {
        Self::with_property("FIRST_VALUE", property)
    }

    /// Take a random sample of `sample_size` values of `property`.
    pub fn random_sample<P: ToSingleRedisArg>(property: P, sample_size: u64) -> Self {
        let mut reducer = Self::with_property("RANDOM_SAMPLE", property);
        sample_size.write_redis_args(&mut reducer.args);
        reducer
    }

    /// Name the result of the reducer. Without a name, the server makes one up.
    pub fn alias<S: Into<String>>(mut self, alias: S) -> Self {
        self.alias = Some(alias.into());
        self
    }
}

impl ToRedisArgs for AggregateReducer {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        out.write_arg(b"REDUCE");
        write_counted(out, self.function.as_bytes(), &self.args);
        if let Some(ref alias) = self.alias {
            out.write_arg(b"AS");
            alias.write_redis_args(out);
        }
    }
}

/// A step that groups the rows by the values of some properties, and reduces each group to one
/// row.
///
/// # Example
///
/// ```rust
/// use redis::search::{AggregateGroupBy, AggregateReducer};
///
/// let by_category = AggregateGroupBy::new("@category")
///     .reduce(AggregateReducer::count().alias("count"))
///     .reduce(AggregateReducer::sum("@price").alias("total"));
/// ```
#[must_use = "A group has no effect unless added to the options"]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct AggregateGroupBy {
    properties: Vec<Vec<u8>>,
    reducers: Vec<AggregateReducer>,
}

impl AggregateGroupBy {
    /// Group the rows by the values of `properties`, each written as `@name`.
    pub fn new<P: ToRedisArgs>(properties: P) -> Self {
        let mut group = Self {
            properties: Vec::new(),
            reducers: Vec::new(),
        };
        properties.write_redis_args(&mut group.properties);
        group
    }

    /// Add a reducer. Each call adds one value to the row of each group.
    pub fn reduce(mut self, reducer: AggregateReducer) -> Self {
        self.reducers.push(reducer);
        self
    }
}

impl ToRedisArgs for AggregateGroupBy {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        write_counted(out, b"GROUPBY", &self.properties);
        for reducer in &self.reducers {
            reducer.write_redis_args(out);
        }
    }
}

/// A step that sorts the rows by the values of some properties.
///
/// # Example
///
/// ```rust
/// use redis::search::{AggregateSortBy, SortOrder};
///
/// let top_ten = AggregateSortBy::new()
///     .property("@total", SortOrder::Descending)
///     .max(10);
/// ```
#[must_use = "A sort has no effect unless added to the options"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct AggregateSortBy {
    properties: Vec<(String, SortOrder)>,
    max: Option<u64>,
}

impl AggregateSortBy {
    /// Create a sort with no properties.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sort by `property`, written as `@name`. Each call adds a property, which orders the rows
    /// that the earlier properties leave equal.
    pub fn property<S: Into<String>>(mut self, property: S, order: SortOrder) -> Self {
        self.properties.push((property.into(), order));
        self
    }

    /// Keep only the first `count` rows of the sorted result.
    pub fn max(mut self, count: u64) -> Self {
        self.max = Some(count);
        self
    }
}

impl ToRedisArgs for AggregateSortBy {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        out.write_arg(b"SORTBY");
        (self.properties.len() * 2).write_redis_args(out);
        for (property, order) in &self.properties {
            property.write_redis_args(out);
            order.write_redis_args(out);
        }
        if let Some(max) = self.max {
            out.write_arg(b"MAX");
            max.write_redis_args(out);
        }
    }
}

/// One step of the pipeline that transforms the rows of a query.
#[derive(Clone, Debug)]
pub(crate) enum Step {
    GroupBy(AggregateGroupBy),
    Apply { expression: String, alias: String },
    SortBy(AggregateSortBy),
    Filter(String),
    Limit { offset: u64, count: u64 },
}

impl ToRedisArgs for Step {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        match self {
            Self::GroupBy(group) => group.write_redis_args(out),
            Self::Apply { expression, alias } => {
                out.write_arg(b"APPLY");
                expression.write_redis_args(out);
                out.write_arg(b"AS");
                alias.write_redis_args(out);
            }
            Self::SortBy(sort) => sort.write_redis_args(out),
            Self::Filter(expression) => {
                out.write_arg(b"FILTER");
                expression.write_redis_args(out);
            }
            Self::Limit { offset, count } => {
                out.write_arg(b"LIMIT");
                offset.write_redis_args(out);
                count.write_redis_args(out);
            }
        }
    }
}

/// [Optional arguments](https://redis.io/docs/latest/commands/ft.aggregate/#optional-arguments) for the FT.AGGREGATE command.
///
/// [`group_by`](Self::group_by), [`apply`](Self::apply), [`sort_by`](Self::sort_by),
/// [`filter`](Self::filter) and [`limit`](Self::limit) each add a step to a pipeline. The
/// server runs the steps in the order of the calls, and a step can be added more than once.
/// The other setters each set one value.
///
/// # Example
///
/// ```rust
/// use redis::search::{
///     AggregateGroupBy, AggregateOptions, AggregateReducer, AggregateSortBy, SortOrder,
/// };
///
/// let options = AggregateOptions::new()
///     .group_by(
///         AggregateGroupBy::new("@category").reduce(AggregateReducer::sum("@price").alias("total")),
///     )
///     .sort_by(AggregateSortBy::new().property("@total", SortOrder::Descending))
///     .limit(0, 10);
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct AggregateOptions {
    verbatim: bool,
    load_all: bool,
    load: Vec<Vec<u8>>,
    timeout: Option<u64>,
    steps: Vec<Step>,
    params: QueryParams,
    dialect: Option<u32>,
}

impl AggregateOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Search for the query terms as written, without stemming.
    pub fn verbatim(mut self) -> Self {
        self.verbatim = true;
        self
    }

    /// Load the given document attributes, each written as `@name`, so that the steps can use
    /// them. Each call adds to the attributes of earlier calls.
    pub fn load<F: ToRedisArgs>(mut self, fields: F) -> Self {
        fields.write_redis_args(&mut self.load);
        self
    }

    /// Load all attributes of each document. This replaces the attributes given to
    /// [`load`](Self::load).
    pub fn load_all(mut self) -> Self {
        self.load_all = true;
        self
    }

    /// Set the time limit of the query, in milliseconds.
    pub fn timeout(mut self, milliseconds: u64) -> Self {
        self.timeout = Some(milliseconds);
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

    /// Add a step that sorts the rows.
    pub fn sort_by(mut self, sort: AggregateSortBy) -> Self {
        self.steps.push(Step::SortBy(sort));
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

    /// Set the value of a parameter, which the query refers to as `$name`. Each call adds one
    /// parameter.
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

impl ToRedisArgs for AggregateOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if self.verbatim {
            out.write_arg(b"VERBATIM");
        }

        if self.load_all {
            out.write_arg(b"LOAD");
            out.write_arg(b"*");
        } else if !self.load.is_empty() {
            write_counted(out, b"LOAD", &self.load);
        }

        if let Some(timeout) = self.timeout {
            out.write_arg(b"TIMEOUT");
            timeout.write_redis_args(out);
        }

        for step in &self.steps {
            step.write_redis_args(out);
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
        assert_eq!(AggregateOptions::new().to_redis_args().len(), 0);
    }

    #[test]
    fn test_option_verbatim() {
        assert_args!(AggregateOptions::new().verbatim(), "VERBATIM");
    }

    #[test]
    fn test_option_load() {
        assert_args!(
            AggregateOptions::new()
                .load("@title")
                .load(&["@price", "@category"]),
            "LOAD",
            "3",
            "@title",
            "@price",
            "@category"
        );
    }

    #[test]
    fn test_option_load_all() {
        assert_args!(
            AggregateOptions::new().load("@title").load_all(),
            "LOAD",
            "*"
        );
    }

    #[test]
    fn test_option_timeout() {
        assert_args!(AggregateOptions::new().timeout(500), "TIMEOUT", "500");
    }

    #[test]
    fn test_option_group_by() {
        assert_args!(
            AggregateOptions::new().group_by(
                AggregateGroupBy::new(&["@category", "@brand"])
                    .reduce(AggregateReducer::count())
                    .reduce(AggregateReducer::sum("@price").alias("total"))
            ),
            "GROUPBY",
            "2",
            "@category",
            "@brand",
            "REDUCE",
            "COUNT",
            "0",
            "REDUCE",
            "SUM",
            "1",
            "@price",
            "AS",
            "total"
        );
    }

    #[test]
    fn test_group_by_without_properties() {
        assert_args!(
            AggregateGroupBy::new(&[] as &[&str]).reduce(AggregateReducer::count()),
            "GROUPBY",
            "0",
            "REDUCE",
            "COUNT",
            "0"
        );
    }

    #[test]
    fn test_reducers() {
        assert_args!(AggregateReducer::count(), "REDUCE", "COUNT", "0");
        assert_args!(
            AggregateReducer::count_distinct("@a"),
            "REDUCE",
            "COUNT_DISTINCT",
            "1",
            "@a"
        );
        assert_args!(
            AggregateReducer::count_distinctish("@a"),
            "REDUCE",
            "COUNT_DISTINCTISH",
            "1",
            "@a"
        );
        assert_args!(AggregateReducer::sum("@a"), "REDUCE", "SUM", "1", "@a");
        assert_args!(AggregateReducer::min("@a"), "REDUCE", "MIN", "1", "@a");
        assert_args!(AggregateReducer::max("@a"), "REDUCE", "MAX", "1", "@a");
        assert_args!(AggregateReducer::avg("@a"), "REDUCE", "AVG", "1", "@a");
        assert_args!(
            AggregateReducer::stddev("@a"),
            "REDUCE",
            "STDDEV",
            "1",
            "@a"
        );
        assert_args!(
            AggregateReducer::quantile("@a", 0.5),
            "REDUCE",
            "QUANTILE",
            "2",
            "@a",
            "0.5"
        );
        assert_args!(
            AggregateReducer::to_list("@a"),
            "REDUCE",
            "TOLIST",
            "1",
            "@a"
        );
        assert_args!(
            AggregateReducer::first_value("@a"),
            "REDUCE",
            "FIRST_VALUE",
            "1",
            "@a"
        );
        assert_args!(
            AggregateReducer::random_sample("@a", 3),
            "REDUCE",
            "RANDOM_SAMPLE",
            "2",
            "@a",
            "3"
        );
        assert_args!(
            AggregateReducer::new("FIRST_VALUE", &["@a", "BY", "@b", "DESC"]).alias("first"),
            "REDUCE",
            "FIRST_VALUE",
            "4",
            "@a",
            "BY",
            "@b",
            "DESC",
            "AS",
            "first"
        );
    }

    #[test]
    fn test_option_apply() {
        assert_args!(
            AggregateOptions::new().apply("@price * 2", "double"),
            "APPLY",
            "@price * 2",
            "AS",
            "double"
        );
    }

    #[test]
    fn test_option_sort_by() {
        assert_args!(
            AggregateOptions::new().sort_by(
                AggregateSortBy::new()
                    .property("@total", SortOrder::Descending)
                    .property("@category", SortOrder::Ascending)
                    .max(10)
            ),
            "SORTBY",
            "4",
            "@total",
            "DESC",
            "@category",
            "ASC",
            "MAX",
            "10"
        );
    }

    #[test]
    fn test_option_filter() {
        assert_args!(
            AggregateOptions::new().filter("@total > 100"),
            "FILTER",
            "@total > 100"
        );
    }

    #[test]
    fn test_option_limit() {
        assert_args!(AggregateOptions::new().limit(10, 5), "LIMIT", "10", "5");
    }

    #[test]
    fn test_option_param() {
        assert_args!(
            AggregateOptions::new().param("min", 10),
            "PARAMS",
            "2",
            "min",
            "10"
        );
    }

    #[test]
    fn test_option_dialect() {
        assert_args!(AggregateOptions::new().dialect(2), "DIALECT", "2");
    }

    #[test]
    fn test_steps_keep_their_call_order_and_can_repeat() {
        assert_args!(
            AggregateOptions::new()
                .limit(0, 100)
                .filter("@price > 10")
                .apply("@price * 2", "double")
                .filter("@double < 500")
                .limit(0, 5),
            "LIMIT",
            "0",
            "100",
            "FILTER",
            "@price > 10",
            "APPLY",
            "@price * 2",
            "AS",
            "double",
            "FILTER",
            "@double < 500",
            "LIMIT",
            "0",
            "5"
        );
    }

    /// Pins that the single settings come first and the parameters and the dialect come last,
    /// whatever the order of the calls.
    #[test]
    fn test_single_settings_surround_the_steps() {
        assert_args!(
            AggregateOptions::new()
                .dialect(2)
                .param("min", 10)
                .limit(0, 5)
                .timeout(500)
                .load("@price")
                .verbatim(),
            "VERBATIM",
            "LOAD",
            "1",
            "@price",
            "TIMEOUT",
            "500",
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
