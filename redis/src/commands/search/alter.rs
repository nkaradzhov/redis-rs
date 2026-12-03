//! Defines the optional arguments of the
//! [FT.ALTER](https://redis.io/docs/latest/commands/ft.alter/) command.

use crate::{RedisWrite, ToRedisArgs};

/// Optional arguments for the FT.ALTER command.
///
/// # Example
///
/// ```rust
/// use redis::search::AlterOptions;
///
/// let options = AlterOptions::new().skip_initial_scan();
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct AlterOptions {
    skip_initial_scan: bool,
}

impl AlterOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Do not scan the existing documents for the new attributes. Only documents that change
    /// after the command are indexed by them.
    pub fn skip_initial_scan(mut self) -> Self {
        self.skip_initial_scan = true;
        self
    }
}

impl ToRedisArgs for AlterOptions {
    fn write_redis_args<W>(&self, out: &mut W)
    where
        W: ?Sized + RedisWrite,
    {
        if self.skip_initial_scan {
            out.write_arg(b"SKIPINITIALSCAN");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cmd;
    use crate::search::{SchemaTextField, SearchSchema};

    #[test]
    fn test_without_options_no_arguments_are_written() {
        assert!(AlterOptions::new().to_redis_args().is_empty());
    }

    #[test]
    fn test_option_skip_initial_scan() {
        assert_eq!(
            AlterOptions::new().skip_initial_scan().to_redis_args(),
            vec![b"SKIPINITIALSCAN".to_vec()]
        );
    }

    #[test]
    fn test_ft_alter_arguments() {
        let schema = SearchSchema::new("body", SchemaTextField::new());
        let cmd = Cmd::ft_alter("idx", &AlterOptions::new().skip_initial_scan(), &schema);
        let args: Vec<&[u8]> = cmd
            .args_iter()
            .map(|arg| match arg {
                crate::Arg::Simple(bytes) => bytes,
                crate::Arg::Cursor => panic!("unexpected cursor argument"),
            })
            .collect();
        let expected: Vec<&[u8]> = vec![
            b"FT.ALTER",
            b"idx",
            b"SKIPINITIALSCAN",
            b"SCHEMA",
            b"ADD",
            b"body",
            b"TEXT",
        ];
        assert_eq!(args, expected);
    }
}
