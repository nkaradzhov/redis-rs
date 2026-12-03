//! Types to use with the Redis Search commands.
//!
//! Redis Search provides secondary indexing, full-text search and vector similarity search.
//! The commands are methods on [`Commands`](crate::Commands) and
//! [`AsyncCommands`](crate::AsyncCommands), and their names start with `ft_`. This module holds
//! the options that the methods take and the replies that they return.
//!
//! Documentation: <https://redis.io/docs/latest/develop/ai/search-and-query/>
//!
//! # Create an index
//!
//! An index covers the hashes or JSON documents whose keys start with a prefix. The schema
//! names the fields to index and gives the type of each one. See the [`create`] module for
//! all field types and options.
//!
//! ```rust,no_run
//! use redis::{Commands, schema, search::*};
//!
//! # fn example() -> redis::RedisResult<()> {
//! # let client = redis::Client::open("redis://127.0.0.1/")?;
//! # let mut con = client.get_connection()?;
//! let options = CreateOptions::new().on(IndexDataType::Hash).prefix("product:");
//! let schema = schema! {
//!     "title" => SchemaTextField::new(),
//!     "category" => SchemaTagField::new(),
//!     "price" => SchemaNumericField::new(),
//! };
//! let _: String = con.ft_create("products", &options, &schema)?;
//! # Ok(())
//! # }
//! ```
//!
//! # Add documents
//!
//! A document is an ordinary key. Write it with the usual commands, and the server indexes
//! it when its key starts with the prefix of the index.
//!
//! ```rust,no_run
//! use redis::Commands;
//!
//! # fn example() -> redis::RedisResult<()> {
//! # let client = redis::Client::open("redis://127.0.0.1/")?;
//! # let mut con = client.get_connection()?;
//! let _: () = con.hset_multiple(
//!     "product:1",
//!     &[("title", "running shoes"), ("category", "shoes"), ("price", "80")],
//! )?;
//! # Ok(())
//! # }
//! ```
//!
//! # Query
//!
//! [`ft_search`](crate::Commands::ft_search) returns the documents that match a query.
//! [`SearchOptions`] selects the returned fields, the order and the page. The options also
//! change the layout of each row, so read the reply as a [`SearchReply`] with the row type
//! that matches them. The [`query`] module lists the row types.
//!
//! ```rust,no_run
//! use redis::{Commands, search::{SearchOptions, SearchReply, SortOrder}};
//!
//! # fn example() -> redis::RedisResult<()> {
//! # let client = redis::Client::open("redis://127.0.0.1/")?;
//! # let mut con = client.get_connection()?;
//! let options = SearchOptions::new()
//!     .return_fields(&["title", "price"])
//!     .sort_by("price", SortOrder::Ascending)
//!     .limit(0, 10);
//! let reply: SearchReply = con.ft_search("products", "@title:shoes", &options)?;
//! for document in &reply.results {
//!     let title: String = redis::from_redis_value_ref(&document.fields["title"])?;
//!     println!("{}: {title}", document.id);
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Aggregate
//!
//! [`ft_aggregate`](crate::Commands::ft_aggregate) runs a query and passes the results
//! through a pipeline of steps. [`AggregateOptions`] adds the steps in the order of the calls.
//!
//! ```rust,no_run
//! use redis::{Commands, search::{AggregateGroupBy, AggregateOptions, AggregateReducer, AggregateReply}};
//!
//! # fn example() -> redis::RedisResult<()> {
//! # let client = redis::Client::open("redis://127.0.0.1/")?;
//! # let mut con = client.get_connection()?;
//! let options = AggregateOptions::new().group_by(
//!     AggregateGroupBy::new("@category").reduce(AggregateReducer::sum("@price").alias("total")),
//! );
//! let reply: AggregateReply = con.ft_aggregate("products", "*", &options)?;
//! for row in &reply.rows {
//!     let category: String = redis::from_redis_value_ref(&row["category"])?;
//!     let total: f64 = redis::from_redis_value_ref(&row["total"])?;
//!     println!("{category}: {total}");
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Read a large result in pages
//!
//! [`ft_aggregate_with_cursor`](crate::Commands::ft_aggregate_with_cursor) returns the first
//! page and the ID of a cursor. Read the next pages with
//! [`ft_cursor_read`](crate::Commands::ft_cursor_read) until the cursor ID is 0. To stop
//! early, delete the cursor with [`ft_cursor_del`](crate::Commands::ft_cursor_del).
//!
//! ```rust,no_run
//! use redis::{Commands, search::{AggregateOptions, CursorOptions, CursorReadOptions, CursorReply}};
//!
//! # fn example() -> redis::RedisResult<()> {
//! # let client = redis::Client::open("redis://127.0.0.1/")?;
//! # let mut con = client.get_connection()?;
//! let options = AggregateOptions::new().load("@title");
//! let cursor = CursorOptions::new().count(100);
//! let mut page: CursorReply = con.ft_aggregate_with_cursor("products", "*", &options, &cursor)?;
//! loop {
//!     println!("{} rows", page.results.rows.len());
//!     if page.cursor_id == 0 {
//!         break;
//!     }
//!     page = con.ft_cursor_read("products", page.cursor_id, &CursorReadOptions::new())?;
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # All commands
//!
//! | Task | Methods |
//! |------|---------|
//! | Manage an index | [`ft_create`](crate::Commands::ft_create), [`ft_alter`](crate::Commands::ft_alter), [`ft_dropindex`](crate::Commands::ft_dropindex), [`ft_info`](crate::Commands::ft_info), [`ft_list`](crate::Commands::ft_list) |
//! | Give an index another name | [`ft_aliasadd`](crate::Commands::ft_aliasadd), [`ft_aliasupdate`](crate::Commands::ft_aliasupdate), [`ft_aliasdel`](crate::Commands::ft_aliasdel) |
//! | Query | [`ft_search`](crate::Commands::ft_search), [`ft_aggregate`](crate::Commands::ft_aggregate), [`ft_hybrid`](crate::Commands::ft_hybrid) |
//! | Read in pages | [`ft_aggregate_with_cursor`](crate::Commands::ft_aggregate_with_cursor), [`ft_cursor_read`](crate::Commands::ft_cursor_read), [`ft_cursor_del`](crate::Commands::ft_cursor_del) |
//! | Inspect a query | [`ft_explain`](crate::Commands::ft_explain), [`ft_explaincli`](crate::Commands::ft_explaincli), [`ft_profile_search`](crate::Commands::ft_profile_search), [`ft_profile_aggregate`](crate::Commands::ft_profile_aggregate) |
//! | Check spelling | [`ft_spellcheck`](crate::Commands::ft_spellcheck), [`ft_dictadd`](crate::Commands::ft_dictadd), [`ft_dictdel`](crate::Commands::ft_dictdel), [`ft_dictdump`](crate::Commands::ft_dictdump) |
//! | Synonyms and tag values | [`ft_synupdate`](crate::Commands::ft_synupdate), [`ft_syndump`](crate::Commands::ft_syndump), [`ft_tagvals`](crate::Commands::ft_tagvals) |
//! | Auto-complete | [`ft_sugadd`](crate::Commands::ft_sugadd), [`ft_sugget`](crate::Commands::ft_sugget), [`ft_sugdel`](crate::Commands::ft_sugdel), [`ft_suglen`](crate::Commands::ft_suglen) |
//!
//! `redis/examples/search.rs` in the repository runs the steps above as one program.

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
