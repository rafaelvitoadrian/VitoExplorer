//! The same portable executable handles one typed request over redirected
//! standard I/O on the queue owner. No listener, stored credentials or shell input.
use msmq_core::{
    Windows,
    admin::{self, Reply, Request},
};
use msmq_sys as mq;
use std::{
    io::{BufRead, Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const LIMIT: u64 = 1024 * 1024;
type Response = Result<Reply, String>;

pub fn serve() -> i32 {
    let result = (|| -> Response {
        let mut bytes = Vec::new();
        std::io::stdin()
            .lock()
            .take(LIMIT + 1)
            .read_until(b'\n', &mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > LIMIT {
            return Err("Oversized request".into());
        }
        let envelope: admin::Envelope =
            serde_json::from_slice(&bytes).map_err(|_| "Invalid private queue request")?;
        let request = envelope.checked().map_err(|e| e.to_string())?;
        let _com = mq::Apartment::enter().map_err(|e| e.to_string())?;
        admin::handle(&Windows, &request, false).map_err(|e| e.to_string())
    })();
    let mut out = std::io::stdout().lock();
    if serde_json::to_writer(&mut out, &result).is_err()
        || out.write_all(b"\n").is_err()
        || out.flush().is_err()
    {
        return 1;
    }
    0
}

const NO_REPLY: &str = "No valid reply from the queue owner. Check OpenSSH, the trusted host key, the remote EXE and the queue state before retrying.";
pub fn ssh_available() -> bool {
    std::env::var_os("SystemRoot").is_some_and(|root| {
        std::path::PathBuf::from(root)
            .join(r"System32\OpenSSH\ssh.exe")
            .is_file()
    })
}
pub fn call(r: &Request, read_only: bool) -> Response {
    r.validate(read_only).map_err(|e| e.to_string())?;
    let mut json =
        serde_json::to_vec(&admin::Envelope::new(r.clone())).map_err(|e| e.to_string())?;
    json.push(b'\n');
    if json.len() as u64 > LIMIT {
        return Err("Request exceeds 1 MiB".into());
    }
    let root = std::env::var_os("SystemRoot").ok_or("Windows system directory unavailable")?;
    let ssh = std::path::PathBuf::from(root).join(r"System32\OpenSSH\ssh.exe");
    // No user data enters the remote command line. Restrict the host field
    // to DNS labels and require a previously authenticated host key.
    let mut child = Command::new(ssh)
        .args([
            "-T",
            "-F",
            "none",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "ForwardAgent=no",
            "-o",
            "ClearAllForwardings=yes",
            "-o",
            "ConnectTimeout=8",
            "-o",
            "ServerAliveInterval=5",
            "-o",
            "ServerAliveCountMax=2",
            "--",
            &r.host,
            "C:/ProgramData/VitoExplorer/VitoExplorer.exe --private-admin-stdio",
        ])
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Windows OpenSSH client: {e}"))?;
    let mut stdin = child.stdin.take().ok_or(NO_REPLY)?;
    let stdout = child.stdout.take().ok_or(NO_REPLY)?;
    let writer = std::thread::spawn(move || stdin.write_all(&json));
    let reader = std::thread::spawn(move || {
        let mut data = Vec::new();
        stdout.take(LIMIT + 1).read_to_end(&mut data).map(|_| data)
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err(NO_REPLY.into()),
            Ok(None) if start.elapsed() < Duration::from_secs(35) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(NO_REPLY.into());
            }
        }
    }
    writer.join().map_err(|_| NO_REPLY)?.map_err(|_| NO_REPLY)?;
    let data = reader.join().map_err(|_| NO_REPLY)?.map_err(|_| NO_REPLY)?;
    if data.len() as u64 > LIMIT {
        return Err(NO_REPLY.into());
    }
    let reply = serde_json::from_slice::<Response>(&data).map_err(|_| NO_REPLY)??;
    match &reply {
        Reply::Done if r.writes() => Ok(reply),
        Reply::State(s) if !r.writes() && s.host == r.host && s.leaf == r.leaf => Ok(reply),
        _ => Err(NO_REPLY.into()),
    }
}
