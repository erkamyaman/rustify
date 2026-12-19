//! The workload timeout for whole-app runs: how long one run of the original may take before
//! Rust Anything kills it. Rust Anything's own `app record --timeout` does the killing.

/// What Rust Anything uses when no timeout is given.
pub const DEFAULT: u64 = 30;
/// Longest value accepted: an hour.
pub const MAX: u64 = 3600;

/// Read the field. Empty means the default; anything else must be a whole number of seconds
/// from 1 to `MAX`.
pub fn parse(text: &str) -> Result<u64, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(DEFAULT);
    }
    match text.parse::<u64>() {
        Ok(n) if (1..=MAX).contains(&n) => Ok(n),
        Ok(_) => Err(format!(
            "Enter a workload timeout from 1 to {MAX} seconds, or leave it empty for {DEFAULT}."
        )),
        Err(_) => Err(format!(
            "Enter the workload timeout as a whole number of seconds, or leave it empty for {DEFAULT}."
        )),
    }
}

/// True when Rust Anything's error text says a run did not answer in time.
pub fn timed_out(stderr: &[u8]) -> bool {
    String::from_utf8_lossy(stderr).contains("did not answer")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_means_the_default_and_numbers_must_be_positive() {
        assert_eq!(parse(""), Ok(DEFAULT));
        assert_eq!(parse("  "), Ok(DEFAULT));
        assert_eq!(parse(" 5 "), Ok(5));
        assert_eq!(parse("3600"), Ok(3600));
        for bad in [
            "0",
            "3601",
            "99999999999999999999",
            "-3",
            "1.5",
            "5s",
            "abc",
            "+",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse("0").unwrap_err().contains("1 to 3600"));
    }

    #[test]
    fn the_cli_wording_is_recognized() {
        assert!(timed_out(
            b"error: recorded 0 cases (1 did not answer: no-args); kept"
        ));
        assert!(!timed_out(b"error: something else"));
        assert!(!timed_out(&[0xff, 0xfe]));
    }
}
