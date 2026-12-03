//! Defines the optional arguments of the
//! [FT.DROPINDEX](https://redis.io/docs/latest/commands/ft.dropindex/) command.

use crate::{RedisWrite, ToRedisArgs};

/// Optional arguments for the FT.DROPINDEX command.
///
/// # Example
///
/// ```rust
/// use redis::search::DropIndexOptions;
///
/// let options = DropIndexOptions::new().delete_documents();
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct DropIndexOptions {
    delete_documents: bool,
}

impl DropIndexOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Delete the indexed documents together with the index.
    pub fn delete_documents(mut self) -> Self {
        self.delete_documents = true;
        self
    }
}

impl ToRedisArgs for DropIndexOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if self.delete_documents {
            out.write_arg(b"DD");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_without_options_no_arguments_are_written() {
        assert!(DropIndexOptions::new().to_redis_args().is_empty());
    }

    #[test]
    fn test_option_delete_documents() {
        assert_eq!(
            DropIndexOptions::new().delete_documents().to_redis_args(),
            vec![b"DD".to_vec()]
        );
    }
}
