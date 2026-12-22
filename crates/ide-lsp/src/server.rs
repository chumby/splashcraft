//! The language server over TCP: it listens on `127.0.0.1` (this computer only) at a port,
//! each client on a thread of its own with its own [`Session`]. Messages are framed as the
//! protocol frames them on a stream (`Content-Length:` headers, then the JSON body).

use std::io::{self, BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::Value;

use crate::Session;

/// A running server; dropping it (or [`Server::stop`]) stops it and closes its clients.
#[derive(Debug)]
pub struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
    clients: Arc<Mutex<Vec<TcpStream>>>,
    connected: Arc<AtomicUsize>,
}

impl Server {
    /// Starts listening on `127.0.0.1:port` (`0`: any free port).
    pub fn start(port: u16) -> io::Result<Server> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let clients: Arc<Mutex<Vec<TcpStream>>> = Arc::default();
        let connected = Arc::new(AtomicUsize::new(0));
        let (stop2, clients2, connected2) = (stop.clone(), clients.clone(), connected.clone());
        thread::Builder::new()
            .name("lsp-listen".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if stop2.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(conn) = conn else { continue };
                    if let (Ok(c), Ok(mut list)) = (conn.try_clone(), clients2.lock()) {
                        list.push(c);
                    }
                    let connected = connected2.clone();
                    connected.fetch_add(1, Ordering::SeqCst);
                    let _ = thread::Builder::new()
                        .name("lsp-client".into())
                        .spawn(move || {
                            let _ = serve(conn);
                            connected.fetch_sub(1, Ordering::SeqCst);
                        });
                }
            })?;
        Ok(Server {
            port,
            stop,
            clients,
            connected,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// How many clients are connected.
    pub fn clients(&self) -> usize {
        self.connected.load(Ordering::SeqCst)
    }

    pub fn stop(&mut self) {
        if self.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        // Wake the listener so it sees the flag.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Ok(mut list) = self.clients.lock() {
            for c in list.drain(..) {
                let _ = c.shutdown(Shutdown::Both);
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One client's connection, until it exits or hangs up.
fn serve(conn: TcpStream) -> io::Result<()> {
    let mut out = conn.try_clone()?;
    let mut input = BufReader::new(conn);
    let mut session = Session::new();
    while let Some(msg) = read_message(&mut input)? {
        let Ok(v) = serde_json::from_slice::<Value>(&msg) else {
            write_message(
                &mut out,
                &serde_json::json!({"jsonrpc": "2.0", "id": null,
                    "error": {"code": -32700, "message": "Parse error"}}),
            )?;
            continue;
        };
        // A batch, though clients don't send them.
        let msgs = match v {
            Value::Array(a) => a,
            v => vec![v],
        };
        for m in msgs {
            let r = session.handle(&m);
            for s in &r.send {
                write_message(&mut out, s)?;
            }
            if r.exit {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// The next message's body (`None`: the stream ended).
pub fn read_message(r: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut len = None;
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let l = line.trim_end();
        if l.is_empty() {
            if len.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = l.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let n = len.unwrap_or(0);
    if n > 64 << 20 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too long",
        ));
    }
    let mut body = vec![0; n];
    r.read_exact(&mut body)?;
    Ok(Some(body))
}

pub fn write_message(w: &mut impl Write, v: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(v).map_err(io::Error::other)?;
    write!(w, "Content-Length: {}\r\n\r\n", body.len())?;
    w.write_all(&body)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn talks_over_tcp() {
        let mut server = Server::start(0).unwrap();
        let conn = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
        let mut w = conn.try_clone().unwrap();
        let mut r = BufReader::new(conn);
        write_message(
            &mut w,
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        )
        .unwrap();
        let reply: Value = serde_json::from_slice(&read_message(&mut r).unwrap().unwrap()).unwrap();
        assert_eq!(reply["id"], 1);
        assert_eq!(reply["result"]["serverInfo"]["name"], "SplashCraft");
        write_message(
            &mut w,
            &json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{
                "uri":"file:///x.as","languageId":"actionscript","version":1,"text":"var = ;"}}}),
        )
        .unwrap();
        let d: Value = serde_json::from_slice(&read_message(&mut r).unwrap().unwrap()).unwrap();
        assert_eq!(d["method"], "textDocument/publishDiagnostics");
        assert!(!d["params"]["diagnostics"].as_array().unwrap().is_empty());
        assert_eq!(server.clients(), 1);
        server.stop();
        // The client's connection is closed.
        assert!(read_message(&mut r).map_or(true, |m| m.is_none()));
    }

    #[test]
    fn port_in_use() {
        let a = Server::start(0).unwrap();
        assert!(Server::start(a.port()).is_err());
    }
}
