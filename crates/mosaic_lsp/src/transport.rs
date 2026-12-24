//! Messages as they travel: a header with the length, and JSON.

use std::io::{self, BufRead, Write};

use mosaic_base::json::Json;

/// The longest message that is accepted. Whoever says that more is coming has lost the thread.
const LONGEST: usize = 1 << 30;

/// Reads one message. `None` at the end of the input.
///
/// Text that isn't JSON gives an error of the kind [`io::ErrorKind::InvalidData`], after which reading can go on. After any
/// other error it can't.
pub fn read(input: &mut impl BufRead) -> io::Result<Option<Json>> {
    let mut length = None;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let header = line.trim_end_matches(['\r', '\n']);
        if header.is_empty() {
            if length.is_some() {
                break;
            }
            // Blank lines between messages do no harm.
            continue;
        }
        let (name, value) = header.split_once(':').unwrap_or((header, ""));
        if name.trim().eq_ignore_ascii_case("content-length") {
            length = value.trim().parse::<usize>().ok().filter(|n| *n <= LONGEST);
            if length.is_none() {
                let problem = format!("`{header}` isn't a length");
                return Err(io::Error::other(problem));
            }
        }
    }
    let mut body = vec![0; length.unwrap_or(0)];
    input.read_exact(&mut body)?;
    let invalid = |problem: String| io::Error::new(io::ErrorKind::InvalidData, problem);
    let text = std::str::from_utf8(&body).map_err(|error| invalid(error.to_string()))?;
    Json::parse(text).map(Some).map_err(invalid)
}

/// Writes one message.
pub fn write(output: &mut impl Write, message: &Json) -> io::Result<()> {
    let text = message.to_string();
    write!(output, "Content-Length: {}\r\n\r\n{text}", text.len())?;
    output.flush()
}

#[cfg(test)]
mod tests {
    use mosaic_base::obj;

    use super::*;

    #[test]
    fn there_and_back() {
        let message = obj! { "id" => 1, "text" => "größer 😀\n" };
        let mut bytes = Vec::new();
        write(&mut bytes, &message).unwrap();
        write(&mut bytes, &Json::Null).unwrap();
        let mut input = &bytes[..];
        assert_eq!(read(&mut input).unwrap(), Some(message));
        assert_eq!(read(&mut input).unwrap(), Some(Json::Null));
        assert_eq!(read(&mut input).unwrap(), None);
    }

    #[test]
    fn other_headers_and_mistakes() {
        let mut input =
            "Content-Type: x; charset=utf-8\r\ncontent-length:  2 \r\n\r\n[]".as_bytes();
        assert_eq!(read(&mut input).unwrap(), Some(Json::Arr(Vec::new())));
        let mut input = "Content-Length: 3\r\n\r\n{,}Content-Length: 4\r\n\r\ntrue".as_bytes();
        let error = read(&mut input).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(read(&mut input).unwrap(), Some(Json::Bool(true)));
        for broken in [
            "Content-Length: x\r\n\r\n{}",
            "Content-Length: 99999999999999\r\n\r\n{}",
            "Content-Length: 10\r\n\r\n{}",
        ] {
            let error = read(&mut broken.as_bytes()).unwrap_err();
            assert_ne!(error.kind(), io::ErrorKind::InvalidData, "{broken}");
        }
    }
}
