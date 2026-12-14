//! Lossless body transport. Keep spreadsheet formulas inert even for untrusted labels.
use crate::{Error, Message, Result, archive::MAX_PAYLOAD, grid::hex};
use std::{
    io::{Read, Write},
    path::Path,
};
const MAX_CSV: usize = 32 * 1024 * 1024;
const COLUMNS: [&str; 8] = [
    "Label",
    "Priority",
    "Delivery",
    "BodyType",
    "AppSpecific",
    "CorrelationId",
    "BodyHex",
    "ExtensionHex",
];
fn invalid() -> Error {
    Error::Refused("Invalid CSV, unsupported data or size limit exceeded")
}
fn safe(s: &str) -> String {
    if s.trim_start().starts_with(['=', '+', '-', '@', '\'']) || s.starts_with(['\t', '\r', '\n']) {
        format!("'{s}")
    } else {
        s.into()
    }
}
fn unhex(s: &str) -> Result<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() || s.len() > 8 * 1024 * 1024 {
        return Err(invalid());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| invalid()))
        .collect()
}
pub fn read(path: &Path, max: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take((max + 1) as u64).read_to_end(&mut bytes))
        .map_err(|_| Error::Refused("Cannot read file"))?;
    if bytes.len() > max {
        return Err(Error::Refused("File too large"));
    }
    Ok(bytes)
}
pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    let mut f = std::fs::File::create_new(path)
        .map_err(|_| Error::Refused("Choose a new writable filename"))?;
    f.write_all(data)
        .and_then(|_| f.sync_all())
        .map_err(|_| Error::Refused("Write failed, file may be incomplete"))
}
pub fn export(messages: &[Message]) -> Result<Vec<u8>> {
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record(COLUMNS).map_err(|_| invalid())?;
    let mut size = 0;
    for m in messages {
        size += m.body.len() + m.extension.len();
        if size > MAX_PAYLOAD {
            return Err(invalid());
        }
        let h = &m.header;
        w.write_record([
            safe(&h.label),
            h.priority.to_string(),
            h.delivery.to_string(),
            h.body_type.to_string(),
            h.app_specific.to_string(),
            format!("0x{}", hex(&h.correlation)),
            format!("0x{}", hex(&m.body)),
            format!("0x{}", hex(&m.extension)),
        ])
        .map_err(|_| invalid())?;
    }
    w.into_inner().map_err(|_| invalid())
}
pub fn import(path: &Path) -> Result<Vec<Message>> {
    parse(&read(path, MAX_CSV)?)
}
fn parse(bytes: &[u8]) -> Result<Vec<Message>> {
    let mut r = csv::Reader::from_reader(bytes);
    let header = r.headers().map_err(|_| invalid())?;
    let label_first = header.iter().eq(["Label", "Body"]);
    let body_first = header.iter().eq(["Body", "Label"]);
    if !label_first && !body_first && !header.iter().eq(COLUMNS) {
        return Err(invalid());
    }
    if label_first || body_first {
        let (label, body) = if label_first { (0, 1) } else { (1, 0) };
        let mut messages = Vec::new();
        let mut total = 0;
        for record in r.records() {
            let row = record.map_err(|_| invalid())?;
            total += row[body].len();
            if messages.len() >= 1000 || total > MAX_PAYLOAD {
                return Err(invalid());
            }
            let message = Message {
                header: crate::Header {
                    label: row[label].into(),
                    priority: 3,
                    delivery: 1,
                    ..Default::default()
                },
                body: row[body].as_bytes().to_vec(),
                ..Default::default()
            };
            message.validate()?;
            messages.push(message);
        }
        if messages.is_empty() {
            return Err(invalid());
        }
        return Ok(messages);
    }
    let mut result = vec![];
    let mut total = 0;
    for row in r.records() {
        let row = row.map_err(|_| invalid())?;
        if result.len() >= 1000 {
            return Err(invalid());
        }
        let bin = |i: usize| unhex(row[i].strip_prefix("0x").ok_or_else(invalid)?);
        let mut m = Message {
            body: bin(6)?,
            extension: bin(7)?,
            ..Default::default()
        };
        total += m.body.len() + m.extension.len();
        if total > MAX_PAYLOAD {
            return Err(invalid());
        }
        m.header.label = row[0].strip_prefix('\'').unwrap_or(&row[0]).into();
        m.header.priority = row[1].parse().map_err(|_| invalid())?;
        m.header.delivery = row[2].parse().map_err(|_| invalid())?;
        m.header.body_type = row[3].parse().map_err(|_| invalid())?;
        m.header.app_specific = row[4].parse().map_err(|_| invalid())?;
        m.header.correlation = bin(5)?.try_into().map_err(|_| invalid())?;
        m.validate()?;
        result.push(m)
    }
    if result.is_empty() {
        return Err(invalid());
    }
    Ok(result)
}
pub fn queues(rows: &[(String, Option<(u32, u32)>)]) -> Result<Vec<u8>> {
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record(["Name", "Messages", "Bytes"])
        .map_err(|_| invalid())?;
    for (name, stats) in rows {
        w.write_record([
            safe(name),
            stats.map(|s| s.0.to_string()).unwrap_or_default(),
            stats.map(|s| s.1.to_string()).unwrap_or_default(),
        ])
        .map_err(|_| invalid())?;
    }
    w.into_inner().map_err(|_| invalid())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_explicit_text_csv_without_reinterpreting_bytes() {
        let rows = parse("Label,Body\r\nTag,\"satu, 日本\r\ndua\"\r\n".as_bytes()).unwrap();
        assert_eq!(rows[0].header.label, "Tag");
        assert_eq!(rows[0].body, "satu, 日本\r\ndua".as_bytes());
        assert!(parse(b"Label,Body,Unknown\na,b,c").is_err());
    }
    #[test]
    fn binary_csv_roundtrip() {
        let mut m = Message {
            body: vec![0, 255, 37],
            extension: vec![99],
            ..Default::default()
        };
        m.header.label = " =SUM(2,3) 日本".into();
        let bytes = export(std::slice::from_ref(&m)).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("' =SUM"));
        assert_eq!(parse(&bytes).unwrap(), [m]);
        assert!(parse(&bytes[..bytes.len() - 2]).is_err());
        assert!(parse(b"bad,header").is_err());
    }
}
