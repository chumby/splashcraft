//! Test Movie's navigator: loads (`loadMovie`, `Loader`, `URLLoader`, `NetStream`, XML…) read files
//! relative to the SWF's folder, as legacy 5.5's player does there, and http(s) addresses from the
//! network ([`crate::net`], with sockets); `getURL` and `navigateToURL` are handed to the app,
//! which opens them in the browser.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use ruffle_core::backend::navigator::{
    self, ErrorResponse, NavigationMethod, NavigatorBackend, NullExecutor, NullSpawner,
    OwnedFuture, Request, SuccessResponse,
};
use ruffle_core::indexmap::IndexMap;
use ruffle_core::loader::Error;
#[cfg(target_family = "wasm")]
use ruffle_core::socket::ConnectionState;
use ruffle_core::socket::{SocketAction, SocketHandle};
use url::{ParseError, Url};

/// A page the movie asked to open: its URL (variables added for GET) and the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Navigation {
    pub url: String,
    pub target: String,
}

/// Pages asked for and not yet taken by the app.
pub type Navigations = Rc<RefCell<Vec<Navigation>>>;

pub struct Navigator {
    spawner: NullSpawner,
    /// The SWF's folder; `None` for a movie that isn't on disk (relative loads fail).
    base: Option<PathBuf>,
    navigations: Navigations,
}

impl Navigator {
    pub fn new(executor: &NullExecutor, base: Option<PathBuf>, navigations: Navigations) -> Self {
        Self {
            spawner: executor.spawner(),
            base,
            navigations,
        }
    }
}

impl NavigatorBackend for Navigator {
    fn navigate_to_url(
        &self,
        url: &str,
        target: &str,
        vars_method: Option<(NavigationMethod, IndexMap<String, String>)>,
    ) {
        let Ok(mut url) = self.resolve_url(url) else {
            log::warn!(target: "test_movie", "getURL: bad URL {url}");
            return;
        };
        // Variables go on the query either way: a browser can't be handed a POST body.
        if let Some((_, vars)) = vars_method
            && !vars.is_empty()
        {
            let mut q = url.query_pairs_mut();
            for (k, v) in &vars {
                q.append_pair(k, v);
            }
        }
        self.navigations.borrow_mut().push(Navigation {
            url: url.into(),
            target: target.to_owned(),
        });
    }

    fn fetch(&self, request: Request) -> OwnedFuture<Box<dyn SuccessResponse>, ErrorResponse> {
        // A missing file fails the request itself, as a server's 404 would, under the URL it
        // resolved to (what legacy 5.5's "Error opening URL" shows).
        #[cfg(not(target_family = "wasm"))]
        if let Ok(url) = self.resolve_url(request.url())
            && url.scheme() == "file"
        {
            let mut file = url.clone();
            file.set_query(None);
            if file.to_file_path().is_ok_and(|p| !p.is_file()) {
                return navigator::async_return(Err(navigator::create_specific_fetch_error(
                    "Can't open",
                    url.as_str(),
                    "",
                )));
            }
        }
        #[cfg(not(target_family = "wasm"))]
        if let Ok(url) = self.resolve_url(request.url())
            && matches!(url.scheme(), "http" | "https")
        {
            return crate::net::fetch(url, request);
        }
        navigator::fetch_path(self, "Test Movie", request.url(), None)
    }

    fn resolve_url(&self, url: &str) -> Result<Url, ParseError> {
        match &self.base {
            Some(base) => navigator::resolve_url_with_relative_base_path(self, base.clone(), url),
            None => Url::parse(url),
        }
    }

    fn spawn_future(&mut self, future: OwnedFuture<(), Error>) {
        self.spawner.spawn_local(future);
    }

    fn pre_process_url(&self, url: Url) -> Url {
        url
    }

    fn connect_socket(
        &mut self,
        host: String,
        port: u16,
        timeout: Duration,
        handle: SocketHandle,
        receiver: Receiver<Vec<u8>>,
        sender: Sender<SocketAction>,
    ) {
        #[cfg(not(target_family = "wasm"))]
        crate::net::connect_socket(host, port, timeout, handle, receiver, sender);
        // The browser has no TCP sockets.
        #[cfg(target_family = "wasm")]
        {
            let _ = (host, port, timeout, receiver);
            let _ = sender.try_send(SocketAction::Connect(handle, ConnectionState::Failed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruffle_core::backend::log::LogBackend;
    use ruffle_core::tag_utils::SwfMovieData;
    use ruffle_core::{FloatDuration, PlayerBuilder};

    /// Two of Ruffle's own tests.
    const SWFS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/swfs/");

    struct Out(Rc<RefCell<String>>);
    impl LogBackend for Out {
        fn avm_trace(&self, m: &str) {
            self.0.borrow_mut().push_str(m);
            self.0.borrow_mut().push('\n');
        }
        fn avm_warning(&self, _: &str) {}
    }

    /// Plays Ruffle's test `name` from its folder (or as if unsaved) for a few frames:
    /// its traces and the pages it asked to open.
    fn play(name: &str, from_folder: bool) -> Option<(String, Vec<Navigation>)> {
        let dir = PathBuf::from(SWFS).join(name);
        let Ok(swf) = std::fs::read(dir.join("test.swf")) else {
            eprintln!("skipped: no {}", dir.display());
            return None;
        };
        let folder = from_folder.then(|| dir.clone());
        let url = match &folder {
            Some(d) => Url::from_file_path(d.join("test.swf")).unwrap().into(),
            None => "file:///test.swf".to_owned(),
        };
        let out = Rc::new(RefCell::new(String::new()));
        let navigations = Navigations::default();
        let mut executor = NullExecutor::new();
        let player = PlayerBuilder::new()
            .with_log(Out(out.clone()))
            .with_navigator(Navigator::new(&executor, folder, navigations.clone()))
            .with_movie(SwfMovieData::from_data(&swf, url, None, None).unwrap())
            .with_autoplay(true)
            .build();
        for _ in 0..10 {
            player.lock().unwrap().tick(FloatDuration::from_secs(0.1));
            executor.run();
        }
        let text = out.borrow().clone();
        let pages = navigations.borrow().clone();
        Some((text, pages))
    }

    #[test]
    fn loads_read_the_swfs_folder() {
        let Some((text, _)) = play("load_vars", true) else {
            return;
        };
        assert!(text.contains("this.myVar: Hurray"), "{text}");
        // Not on disk: nothing to load relative to.
        let (text, _) = play("load_vars", false).unwrap();
        assert!(!text.contains("this.myVar: Hurray"), "{text}");
    }

    #[test]
    fn get_url_is_handed_to_the_app() {
        let Some((_, pages)) = play("geturl", true) else {
            return;
        };
        let first = &pages[0];
        assert_eq!(first.target, "_blank");
        assert!(
            first.url.starts_with("http://www.example.com/?"),
            "{}",
            first.url
        );
        assert!(first.url.contains("value1=string"), "{}", first.url);
    }
}
