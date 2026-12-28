//! One local private-queue operation per invocation. No executable, path,
//! format name or account is supplied by the client.
use crate::{Backend, Queue, Settings};
use msmq_sys::{self as mq, Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub host: String,
    pub leaf: String,
    pub instance: String,
    pub settings: Settings,
    pub count: u32,
    pub dacl: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Change {
    Configure(Settings),
    Permissions(String),
    Delete,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Operation {
    Inspect {
        acl: bool,
    },
    Create {
        transactional: bool,
    },
    Apply {
        expected: Box<Snapshot>,
        change: Change,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub host: String,
    pub leaf: String,
    pub operation: Operation,
}
#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    State(Box<Snapshot>),
    Done,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub version: String,
    pub request: Request,
}
impl Envelope {
    pub fn new(request: Request) -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").into(),
            request,
        }
    }
    pub fn checked(self) -> Result<Request> {
        if self.version != env!("CARGO_PKG_VERSION") {
            return Err(Error::Invalid(
                "Different VE versions. Use the same portable EXE on both hosts.",
            ));
        }
        self.request.validate(false)?;
        Ok(self.request)
    }
}
impl Request {
    pub fn writes(&self) -> bool {
        !matches!(self.operation, Operation::Inspect { .. })
    }
    pub fn validate(&self, read_only: bool) -> Result<()> {
        if read_only && self.writes() {
            return Err(Error::Invalid("Connection is read-only"));
        }
        let host = &self.host;
        if host.len() > 253
            || host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
        {
            return Err(Error::Invalid("Use a computer name or DNS hostname"));
        }
        mq::path(host, &self.leaf, true)?;
        if self.leaf.trim() != self.leaf
            || self.leaf.encode_utf16().count() > 124
            || self.leaf.contains(['*', '?', ',', '=', '"', '|', '<', '>'])
        {
            return Err(Error::Invalid("Invalid private queue name"));
        }
        if let Operation::Apply { expected, change } = &self.operation {
            if expected.host != *host || expected.leaf != self.leaf || expected.instance.is_empty()
            {
                return Err(Error::Invalid("Review belongs to another queue"));
            }
            match change {
                Change::Configure(settings)
                    if settings.transactional != expected.settings.transactional
                        || settings.label.contains('\0')
                        || settings.label.encode_utf16().count() > 124 =>
                {
                    return Err(Error::Invalid("Invalid label or transaction type change"));
                }
                Change::Permissions(value)
                    if expected.dacl.is_none()
                        || !value.starts_with("D:")
                        || !value.contains('(')
                        || value.contains("NO_ACCESS_CONTROL")
                        || value.contains('\0')
                        || value.len() > 64000 =>
                {
                    return Err(Error::Invalid("Review a valid non-empty DACL first"));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

pub trait PrivateHost: Backend {
    fn local_private(&self, host: &str, leaf: &str) -> Result<(Queue, String)>;
    fn create_local(&self, host: &str, leaf: &str, tx: bool) -> Result<()>;
}

pub fn handle(b: &impl PrivateHost, r: &Request, read_only: bool) -> Result<Reply> {
    r.validate(read_only)?;
    let acl = match &r.operation {
        Operation::Create { transactional } => {
            b.create_local(&r.host, &r.leaf, *transactional)?;
            return Ok(Reply::Done);
        }
        Operation::Inspect { acl } => *acl,
        Operation::Apply { expected, .. } => expected.dacl.is_some(),
    };
    let (queue, instance) = b.local_private(&r.host, &r.leaf)?;
    let current = Snapshot {
        host: r.host.clone(),
        leaf: r.leaf.clone(),
        instance,
        settings: b.settings(&queue)?,
        count: b.count(&queue)?,
        dacl: acl.then(|| b.permissions(&queue)).transpose()?,
    };
    let Operation::Apply { expected, change } = &r.operation else {
        return Ok(Reply::State(Box::new(current)));
    };
    if **expected != current || b.local_private(&r.host, &r.leaf)?.1 != current.instance {
        return Err(Error::Invalid(
            "Queue changed or was replaced. Read it again and review the new state.",
        ));
    }
    match change {
        Change::Configure(s) => b.configure(&queue, s)?,
        Change::Permissions(dacl) => b.set_permissions(&queue, dacl)?,
        Change::Delete => b.delete(&queue)?,
    }
    Ok(Reply::Done)
}

#[cfg(windows)]
fn local_path(host: &str, leaf: &str) -> Result<String> {
    if !host.eq_ignore_ascii_case(&mq::computer_name()?)
        && !host.eq_ignore_ascii_case(&mq::computer_dns_name()?)
    {
        return Err(Error::Invalid(
            "Connected host name differs from the requested computer",
        ));
    }
    mq::path(".", leaf, true)
}
#[cfg(windows)]
impl PrivateHost for crate::Windows {
    fn local_private(&self, host: &str, leaf: &str) -> Result<(Queue, String)> {
        let name = local_path(host, leaf)?;
        let format = mq::format_name(&name)?;
        let id = mq::private_instance(&format)?;
        Ok((
            Queue {
                host: ".".into(),
                name,
                format,
                read_only: false,
                remote_transactional: None,
            },
            id,
        ))
    }
    fn create_local(&self, host: &str, leaf: &str, tx: bool) -> Result<()> {
        mq::create(&local_path(host, leaf)?, tx)?;
        Ok(())
    }
}
