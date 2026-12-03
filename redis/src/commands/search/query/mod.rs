//! Types for the [FT.SEARCH](https://redis.io/docs/latest/commands/ft.search/) command.
//!
//! [`SearchOptions`] holds the optional arguments. [`SearchReply`] parses the reply of both
//! RESP2 and RESP3 into the same values. Its type parameter names the layout of the rows,
//! which depends on the options.
//!
//! # Example
//!
//! ```rust,no_run
//! use redis::{Commands, search::{SearchOptions, SearchReply, SortOrder}};
//!
//! # fn example() -> redis::RedisResult<()> {
//! # let client = redis::Client::open("redis://127.0.0.1/")?;
//! # let mut con = client.get_connection()?;
//! let options = SearchOptions::new()
//!     .sort_by("price", SortOrder::Ascending)
//!     .limit(0, 10);
//! let reply: SearchReply = con.ft_search("products", "@category:{shoes}", &options)?;
//! println!("{} of {} documents", reply.results.len(), reply.total_results);
//! # Ok(())
//! # }
//! ```

mod options;
mod reply;

pub use options::*;
pub use reply::*;
