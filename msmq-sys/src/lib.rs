#![deny(unsafe_op_in_unsafe_fn)]

use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::*;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Moved {0} messages before a failure: {1}")]
    PartialMove(usize, String),
    #[error("MSMQ: {0} ({1:#010x})")]
    Native(String, i32),
    #[error("{0}")]
    Invalid(&'static str),
    #[error("Commit belum pasti. Periksa kedua queue sebelum mencoba lagi. {0}")]
    Uncertain(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Settings {
    pub label: String,
    pub transactional: bool,
    pub quota_kb: u32,
    pub journal: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub journal_quota_kb: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct Key {
    pub lookup: u64,
    pub id: [u8; 20],
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Header {
    pub key: Key,
    pub label: String,
    pub size: u32,
    pub extension_size: u32,
    pub sent: u32,
    pub arrived: u32,
    pub priority: u8,
    pub delivery: u8,
    pub body_type: u32,
    pub app_specific: u32,
    pub correlation: [u8; 20],
    pub class: u16,
    pub source_machine: String,
    pub destination: String,
    pub transaction_id: [u8; 20],
    pub acknowledge: u8,
    pub journal: u8,
    pub time_to_reach_queue: u32,
    pub time_to_be_received: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Message {
    pub header: Header,
    pub body: Vec<u8>,
    pub extension: Vec<u8>,
}
impl Message {
    pub fn validate(&self) -> Result<()> {
        if self.header.label.encode_utf16().count() > 249 || self.header.label.contains('\0') {
            return Err(Error::Invalid(
                "Label tidak valid atau melebihi 249 unit UTF-16",
            ));
        }
        if self.header.priority > 7
            || self.header.delivery > 1
            || self.body.len().saturating_add(self.extension.len()) > 4 * 1024 * 1024
        {
            return Err(Error::Invalid(
                "Prioritas, delivery, atau ukuran pesan di luar batas",
            ));
        }
        Ok(())
    }
}

pub fn path(host: &str, name: &str, private: bool) -> Result<String> {
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        || name.trim().is_empty()
        || name.contains(['\\', '/', ';', ':', '\0'])
        || name.chars().any(char::is_control)
        || name.eq_ignore_ascii_case("private$")
        || name.eq_ignore_ascii_case("system$")
    {
        return Err(Error::Invalid("Nama host atau queue tidak valid"));
    }
    Ok(format!(
        "{host}\\{}{name}",
        if private { "PRIVATE$\\" } else { "" }
    ))
}
pub fn subqueue_name(name: &str) -> Result<&str> {
    if name.trim().is_empty()
        || name.encode_utf16().count() > 32
        || name.contains(['\\', '/', ';', ':', ',', '=', '*', '?'])
        || name.chars().any(char::is_control)
        || ["JOURNAL", "DEADLETTER", "DEADXACT"]
            .iter()
            .any(|s| name.eq_ignore_ascii_case(s))
    {
        return Err(Error::Invalid(
            "Use a valid subqueue name of 1–32 UTF-16 units",
        ));
    }
    Ok(name)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_embedded_paths() {
        for name in ["", "a\\b", "q;JOURNAL", "a\0b", "SYSTEM$"] {
            assert!(path(".", name, true).is_err());
        }
        assert_eq!(
            path(".", "test_漢字", true).unwrap(),
            r".\PRIVATE$\test_漢字"
        );
    }
    #[test]
    fn limits_bytes_and_utf16() {
        let mut msg = Message::default();
        msg.header.label = "🦀".repeat(124);
        assert!(msg.validate().is_ok());
        msg.header.label.push('🦀');
        assert!(msg.validate().is_err());
        msg.header.label.clear();
        msg.body.resize(4194305, 0);
        assert!(msg.validate().is_err());
    }
}
