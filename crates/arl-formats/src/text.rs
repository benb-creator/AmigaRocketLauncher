//! Text decoding: UTF-8, ISO-8859-1 (the Amiga's character set), CP437 (DOS texts, ZIP names).

/// The character encoding of a text or a name found in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Encoding {
    Utf8,
    /// ISO-8859-1, used by the Amiga.
    Latin1,
    /// The IBM PC character set of DOS texts and of ZIP names without the UTF-8 flag.
    Cp437,
}

impl Encoding {
    /// The encoding a text most likely has: UTF-8 when it is valid UTF-8 (a sequence cut off at
    /// the end is allowed), else CP437 when its high bytes look like DOS (accented letters in
    /// 0x80–0x9F, runs of box drawing), else ISO-8859-1.
    pub fn of(bytes: &[u8]) -> Encoding {
        match std::str::from_utf8(bytes) {
            Ok(_) => return Encoding::Utf8,
            Err(error) if error.error_len().is_none() => return Encoding::Utf8,
            Err(_) => {}
        }
        // ISO-8859-1 texts have no C1 controls (0x9B is the Amiga's CSI, used in ANSI colour
        // codes); their accented letters are 0xC0–0xFF next to ASCII letters. DOS texts have
        // their accented letters in 0x80–0x9F and line drawing in 0xB0–0xDF.
        let box_drawing = |b: u8| (0xB0..=0xDF).contains(&b);
        let (mut dos, mut amiga) = (0, 0);
        for (i, &b) in bytes.iter().enumerate() {
            let before = if i > 0 { bytes[i - 1] } else { b' ' };
            let after = bytes.get(i + 1).copied().unwrap_or(b' ');
            match b {
                0x80..=0x9F if b != 0x9B => dos += 2,
                0xB0..=0xDF if box_drawing(before) || box_drawing(after) => dos += 1,
                0xC0..=0xFF
                    if before.is_ascii_alphabetic() || after.is_ascii_alphabetic() || b >= 0xE0 =>
                {
                    amiga += 1
                }
                _ => {}
            }
        }
        if dos > amiga {
            Encoding::Cp437
        } else {
            Encoding::Latin1
        }
    }

    /// The encoding of a name written by Amiga tools (LHA, ISO 9660): UTF-8 when the bytes are
    /// valid UTF-8, else ISO-8859-1.
    pub fn of_name(bytes: &[u8]) -> Encoding {
        match std::str::from_utf8(bytes) {
            Ok(_) => Encoding::Utf8,
            Err(_) => Encoding::Latin1,
        }
    }

    /// The text of `bytes`. UTF-8 drops a byte order mark and replaces invalid sequences.
    pub fn decode(self, bytes: &[u8]) -> String {
        match self {
            Encoding::Utf8 => {
                let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
                String::from_utf8_lossy(bytes).into_owned()
            }
            Encoding::Latin1 => bytes.iter().map(|&b| char::from(b)).collect(),
            Encoding::Cp437 => {
                // The upper half of code page 437; the lower half is ASCII (its control codes
                // are kept as controls, not shown as the PC's symbols).
                const HIGH: [char; 128] = [
                    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å',
                    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ',
                    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»',
                    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐',
                    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧',
                    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀',
                    'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩',
                    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■',
                    '\u{A0}',
                ];
                bytes
                    .iter()
                    .map(|&b| match b {
                        0..=0x7F => char::from(b),
                        _ => HIGH[usize::from(b - 0x80)],
                    })
                    .collect()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_is_recognised_also_when_cut_off() {
        let text = "Grüße aus Köln".as_bytes();
        assert_eq!(Encoding::of(text), Encoding::Utf8);
        // "ö" cut in half at the end of a head.
        assert_eq!(Encoding::of(&text[..text.len() - 4]), Encoding::Utf8);
        assert_eq!(Encoding::of(b"plain ASCII"), Encoding::Utf8);
        assert_eq!(
            Encoding::Utf8.decode(b"\xEF\xBB\xBFReadMe\xFF"),
            "ReadMe\u{FFFD}"
        );
    }

    #[test]
    fn names_are_utf8_or_latin1() {
        assert_eq!(Encoding::of_name("Späß".as_bytes()), Encoding::Utf8);
        // A cut-off sequence and C1 bytes do not make a name UTF-8 or CP437.
        assert_eq!(Encoding::of_name(b"Spa\xC3"), Encoding::Latin1);
        assert_eq!(Encoding::of_name(b"Gr\x81\xE1e"), Encoding::Latin1);
    }

    #[test]
    fn amiga_text_is_latin1() {
        let text = b"Gr\xFC\xDFe aus K\xF6ln, \xC4rger mit dem \x9B1mDiskettenlaufwerk\x9B0m";
        assert_eq!(Encoding::of(text), Encoding::Latin1);
        let decoded = Encoding::Latin1.decode(text);
        assert!(decoded.starts_with("Grüße aus Köln, Ärger"));
    }

    #[test]
    fn dos_text_is_cp437() {
        // "Grüße" and a box in code page 437.
        let text = b"Gr\x81\xE1e\r\n\xC9\xCD\xCD\xCD\xBB\r\n\xBA Hi \xBA\r\n\xC8\xCD\xCD\xCD\xBC";
        assert_eq!(Encoding::of(text), Encoding::Cp437);
        let decoded = Encoding::Cp437.decode(text);
        assert!(decoded.starts_with("Grüße\r\n╔═══╗"));
        assert!(decoded.contains("║ Hi ║"));
    }

    #[test]
    fn every_byte_decodes_to_one_character() {
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(Encoding::Cp437.decode(&all).chars().count(), 256);
        assert_eq!(Encoding::Latin1.decode(&all).chars().count(), 256);
        assert_eq!(Encoding::Cp437.decode(&[0xFE, 0xFF]), "■\u{A0}");
        assert_eq!(Encoding::Latin1.decode(&[0xE9]), "é");
    }
}
