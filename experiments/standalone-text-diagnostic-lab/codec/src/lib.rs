//! Educational codec for a small, fixed-format diagnostic text record.
//!
//! Intended for exchanging harmless ASCII text between two independent virtual
//! services in an OS lab. It only converts between values and byte slices, and
//! performs no I/O of any kind.
//!
//! # Record layout (version 1)
//!
//! | Offset | Size | Field                                  |
//! |--------|------|----------------------------------------|
//! | 0      | 1    | version, always 1                      |
//! | 1      | 4    | sequence, `u32` big-endian             |
//! | 5      | 1    | text length `N`, 1 to `MAX_TEXT_LEN`   |
//! | 6      | N    | printable ASCII text, 0x20 to 0x7E     |
//!
//! A record occupies exactly `HEADER_LEN + N` bytes.
//!
//! # No authentication or integrity guarantee
//!
//! Records are plaintext with no checksum, MAC, or signature. Successful
//! decoding means only that the bytes are well formed. It does not show who
//! produced them, whether they were modified, or whether they were replayed.
//! The sequence number is plain data, and this codec does not check ordering.

#![no_std]
#![forbid(unsafe_code)]

/// The only supported format version.
pub const VERSION: u8 = 1;

/// Number of bytes before the text.
pub const HEADER_LEN: usize = 6;

/// Maximum number of text bytes in a record.
pub const MAX_TEXT_LEN: usize = 64;

/// Size of the largest record. A buffer this long fits any valid record.
pub const MAX_RECORD_LEN: usize = HEADER_LEN + MAX_TEXT_LEN;

// The text length is stored in a single byte.
const _: () = assert!(MAX_TEXT_LEN <= u8::MAX as usize);

/// A decoded record that borrows its text from the input buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record<'a> {
    /// Sequence number chosen by the sender.
    pub sequence: u32,
    /// Printable ASCII text, 1 to `MAX_TEXT_LEN` bytes when returned by `decode`.
    pub text: &'a [u8],
}

/// Reasons that encoding or decoding can fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodecError {
    /// The version byte is not `VERSION`.
    UnsupportedVersion { found: u8 },
    /// The text length is zero.
    EmptyText,
    /// The text length exceeds `MAX_TEXT_LEN`.
    TextTooLong { len: usize },
    /// A text byte is not printable ASCII. `index` is relative to the text.
    InvalidTextByte { index: usize, byte: u8 },
    /// The input ends early. `required` is the minimum length known so far.
    Truncated { required: usize, available: usize },
    /// The input continues past the end of the record.
    TrailingData { extra: usize },
    /// The output buffer cannot hold the encoded record.
    OutputTooSmall { required: usize, available: usize },
}

/// Encodes a record into the start of `out` and returns its length in bytes.
///
/// `out` is left unmodified on error. On success, bytes after the returned
/// length are left unmodified.
pub fn encode(sequence: u32, text: &[u8], out: &mut [u8]) -> Result<usize, CodecError> {
    check_text_len(text.len())?;
    check_text_bytes(text)?;

    let required = HEADER_LEN + text.len();
    if out.len() < required {
        return Err(CodecError::OutputTooSmall {
            required,
            available: out.len(),
        });
    }

    out[0] = VERSION;
    out[1..5].copy_from_slice(&sequence.to_be_bytes());
    // Lossless: the length was checked against MAX_TEXT_LEN, which fits in u8.
    out[5] = text.len() as u8;
    out[HEADER_LEN..required].copy_from_slice(text);

    Ok(required)
}

/// Decodes exactly one record that must span all of `input`.
///
/// Checks run in this order: version, header size, text length, total size,
/// text bytes. The version comes first because other versions could use a
/// different layout.
///
/// Success does not imply authenticity or integrity. See the crate docs.
pub fn decode(input: &[u8]) -> Result<Record<'_>, CodecError> {
    match input.first() {
        Some(&VERSION) => {}
        Some(&found) => return Err(CodecError::UnsupportedVersion { found }),
        None => {
            return Err(CodecError::Truncated {
                required: HEADER_LEN,
                available: 0,
            })
        }
    }

    if input.len() < HEADER_LEN {
        return Err(CodecError::Truncated {
            required: HEADER_LEN,
            available: input.len(),
        });
    }

    let (header, text) = input.split_at(HEADER_LEN);
    let sequence = u32::from_be_bytes([header[1], header[2], header[3], header[4]]);
    let text_len = usize::from(header[5]);
    check_text_len(text_len)?;

    if text.len() < text_len {
        return Err(CodecError::Truncated {
            required: HEADER_LEN + text_len,
            available: input.len(),
        });
    }
    if text.len() > text_len {
        return Err(CodecError::TrailingData {
            extra: text.len() - text_len,
        });
    }

    check_text_bytes(text)?;

    Ok(Record { sequence, text })
}

fn check_text_len(len: usize) -> Result<(), CodecError> {
    if len == 0 {
        return Err(CodecError::EmptyText);
    }
    if len > MAX_TEXT_LEN {
        return Err(CodecError::TextTooLong { len });
    }
    Ok(())
}

fn check_text_bytes(text: &[u8]) -> Result<(), CodecError> {
    for (index, &byte) in text.iter().enumerate() {
        if !matches!(byte, 0x20..=0x7E) {
            return Err(CodecError::InvalidTextByte { index, byte });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid record: sequence 0x01020304, text "OK".
    const SAMPLE: [u8; 8] = [1, 1, 2, 3, 4, 2, b'O', b'K'];

    #[test]
    fn encodes_documented_layout() {
        let mut out = [0u8; MAX_RECORD_LEN];
        let len = encode(0x0102_0304, b"OK", &mut out).unwrap();
        assert_eq!(&out[..len], &SAMPLE);
    }

    #[test]
    fn roundtrips_sequence_values() {
        let text = b"virtual service A: ready";
        for sequence in [0, 1, 0x0102_0304, u32::MAX] {
            let mut out = [0u8; MAX_RECORD_LEN];
            let len = encode(sequence, text, &mut out).unwrap();
            assert_eq!(decode(&out[..len]), Ok(Record { sequence, text }));
        }
    }

    #[test]
    fn roundtrips_every_valid_text_length() {
        let source = [b'x'; MAX_TEXT_LEN];
        for text_len in 1..=MAX_TEXT_LEN {
            let text = &source[..text_len];
            let mut out = [0u8; MAX_RECORD_LEN];
            let len = encode(7, text, &mut out).unwrap();
            assert_eq!(len, HEADER_LEN + text_len);
            assert_eq!(decode(&out[..len]), Ok(Record { sequence: 7, text }));
        }
    }

    #[test]
    fn rejects_zero_length_text() {
        let mut out = [0u8; MAX_RECORD_LEN];
        assert_eq!(encode(0, b"", &mut out), Err(CodecError::EmptyText));
        assert_eq!(decode(&[VERSION, 0, 0, 0, 0, 0]), Err(CodecError::EmptyText));
    }

    #[test]
    fn rejects_overlong_text() {
        let len = MAX_TEXT_LEN + 1;
        let expected = CodecError::TextTooLong { len };

        let mut out = [0u8; MAX_RECORD_LEN + 1];
        assert_eq!(encode(0, &[b'x'; MAX_TEXT_LEN + 1], &mut out), Err(expected));

        let mut input = [b'x'; MAX_RECORD_LEN + 1];
        input[..HEADER_LEN].copy_from_slice(&[VERSION, 0, 0, 0, 0, len as u8]);
        assert_eq!(decode(&input), Err(expected));
    }

    #[test]
    fn rejects_every_other_version() {
        for found in (0..=u8::MAX).filter(|&version| version != VERSION) {
            let mut input = SAMPLE;
            input[0] = found;
            let expected = Err(CodecError::UnsupportedVersion { found });
            assert_eq!(decode(&input), expected);
            // The version is reported even when the rest is missing.
            assert_eq!(decode(&input[..1]), expected);
        }
    }

    #[test]
    fn rejects_every_truncated_prefix() {
        for available in 0..SAMPLE.len() {
            let required = if available < HEADER_LEN {
                HEADER_LEN
            } else {
                SAMPLE.len()
            };
            assert_eq!(
                decode(&SAMPLE[..available]),
                Err(CodecError::Truncated {
                    required,
                    available
                })
            );
        }
    }

    #[test]
    fn rejects_trailing_data() {
        let mut input = [0u8; SAMPLE.len() + 3];
        input[..SAMPLE.len()].copy_from_slice(&SAMPLE);
        for extra in 1..=3 {
            assert_eq!(
                decode(&input[..SAMPLE.len() + extra]),
                Err(CodecError::TrailingData { extra })
            );
        }
    }

    #[test]
    fn rejects_corrupted_length_field() {
        let mut input = SAMPLE;

        input[5] = 3;
        assert_eq!(
            decode(&input),
            Err(CodecError::Truncated {
                required: 9,
                available: 8
            })
        );

        input[5] = 1;
        assert_eq!(decode(&input), Err(CodecError::TrailingData { extra: 1 }));
    }

    #[test]
    fn accepts_only_printable_ascii() {
        for byte in 0..=u8::MAX {
            let text = [byte];
            let input = [VERSION, 0, 0, 0, 0, 1, byte];
            let mut out = [0u8; MAX_RECORD_LEN];

            if (0x20..=0x7E).contains(&byte) {
                assert_eq!(encode(0, &text, &mut out), Ok(input.len()));
                assert_eq!(
                    decode(&input),
                    Ok(Record {
                        sequence: 0,
                        text: &text
                    })
                );
            } else {
                let expected = CodecError::InvalidTextByte { index: 0, byte };
                assert_eq!(encode(0, &text, &mut out), Err(expected));
                assert_eq!(decode(&input), Err(expected));
            }
        }
    }

    #[test]
    fn reports_index_of_first_invalid_byte() {
        let expected = CodecError::InvalidTextByte {
            index: 2,
            byte: b'\n',
        };
        let mut out = [0u8; MAX_RECORD_LEN];
        assert_eq!(encode(0, b"ab\n\0", &mut out), Err(expected));
        assert_eq!(
            decode(&[VERSION, 0, 0, 0, 0, 4, b'a', b'b', b'\n', 0]),
            Err(expected)
        );
    }

    #[test]
    fn enforces_output_capacity() {
        let mut exact = [0u8; SAMPLE.len()];
        assert_eq!(encode(0x0102_0304, b"OK", &mut exact), Ok(SAMPLE.len()));
        assert_eq!(exact, SAMPLE);

        let mut storage = [0xAA; SAMPLE.len()];
        for available in 0..SAMPLE.len() {
            assert_eq!(
                encode(0x0102_0304, b"OK", &mut storage[..available]),
                Err(CodecError::OutputTooSmall {
                    required: SAMPLE.len(),
                    available
                })
            );
        }
        // Failed calls must not write anything.
        assert_eq!(storage, [0xAA; SAMPLE.len()]);
    }

    #[test]
    fn leaves_unused_output_untouched() {
        let mut out = [0xAA; MAX_RECORD_LEN];
        let len = encode(1, b"OK", &mut out).unwrap();
        assert!(out[len..].iter().all(|&byte| byte == 0xAA));
    }

    /// Documents a limitation: well-formed modifications are not detected,
    /// because the format has no authentication or integrity protection.
    #[test]
    fn plaintext_modification_is_not_detected() {
        let mut input = SAMPLE;
        input[4] = 9; // Alters the sequence number.
        input[6] = b'N'; // Alters the text from "OK" to "NK".
        assert_eq!(
            decode(&input),
            Ok(Record {
                sequence: 0x0102_0309,
                text: b"NK"
            })
        );
    }
}
