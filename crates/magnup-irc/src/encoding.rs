//! Text encoding for IRC lines.
//!
//! IRC has no encoding negotiation. Modern clients send UTF-8, but on older Turkish
//! networks many clients still send Windows-1254 (a superset of ISO-8859-9). We decode
//! each line as UTF-8 first and fall back to Windows-1254 so that "ğ, ş, ı" never show
//! up as replacement characters.

use crate::config::Encoding;

/// Decodes one raw line (without CRLF).
pub fn decode_line(bytes: &[u8], preferred: Encoding) -> String {
    match preferred {
        Encoding::Utf8 => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_string(),
            Err(_) => decode_turkish(bytes),
        },
        Encoding::Turkish => decode_turkish(bytes),
    }
}

/// Encodes one outgoing line (without CRLF).
pub fn encode_line(line: &str, preferred: Encoding) -> Vec<u8> {
    match preferred {
        Encoding::Utf8 => line.as_bytes().to_vec(),
        Encoding::Turkish => {
            let (bytes, _, _) = encoding_rs::WINDOWS_1254.encode(line);
            bytes.into_owned()
        }
    }
}

fn decode_turkish(bytes: &[u8]) -> String {
    let (text, _, _) = encoding_rs::WINDOWS_1254.decode(bytes);
    text.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_passes_through() {
        let s = "PRIVMSG #genel :Günaydın şeker ığdır";
        assert_eq!(decode_line(s.as_bytes(), Encoding::Utf8), s);
    }

    #[test]
    fn falls_back_to_windows_1254() {
        // "ğüşıöç" in Windows-1254
        let bytes = [0xF0, 0xFC, 0xFE, 0xFD, 0xF6, 0xE7];
        assert_eq!(decode_line(&bytes, Encoding::Utf8), "ğüşıöç");
    }

    #[test]
    fn encodes_turkish() {
        assert_eq!(encode_line("ğış", Encoding::Turkish), vec![0xF0, 0xFD, 0xFE]);
        assert_eq!(encode_line("ğış", Encoding::Utf8), "ğış".as_bytes());
    }
}
