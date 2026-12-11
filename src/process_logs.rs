use std::io::{self, BufRead};

/// Keep draining the pipe even when a Windows child emits non-UTF-8 text.
pub fn lines(mut reader: impl BufRead) -> impl Iterator<Item = String> {
    std::iter::from_fn(move || {
        let mut bytes = Vec::new();
        loop {
            match reader.read_until(b'\n', &mut bytes) {
                Ok(0) => return None,
                Ok(_) => {
                    while matches!(bytes.last(), Some(b'\n' | b'\r')) { bytes.pop(); }
                    return Some(String::from_utf8_lossy(&bytes).into_owned());
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_utf8_does_not_close_the_pipe() {
        let input = &b"first\r\ninvalid: \xff\nlast\n"[..];
        let output: Vec<_> = lines(input).collect();
        assert_eq!(output, ["first", "invalid: \u{fffd}", "last"]);
    }
    #[test]
    fn preserves_utf8_and_final_unterminated_line() {
        assert_eq!(lines("ação\nfinal".as_bytes()).collect::<Vec<_>>(), ["ação", "final"]);
    }
}
