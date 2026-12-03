//! Defines the optional arguments of the FT.EXPLAIN and FT.EXPLAINCLI commands.

use crate::{RedisWrite, ToRedisArgs};

/// Optional arguments for the FT.EXPLAIN and FT.EXPLAINCLI commands.
///
/// # Example
///
/// ```rust
/// use redis::search::ExplainOptions;
///
/// let options = ExplainOptions::new().dialect(2);
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct ExplainOptions {
    dialect: Option<u32>,
}

impl ExplainOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the dialect version that parses the query.
    pub fn dialect(mut self, dialect: u32) -> Self {
        self.dialect = Some(dialect);
        self
    }
}

impl ToRedisArgs for ExplainOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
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

    fn args(options: ExplainOptions) -> Vec<String> {
        options
            .to_redis_args()
            .iter()
            .map(|arg| str::from_utf8(arg).unwrap().to_owned())
            .collect()
    }

    #[test]
    fn test_explain_options() {
        assert!(args(ExplainOptions::new()).is_empty());
        assert_eq!(args(ExplainOptions::new().dialect(2)), ["DIALECT", "2"]);
    }
}
