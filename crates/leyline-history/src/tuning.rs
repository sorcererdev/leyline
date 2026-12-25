//! Environment variables that replace some constants, for tuning runs only: compiled
//! under the `tuning` feature, which no shipped build has.

/// The environment variable `name` parsed, or `default` when it is unset. Read once per
/// constant; a value that does not parse is a mistake in the tuning run, so it panics.
pub(crate) fn tuned<T: std::str::FromStr>(name: &str, default: T) -> T {
    match std::env::var(name) {
        Ok(text) => text
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{name}={text:?} is not a valid value")),
        Err(std::env::VarError::NotPresent) => default,
        Err(e) => panic!("{name}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_unset_variable_gives_the_default() {
        assert_eq!(
            super::tuned("LEYLINE_TUNE_NO_ONE_SETS_THIS_VARIABLE", 0.25_f64),
            0.25
        );
        assert_eq!(
            super::tuned("LEYLINE_TUNE_NO_ONE_SETS_THIS_VARIABLE", 4_u64),
            4
        );
    }
}
