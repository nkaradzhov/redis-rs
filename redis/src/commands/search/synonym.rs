//! Defines the optional arguments of the
//! [FT.SYNUPDATE](https://redis.io/docs/latest/commands/ft.synupdate/) command.

use crate::{RedisWrite, ToRedisArgs};

/// Optional arguments for the FT.SYNUPDATE command.
///
/// # Example
///
/// ```rust
/// use redis::search::SynUpdateOptions;
///
/// let options = SynUpdateOptions::new().skip_initial_scan();
/// ```
#[must_use = "Options have no effect unless passed to a command"]
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub struct SynUpdateOptions {
    skip_initial_scan: bool,
}

impl SynUpdateOptions {
    /// Create options that add no arguments to the command.
    pub fn new() -> Self {
        Self::default()
    }

    /// Do not scan the existing documents again. The synonyms then apply only to documents
    /// that change after the command.
    pub fn skip_initial_scan(mut self) -> Self {
        self.skip_initial_scan = true;
        self
    }
}

impl ToRedisArgs for SynUpdateOptions {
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

    fn args(cmd: &Cmd) -> Vec<String> {
        cmd.args_iter()
            .map(|arg| match arg {
                crate::Arg::Simple(bytes) => String::from_utf8(bytes.to_vec()).unwrap(),
                _ => panic!("unexpected cursor argument"),
            })
            .collect()
    }

    #[test]
    fn test_synupdate_writes_the_option_between_the_group_and_the_terms() {
        let terms = ["shoes", "sneakers"];
        assert_eq!(
            args(&Cmd::ft_synupdate(
                "idx",
                "footwear",
                &SynUpdateOptions::new(),
                &terms
            )),
            ["FT.SYNUPDATE", "idx", "footwear", "shoes", "sneakers"]
        );
        assert_eq!(
            args(&Cmd::ft_synupdate(
                "idx",
                "footwear",
                &SynUpdateOptions::new().skip_initial_scan(),
                &terms
            )),
            [
                "FT.SYNUPDATE",
                "idx",
                "footwear",
                "SKIPINITIALSCAN",
                "shoes",
                "sneakers"
            ]
        );
    }
}
