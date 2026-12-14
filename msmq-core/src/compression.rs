use crate::{Error, Result};
use flate2::read::{DeflateDecoder, DeflateEncoder, GzDecoder, GzEncoder};
use std::{borrow::Cow, io::Read};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Compression {
    #[default]
    None,
    GZip,
    Deflate,
}
fn bounded(reader: impl Read) -> Result<Vec<u8>> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut out = vec![];
    reader
        .take(LIMIT + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::Refused("Invalid compressed body"))?;
    if out.len() as u64 > LIMIT {
        return Err(Error::Refused("Expanded body exceeds 4 MiB"));
    }
    Ok(out)
}
impl Compression {
    pub fn decode(self, bytes: &[u8]) -> Result<Cow<'_, [u8]>> {
        match self {
            Self::None => Ok(Cow::Borrowed(bytes)),
            Self::GZip => bounded(GzDecoder::new(bytes)).map(Cow::Owned),
            Self::Deflate => bounded(DeflateDecoder::new(bytes)).map(Cow::Owned),
        }
    }
    pub fn encode(self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        if bytes.len() > 4 * 1024 * 1024 {
            return Err(Error::Refused("Body exceeds 4 MiB"));
        }
        match self {
            Self::None => Ok(bytes),
            Self::GZip => bounded(GzEncoder::new(
                bytes.as_slice(),
                flate2::Compression::fast(),
            )),
            Self::Deflate => bounded(DeflateEncoder::new(
                bytes.as_slice(),
                flate2::Compression::fast(),
            )),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_bounded_decompression() {
        let data = "pesan 日本".repeat(80).into_bytes();
        for mode in [Compression::GZip, Compression::Deflate] {
            let compressed = mode.encode(data.clone()).unwrap();
            assert_eq!(mode.decode(&compressed).unwrap(), data);
        }
        assert!(Compression::GZip.decode(b"bad data").is_err());
        let raw = vec![1; 4 * 1024 * 1024 + 1];
        let compressed =
            bounded(GzEncoder::new(raw.as_slice(), flate2::Compression::fast())).unwrap();
        assert!(Compression::GZip.decode(&compressed).is_err());
    }
}
