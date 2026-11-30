//! Text fields of the game files are single-byte Latin-1 (the original reads and writes them with
//! the C runtime's byte strings). Names typed in the clone must be stored the same way, or the
//! original game and the clone's own readers (which decode Latin-1) show "MauÃ¡" for "Mauá".

/// Bytes up to the first NUL, one char per byte.
pub fn decode(raw: &[u8]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    raw[..end].iter().map(|&b| char::from(b)).collect()
}

/// One byte per char; chars outside Latin-1 (and NUL) become `?`.
pub fn encode(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match u32::from(c) {
            1..=0xff => c as u8,
            _ => b'?',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portuguese_names_round_trip_in_one_byte_per_char() {
        for name in [
            "Petrópolis",
            "Niterói",
            "Magé",
            "Mauá",
            "Iguaçu",
            "São João",
            "Zürich",
        ] {
            let b = encode(name);
            assert_eq!(b.len(), name.chars().count());
            assert_eq!(decode(&b), name);
        }
        assert_eq!(encode("Mauá"), b"Mau\xe1");
    }

    #[test]
    fn decode_stops_at_nul_and_encode_replaces_what_latin1_lacks() {
        assert_eq!(decode(b"Rio\0lixo"), "Rio");
        // Ł, ź and € are outside Latin-1; ó (0xF3) is inside.
        assert_eq!(encode("Łódź €"), b"?\xf3d? ?");
        assert_eq!(encode("a\0b"), b"a?b");
    }
}
