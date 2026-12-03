//! Types for the [FT.AGGREGATE](https://redis.io/docs/latest/commands/ft.aggregate/) command.
//!
//! [`AggregateOptions`] holds the optional arguments, which include a pipeline of steps that
//! group, sort, filter and transform the rows. [`AggregateReply`] parses the reply of both RESP2
//! and RESP3 into the same values.
//!
//! A large result can be read in pages through a cursor: start it with
//! `ft_aggregate_with_cursor` and [`CursorOptions`], and read each next [`CursorReply`] with
//! `ft_cursor_read`.
//!
//! # Example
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

mod cursor;
mod options;
mod reply;

pub use cursor::*;
pub use options::*;
pub use reply::*;
