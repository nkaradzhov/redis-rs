//! Types to use with the Redis Search commands.
//!
//! Redis Search provides secondary indexing, full-text search and vector similarity search.
//!
//! Documentation: <https://redis.io/docs/latest/develop/ai/search-and-query/>

mod alter;
pub mod create;
mod drop_index;

pub use alter::*;
pub use create::*;
pub use drop_index::*;
