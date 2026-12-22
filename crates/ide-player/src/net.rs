//! Test Movie's network (desktop): http(s) loads and TCP sockets, each on a thread of its own so
//! the player never waits, their results handed back through channels the player's executor polls.
//! As legacy 5.5's authoring player has them: the movie runs local-trusted, so loads and sockets go
//! anywhere with no policy file asked for; a status other than 2xx fails the load with that status,
//! a connection that can't be made with status 0.

use std::borrow::Cow;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use encoding_rs::Encoding;
use ruffle_core::backend::navigator::{
    ErrorResponse, NavigationMethod, OwnedFuture, Request, SuccessResponse,
};
use ruffle_core::loader::Error;
use ruffle_core::socket::{ConnectionState, SocketAction, SocketHandle};
use url::Url;

/// What the player sends as its `User-Agent`.
const USER_AGENT: &str = "SplashCraft Test Movie";

/// One client for every load: its connections are kept between requests.
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(rustls_rustcrypto::provider()))
            .root_certs(ureq::tls::RootCerts::WebPki)
            .build();
        ureq::config::Config::builder()
            .tls_config(tls)
            .user_agent(USER_AGENT)
            // A 404's status (and body) goes to the movie, not an error of the client's.
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .into()
    })
}

/// An answer that came back: the whole body, read on the request's thread.
struct Response {
    url: String,
    body: Option<Vec<u8>>,
    encoding: Option<&'static Encoding>,
    status: u16,
    redirected: bool,
}

impl SuccessResponse for Response {
    fn url(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.url)
    }

    fn set_url(&mut self, url: String) {
        self.url = url;
    }

    fn body(self: Box<Self>) -> OwnedFuture<Vec<u8>, Error> {
        Box::pin(async move { Ok(self.body.unwrap_or_default()) })
    }

    fn text_encoding(&self) -> Option<&'static Encoding> {
        self.encoding
    }

    fn status(&self) -> u16 {
        self.status
    }

    fn redirected(&self) -> bool {
        self.redirected
    }

    fn next_chunk(&mut self) -> OwnedFuture<Option<Vec<u8>>, Error> {
        let chunk = self.body.take().filter(|b| !b.is_empty());
        Box::pin(async move { Ok(chunk) })
    }

    fn expected_length(&self) -> Result<Option<u64>, Error> {
        Ok(self.body.as_ref().map(|b| b.len() as u64))
    }
}

/// The charset a `Content-Type` names.
fn charset(content_type: &str) -> Option<&'static Encoding> {
    content_type.split(';').skip(1).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| Encoding::for_label(v.trim().trim_matches('"').as_bytes()))
            .flatten()
    })
}

/// What a load asks for, taken from the player's request (which stays on its thread).
struct Ask {
    url: Url,
    post: Option<(Vec<u8>, String)>,
    headers: Vec<(String, String)>,
}

/// How a load ended, as data that can cross threads.
enum Answer {
    Ok(Response),
    /// The server answered with a status other than 2xx.
    Status {
        url: String,
        status: u16,
        redirected: bool,
        length: u64,
        body: Vec<u8>,
    },
    /// No answer: the connection failed or broke.
    Failed {
        url: String,
        message: String,
    },
}

impl Answer {
    fn into_result(self) -> Result<Box<dyn SuccessResponse>, ErrorResponse> {
        match self {
            Answer::Ok(r) => Ok(Box::new(r)),
            Answer::Status {
                url,
                status,
                redirected,
                length,
                body,
            } => Err(ErrorResponse {
                url,
                error: Error::HttpNotOk(format!("Got {status}"), status, redirected, length),
                body: Some(body),
            }),
            Answer::Failed { url, message } => Err(ErrorResponse {
                url,
                error: Error::FetchError(message),
                body: None,
            }),
        }
    }
}

/// Makes the request (blocking) and reads the whole answer.
fn send(ask: &Ask) -> Answer {
    let url = &ask.url;
    let fail = |e: ureq::Error| Answer::Failed {
        url: url.to_string(),
        message: e.to_string(),
    };
    let agent = agent();
    let sent = match &ask.post {
        None => {
            let mut r = agent.get(url.as_str());
            for (k, v) in &ask.headers {
                r = r.header(k, v);
            }
            r.call()
        }
        Some((data, mime)) => {
            let mut r = agent.post(url.as_str());
            for (k, v) in &ask.headers {
                r = r.header(k, v);
            }
            if !mime.is_empty() {
                r = r.header("Content-Type", mime);
            }
            r.send(&data[..])
        }
    };
    let mut response = match sent {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let status = response.status().as_u16();
    let final_url = ureq::ResponseExt::get_uri(&response).to_string();
    let redirected = Url::parse(&final_url).is_ok_and(|u| u != *url);
    let encoding = response
        .headers()
        .get("Content-Type")
        .and_then(|v| v.to_str().ok())
        .and_then(charset);
    let length = response
        .headers()
        .get("Content-Length")
        .and_then(|v| v.to_str().ok()?.parse().ok());
    let body = match response
        .body_mut()
        .with_config()
        .limit(u64::MAX)
        .read_to_vec()
    {
        Ok(b) => b,
        Err(e) => return fail(e),
    };
    if !(200..300).contains(&status) {
        return Answer::Status {
            url: final_url,
            status,
            redirected,
            length: length.unwrap_or(body.len() as u64),
            body,
        };
    }
    Answer::Ok(Response {
        url: final_url,
        body: Some(body),
        encoding,
        status,
        redirected,
    })
}

/// An http(s) load: made on a thread, awaited by the player.
pub fn fetch(url: Url, request: Request) -> OwnedFuture<Box<dyn SuccessResponse>, ErrorResponse> {
    let ask = Ask {
        url: url.clone(),
        post: match request.method() {
            NavigationMethod::Get => None,
            NavigationMethod::Post => Some(request.body().clone().unwrap_or_default()),
        },
        headers: request
            .headers()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    };
    let (tx, rx) = async_channel::bounded(1);
    let spawned = std::thread::Builder::new()
        .name("test-movie-load".into())
        .spawn(move || {
            let _ = tx.send_blocking(send(&ask));
        });
    Box::pin(async move {
        let lost = Answer::Failed {
            url: url.to_string(),
            message: "The load stopped".into(),
        };
        let answer = match spawned {
            Ok(_) => rx.recv().await.unwrap_or(lost),
            Err(_) => lost,
        };
        answer.into_result()
    })
}

/// A TCP socket (`Socket`, `XMLSocket`): connected on a thread, then one thread reading
/// (its data and end go to the player) and one writing what the movie sends; the movie
/// closing the socket (its sender dropped) shuts the connection down.
pub fn connect_socket(
    host: String,
    port: u16,
    timeout: Duration,
    handle: SocketHandle,
    receiver: Receiver<Vec<u8>>,
    sender: Sender<SocketAction>,
) {
    let run = move || {
        let state = |s| SocketAction::Connect(handle, s);
        let addrs: Vec<_> = match (host.as_str(), port).to_socket_addrs() {
            Ok(a) => a.collect(),
            Err(_) => {
                let _ = sender.send_blocking(state(ConnectionState::Failed));
                return;
            }
        };
        let mut timed_out = false;
        let stream = addrs.iter().find_map(|a| {
            match TcpStream::connect_timeout(a, timeout.max(Duration::from_millis(1))) {
                Ok(s) => Some(s),
                Err(e) => {
                    timed_out |= e.kind() == std::io::ErrorKind::TimedOut;
                    None
                }
            }
        });
        let Some(stream) = stream else {
            let s = if timed_out {
                ConnectionState::TimedOut
            } else {
                ConnectionState::Failed
            };
            let _ = sender.send_blocking(state(s));
            return;
        };
        let _ = stream.set_nodelay(true);
        if sender
            .send_blocking(state(ConnectionState::Connected))
            .is_err()
        {
            return;
        }
        let Ok(mut write) = stream.try_clone() else {
            let _ = sender.send_blocking(SocketAction::Close(handle));
            return;
        };
        let writer = std::thread::Builder::new()
            .name("test-movie-socket-write".into())
            .spawn(move || {
                while let Ok(data) = receiver.recv_blocking() {
                    if write.write_all(&data).and_then(|_| write.flush()).is_err() {
                        break;
                    }
                }
                // The movie closed the socket (or it broke): the reader ends with it.
                let _ = write.shutdown(Shutdown::Both);
            });
        let mut read = stream;
        let mut buf = vec![0; 16384];
        loop {
            match read.read(&mut buf) {
                Ok(0) | Err(_) => {
                    let _ = sender.send_blocking(SocketAction::Close(handle));
                    break;
                }
                Ok(n) => {
                    if sender
                        .send_blocking(SocketAction::Data(handle, buf[..n].to_vec()))
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
        let _ = read.shutdown(Shutdown::Both);
        drop(writer);
    };
    if std::thread::Builder::new()
        .name("test-movie-socket".into())
        .spawn(run)
        .is_err()
    {
        log::warn!(target: "test_movie", "socket: no thread");
    }
}

#[cfg(test)]
mod tests {
    use super::charset;

    #[test]
    fn charset_of_content_type() {
        assert_eq!(
            charset("text/plain; charset=ISO-8859-1").map(|e| e.name()),
            Some("windows-1252")
        );
        assert_eq!(
            charset("text/html;Charset=\"utf-8\"").map(|e| e.name()),
            Some("UTF-8")
        );
        assert!(charset("text/plain").is_none());
    }
}
