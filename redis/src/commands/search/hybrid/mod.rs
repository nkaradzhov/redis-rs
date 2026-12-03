//! Types for the [FT.HYBRID](https://redis.io/docs/latest/commands/ft.hybrid/) command.
//!
//! A hybrid query runs a text search and a vector search on one index and merges the two
//! result lists into one ranked list. [`HybridSearch`] and [`HybridVectorSearch`] describe the
//! two searches. [`HybridOptions`] holds the optional arguments: how to combine the scores, the
//! steps that transform the merged rows, and the query parameters. [`HybridReply`] parses the
//! reply of both RESP2 and RESP3 into the same values.
//!
//! # Example
//!
//! ```rust,no_run
//! use redis::{Commands, search::{HybridCombine, HybridOptions, HybridReply, HybridSearch, HybridVectorSearch}};
//!
//! # fn example() -> redis::RedisResult<()> {
//! # let client = redis::Client::open("redis://127.0.0.1/")?;
//! # let mut con = client.get_connection()?;
//! let vector: Vec<u8> = [0.1f32, 0.2, 0.3]
//!     .iter()
//!     .flat_map(|component| component.to_le_bytes())
//!     .collect();
//! let options = HybridOptions::new()
//!     .combine(HybridCombine::rrf().window(20))
//!     .load(&["@__key", "@title"])
//!     .limit(0, 10)
//!     .param("vector", vector);
//! let reply: HybridReply = con.ft_hybrid(
//!     "products",
//!     &HybridSearch::new("running shoes"),
//!     &HybridVectorSearch::new("@embedding", "$vector").knn(10),
//!     &options,
//! )?;
//! for row in &reply.results {
//!     let title: String = redis::from_redis_value_ref(&row["title"])?;
//!     println!("{title}");
//! }
//! # Ok(())
//! # }
//! ```

mod options;
mod reply;

pub use options::*;
pub use reply::*;
