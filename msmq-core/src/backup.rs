//! Streaming message backups. A valid footer covers the count and every record.
use crate::{Error, Message, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{BufReader, BufWriter, Read, Seek, Write},
    path::{Path, PathBuf},
};

const MAGIC: &[u8; 4] = b"VE02";
const MAX_RECORD: usize = 20 * 1024 * 1024;
fn invalid() -> Error {
    Error::Refused("Truncated, changed or invalid VE message backup")
}
fn io_error(_: std::io::Error) -> Error {
    Error::Refused("Cannot read or write backup file")
}

pub struct Writer {
    file: BufWriter<File>,
    count: u64,
    hash: Sha256,
}
impl Writer {
    pub fn create(path: &Path) -> Result<Self> {
        let mut file = BufWriter::new(File::create_new(path).map_err(io_error)?);
        file.write_all(MAGIC).map_err(io_error)?;
        Ok(Self {
            file,
            count: 0,
            hash: Sha256::new(),
        })
    }
    pub fn append(&mut self, message: &Message) -> Result<()> {
        message.validate()?;
        let record = serde_json::to_vec(message).map_err(|_| invalid())?;
        if record.len() > MAX_RECORD {
            return Err(invalid());
        }
        let size = (record.len() as u32).to_le_bytes();
        self.file
            .write_all(&size)
            .and_then(|_| self.file.write_all(&record))
            .map_err(io_error)?;
        self.hash.update(size);
        self.hash.update(record);
        self.count += 1;
        Ok(())
    }
    pub fn finish(mut self) -> Result<u64> {
        self.file
            .write_all(&0u32.to_le_bytes())
            .and_then(|_| self.file.write_all(&self.count.to_le_bytes()))
            .and_then(|_| self.file.write_all(&self.hash.finalize()))
            .and_then(|_| self.file.flush())
            .and_then(|_| self.file.get_ref().sync_all())
            .map_err(io_error)?;
        Ok(self.count)
    }
}

#[derive(Clone, Debug)]
pub struct Backup {
    path: PathBuf,
    count: u64,
    digest: [u8; 32],
}
impl Backup {
    pub fn inspect(path: &Path) -> Result<Self> {
        let mut reader = open(path)?;
        let (count, digest) = scan(&mut reader, |_| Ok(()))?;
        Ok(Self {
            path: path.to_owned(),
            count,
            digest,
        })
    }
    pub fn count(&self) -> u64 {
        self.count
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn restore(&self, send: impl FnMut(Message) -> Result<()>) -> Result<()> {
        // On Windows the same file handle denies writes/deletion throughout both passes.
        let mut reader = open(&self.path)?;
        if scan(&mut reader, |_| Ok(()))? != (self.count, self.digest) {
            return Err(invalid());
        }
        reader.rewind().map_err(io_error)?;
        scan(&mut reader, send)?;
        Ok(())
    }
}
fn open(path: &Path) -> Result<BufReader<File>> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1); // FILE_SHARE_READ
    }
    Ok(BufReader::new(options.open(path).map_err(io_error)?))
}
fn read<const N: usize>(reader: &mut impl Read) -> Result<[u8; N]> {
    let mut buf = [0; N];
    reader.read_exact(&mut buf).map_err(|_| invalid())?;
    Ok(buf)
}
fn scan(
    reader: &mut impl Read,
    mut visit: impl FnMut(Message) -> Result<()>,
) -> Result<(u64, [u8; 32])> {
    if &read::<4>(reader)? != MAGIC {
        return Err(invalid());
    }
    let mut hash = Sha256::new();
    let mut count = 0;
    loop {
        let size = read::<4>(reader)?;
        let n = u32::from_le_bytes(size) as usize;
        if n == 0 {
            break;
        }
        if n > MAX_RECORD {
            return Err(invalid());
        }
        let mut payload = vec![0; n];
        reader.read_exact(&mut payload).map_err(|_| invalid())?;
        hash.update(size);
        hash.update(&payload);
        let msg: Message = serde_json::from_slice(&payload).map_err(|_| invalid())?;
        msg.validate()?;
        visit(msg)?;
        count += 1;
    }
    let digest: [u8; 32] = hash.finalize().into();
    if u64::from_le_bytes(read(reader)?) != count
        || read::<32>(reader)? != digest
        || reader.read(&mut [0]).map_err(io_error)? != 0
    {
        return Err(invalid());
    }
    Ok((count, digest))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verifies_completed_file_before_first_send() {
        let path = std::env::temp_dir().join(format!(
            "test_ve_backup_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut writer = Writer::create(&path).unwrap();
        let m = Message {
            body: vec![0, 255],
            ..Default::default()
        };
        for _ in 0..1001 {
            writer.append(&m).unwrap();
        }
        assert_eq!(writer.finish().unwrap(), 1001);
        let backup = Backup::inspect(&path).unwrap();
        let mut count = 0;
        backup
            .restore(|row| {
                assert_eq!(row, m);
                count += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(count, 1001);
        let f = OpenOptions::new().write(true).open(&path).unwrap();
        f.set_len(f.metadata().unwrap().len() - 1).unwrap();
        drop(f);
        assert!(
            backup
                .restore(|_| panic!("no send before verification"))
                .is_err()
        );
        std::fs::remove_file(path).unwrap();
    }
}
