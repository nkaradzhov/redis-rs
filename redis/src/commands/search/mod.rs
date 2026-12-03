//! Types to use with the Redis Search commands.
//!
//! Redis Search provides secondary indexing, full-text search and vector similarity search.
//!
//! Documentation: <https://redis.io/docs/latest/develop/ai/search-and-query/>

pub mod aggregate;
mod alter;
mod common;
pub mod create;
mod drop_index;
mod explain;
pub mod hybrid;
pub mod info;
pub mod profile;
pub mod query;
pub mod spellcheck;
mod suggestion;
mod synonym;

pub use aggregate::*;
pub use alter::*;
pub use common::SortOrder;
pub use create::*;
pub use drop_index::*;
pub use explain::ExplainOptions;
pub use hybrid::*;
pub use info::*;
pub use profile::*;
pub use query::*;
pub use spellcheck::*;
pub use suggestion::*;
pub use synonym::*;

#[cfg(test)]
pub(crate) mod test_support {
    use crate::Value;
    use crate::parse_redis_value;

    /// Parses a fixture that holds one RESP token on each line, indented to show the nesting.
    pub(crate) fn parse_fixture(fixture: &str) -> Value {
        let resp: String = fixture
            .lines()
            .map(|line| format!("{}\r\n", line.trim_start()))
            .collect();
        parse_redis_value(resp.as_bytes()).unwrap()
    }
}
