//! One copy at a time. The running copy holds a lock for as long as it lives (the system
//! lets go of it even after a crash or a power cut) and notes its port beside it, so
//! that starting the program again can open the copy that is already there.

use std::fs::{self, File, TryLockError};
use std::io::{self, Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a copy answers to `GET /api/instance`, so no other program is taken for it.
pub const APP: &str = "stellaris-overseer";

/// The right to be the one running copy.
pub struct Instance {
    _lock: File,
    note: PathBuf,
}

pub enum Claim {
    Mine(Instance),
    /// Another copy runs, or is just starting or ending.
    Taken,
    /// Files can't be locked here, so nobody can tell.
    Unknown,
}

#[derive(Serialize, Deserialize)]
struct Note {
    port: u16,
    pid: u32,
}

fn note_path(dir: &Path) -> PathBuf {
    dir.join(format!("{}.running.json", crate::ID))
}

pub fn claim(dir: &Path) -> Claim {
    let open = || {
        fs::create_dir_all(dir)?;
        File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(format!("{}.lock", crate::ID)))
    };
    let lock = match open() {
        Ok(f) => f,
        Err(e) => {
            tracing::warn!("no lock in {}: {e}", dir.display());
            return Claim::Unknown;
        }
    };
    match lock.try_lock() {
        Ok(()) => Claim::Mine(Instance {
            _lock: lock,
            note: note_path(dir),
        }),
        Err(TryLockError::WouldBlock) => Claim::Taken,
        Err(TryLockError::Error(e)) => {
            tracing::warn!("locking in {}: {e}", dir.display());
            Claim::Unknown
        }
    }
}

impl Instance {
    /// Tells later copies where this one answers.
    pub fn announce(&self, port: u16) -> io::Result<()> {
        let tmp = self.note.with_extension("tmp");
        let note = Note {
            port,
            pid: std::process::id(),
        };
        fs::write(&tmp, serde_json::to_vec(&note)?)?;
        fs::rename(&tmp, &self.note)
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.note);
    }
}

/// The copy that is already running.
#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    pub port: u16,
    pub version: String,
    /// It runs in the background, without a window.
    pub quiet: bool,
    /// Its icon is on screen.
    pub icon: bool,
}

/// Asks the copy that left its port in `dir` whether it is there.
pub fn other(dir: &Path) -> Option<Other> {
    let note: Note = serde_json::from_slice(&fs::read(note_path(dir)).ok()?).ok()?;
    let said: Value = serde_json::from_str(&ask(note.port, "GET", "/api/instance").ok()?).ok()?;
    // after a crash the port may belong to another program by now
    if said["app"] != APP || said["pid"] != note.pid {
        return None;
    }
    Some(Other {
        port: note.port,
        version: said["version"].as_str()?.to_string(),
        quiet: said["quiet"].as_bool().unwrap_or(false),
        icon: said["icon"].as_bool().unwrap_or(true),
    })
}

impl Other {
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }

    /// Asks it to close.
    pub fn quit(&self) -> bool {
        ask(self.port, "POST", "/api/quit").is_ok()
    }
}

/// One request to a copy on this computer; the body of a good answer.
fn ask(port: u16, method: &str, path: &str) -> io::Result<String> {
    let mut c = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_secs(2),
    )?;
    c.set_read_timeout(Some(Duration::from_secs(3)))?;
    c.set_write_timeout(Some(Duration::from_secs(3)))?;
    // in one piece: an answer to half a request would cut the rest off
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Content-Length: 2\r\nConnection: close\r\n\r\n{{}}"
    );
    c.write_all(request.as_bytes())?;
    let mut answer = Vec::new();
    // an answer is a few hundred bytes; anything longer isn't one
    c.take(64 * 1024).read_to_end(&mut answer)?;
    let answer = String::from_utf8_lossy(&answer);
    let (head, body) = answer
        .split_once("\r\n\r\n")
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    if head.split_whitespace().nth(1) != Some("200") {
        return Err(io::Error::other("refused"));
    }
    Ok(body.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn only_one_copy_holds_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let Claim::Mine(first) = claim(dir.path()) else {
            panic!("a free lock wasn't given");
        };
        assert!(matches!(claim(dir.path()), Claim::Taken));
        first.announce(7878).unwrap();
        assert!(note_path(dir.path()).is_file());
        drop(first);
        assert!(!note_path(dir.path()).exists());
        assert!(matches!(claim(dir.path()), Claim::Mine(_)));
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_no_reason_to_stop() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a file");
        fs::write(&file, "x").unwrap();
        assert!(matches!(claim(&file.join("sub")), Claim::Unknown));
    }

    /// A stand-in for a running copy that answers one request with `body`.
    fn answer_once(body: String) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut buf = [0; 1024];
            let _ = c.read(&mut buf);
            let _ = write!(
                c,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
        });
        port
    }

    #[test]
    fn finds_the_running_copy_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let Claim::Mine(me) = claim(dir.path()) else {
            panic!("a free lock wasn't given");
        };
        assert_eq!(other(dir.path()), None);

        let pid = std::process::id();
        let port = answer_once(format!(
            r#"{{"app":"stellaris-overseer","version":"1.8.0","pid":{pid},"quiet":true,"icon":false}}"#
        ));
        me.announce(port).unwrap();
        let o = other(dir.path()).unwrap();
        assert_eq!((o.port, o.version.as_str()), (port, "1.8.0"));
        assert!(o.quiet && !o.icon);
        assert_eq!(o.url(), format!("http://127.0.0.1:{port}/"));

        // the port went to another program, or to a copy that didn't write this note
        for body in [
            "hello".to_string(),
            r#"{"app":"something else"}"#.to_string(),
            r#"{"app":"stellaris-overseer","version":"1.8.0","pid":0}"#.to_string(),
        ] {
            me.announce(answer_once(body)).unwrap();
            assert_eq!(other(dir.path()), None);
        }
    }
}
