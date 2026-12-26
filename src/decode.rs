//! Ubah byte keluaran program menjadi teks, sedikit demi sedikit.
//! UTF-8 dibaca apa adanya; byte lain dibaca dengan halaman kode konsol lama.

use crate::win::decode_oem;

#[derive(Default)]
pub struct Decoder {
    pending: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let data = std::mem::take(&mut self.pending);
        let mut rest = &data[..];
        let mut out = String::with_capacity(rest.len());
        loop {
            match std::str::from_utf8(rest) {
                Ok(s) => {
                    out.push_str(s);
                    return out;
                }
                Err(e) => {
                    let (good, bad) = rest.split_at(e.valid_up_to());
                    out.push_str(std::str::from_utf8(good).unwrap_or_default());
                    match e.error_len() {
                        // Huruf yang terpotong: tunggu potongan berikutnya.
                        None => {
                            self.pending = bad.to_vec();
                            return out;
                        }
                        Some(n) => {
                            out.push_str(&decode_oem(&bad[..n]));
                            rest = &bad[n..];
                        }
                    }
                }
            }
        }
    }

    pub fn finish(&mut self) -> String {
        decode_oem(&std::mem::take(&mut self.pending))
    }
}

/// Isi file teks utuh: UTF-16 dengan penanda, UTF-8, atau halaman kode lama.
pub fn decode_file(bytes: &[u8]) -> String {
    let utf16 = |b: &[u8], join: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = b.chunks_exact(2).map(|p| join([p[0], p[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => {
            let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            let mut d = Decoder::default();
            let mut s = d.push(body);
            s.push_str(&d.finish());
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huruf_terpotong_disambung() {
        let mut d = Decoder::default();
        let b = "é→".as_bytes();
        let mut s = String::new();
        for x in b {
            s.push_str(&d.push(&[*x]));
        }
        assert_eq!(s, "é→");
    }

    #[test]
    fn byte_bukan_utf8_tetap_terbaca() {
        let mut d = Decoder::default();
        let s = d.push(b"a\xFFb");
        assert!(s.starts_with('a') && s.ends_with('b') && s.chars().count() == 3);
    }

    #[test]
    fn file_utf16() {
        assert_eq!(decode_file(&[0xFF, 0xFE, b'H', 0, b'i', 0]), "Hi");
        assert_eq!(decode_file("\u{feff}Halo".as_bytes()), "Halo");
    }
}
