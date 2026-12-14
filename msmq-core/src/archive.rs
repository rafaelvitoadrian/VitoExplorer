use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;

const LIMIT: usize = 64 * 1024 * 1024;
pub const MAX_PAYLOAD: usize = 12 * 1024 * 1024;
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub enum Data {
    Queue { path: String, settings: Settings },
    Messages(Vec<Message>),
    Schema(Vec<QueueDefinition>),
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct QueueDefinition {
    pub private: bool,
    pub name: String,
    pub settings: Settings,
}
pub fn validate_schema(rows: &[QueueDefinition]) -> Result<()> {
    let mut seen = HashSet::new();
    if rows.is_empty() || rows.len() > 128 {
        return Err(invalid());
    }
    for row in rows {
        mq::path(".", &row.name, row.private)?;
        if row.name.len() > 255
            || row.settings.label.encode_utf16().count() > 124
            || row.settings.label.contains('\0')
            || !seen.insert((row.private, row.name.to_ascii_lowercase()))
        {
            return Err(invalid());
        }
    }
    Ok(())
}
fn invalid() -> Error {
    Error::Refused("Arsip VE rusak, melebihi batas, atau versi salah")
}
fn encode(data: &Data) -> Result<Vec<u8>> {
    let payload = serde_json::to_vec(data).map_err(|_| invalid())?;
    if payload.len() > LIMIT {
        return Err(invalid());
    }
    let mut bytes = b"VE01".to_vec();
    bytes.extend_from_slice(&Sha256::digest(&payload));
    bytes.extend(payload);
    Ok(bytes)
}
fn decode(bytes: &[u8]) -> Result<Data> {
    if bytes.len() < 36
        || bytes.len() > LIMIT + 36
        || &bytes[..4] != b"VE01"
        || Sha256::digest(&bytes[36..])[..] != bytes[4..36]
    {
        return Err(invalid());
    }
    let data: Data = serde_json::from_slice(&bytes[36..]).map_err(|_| invalid())?;
    if let Data::Schema(rows) = &data {
        validate_schema(rows)?;
    }
    if let Data::Messages(messages) = &data {
        if messages.is_empty() || messages.len() > 1000 {
            return Err(invalid());
        }
        for m in messages {
            m.validate()?
        }
    }
    Ok(data)
}
pub fn save(path: &Path, data: &Data) -> Result<()> {
    let bytes = encode(data)?;
    let mut file = std::fs::File::create_new(path)
        .map_err(|_| Error::Refused("Pilih nama file baru yang dapat ditulis"))?;
    if file
        .write_all(&bytes)
        .and_then(|_| file.sync_all())
        .is_err()
    {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(Error::Refused("Penulisan arsip gagal"));
    }
    Ok(())
}
pub fn load(path: &Path) -> Result<Data> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take((LIMIT + 37) as u64).read_to_end(&mut bytes))
        .map_err(|_| Error::Refused("Tidak dapat membuka arsip"))?;
    decode(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binary_roundtrip_and_corruption() {
        let data = Data::Messages(vec![Message {
            body: vec![0, 255, 0],
            extension: vec![1, 2],
            ..Default::default()
        }]);
        let mut bytes = encode(&data).unwrap();
        assert_eq!(decode(&bytes).unwrap(), data);
        bytes[40] ^= 1;
        assert!(decode(&bytes).is_err());
        assert!(decode(&bytes[..8]).is_err());
    }
    #[test]
    fn queue_roundtrip() {
        let data = Data::Queue {
            path: r".\PRIVATE$\test_a".into(),
            settings: Settings {
                label: "🦀".into(),
                transactional: true,
                ..Default::default()
            },
        };
        assert_eq!(decode(&encode(&data).unwrap()).unwrap(), data);
    }
}
