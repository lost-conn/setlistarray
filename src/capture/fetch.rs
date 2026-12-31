//! The one place in this app that opens a socket.
//!
//! Everything goes through [`rinch_http`] rather than `ureq` directly. That is
//! the plan's call and it is not cosmetic: rinch-http is one API over `ureq`
//! natively and the browser's `fetch` on wasm, so the capture engine names no
//! transport and this file is the only thing that would change if the app ever
//! grew a third target.
//!
//! [`Fetcher`] exists so the rest of the module can be tested without a
//! network. Sanitising, asset rewriting and reader extraction are the parts
//! most likely to be wrong, and none of them should need wifi to prove.
//!
//! ## What rinch-http does not give us
//!
//! * **The final URL after redirects is not reported.** `Response` carries the
//!   status, the headers and the body; ureq followed the redirects and did not
//!   say where it ended up. Relative asset URLs are therefore resolved against
//!   `<base href>` if the page has one and against the *requested* URL if not,
//!   which is wrong for a page that redirects across hosts. See
//!   `super::assets::base_url`.
//!
//! ## What it stopped giving us
//!
//! A ceiling. rinch-http used to refuse any body past 10 MiB and any request
//! past 60 seconds, inside itself, with nothing exposed to change either, and
//! this file leaned on both without having asked for them. The rinch of card P1
//! made them the caller's to set and made the default *no limit at all* — right
//! for a library, and for us it would have been a pasted URL that can fill a
//! phone's memory, with nothing failing to say so. So [`MAX_BODY_BYTES`] and
//! [`REQUEST_TIMEOUT`] ask for the same two numbers out loud, and a test holds
//! the first against a real socket.

use super::{Failure, Limits};

/// The most any one response may be. Reading stops there, so nothing past it
/// is ever in memory. The per-kind ceilings in [`Limits`] are stricter and are
/// checked on what arrived.
#[cfg(not(target_arch = "wasm32"))]
const MAX_BODY_BYTES: u64 = 10 * 1024 * 1024;

/// The most any one request may take, from the name lookup to the last byte.
#[cfg(not(target_arch = "wasm32"))]
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// What came back. Deliberately not `rinch_http::Response`: the rest of the
/// module should not be able to see a header it might be tempted to trust.
#[derive(Debug, Clone)]
pub struct Fetched {
    pub status: u16,
    /// Lower-cased, parameters and all (`text/html; charset=utf-8`).
    pub content_type: String,
    pub body: Vec<u8>,
}

impl Fetched {
    pub fn is_html(&self) -> bool {
        self.content_type.is_empty()
            || self.content_type.starts_with("text/html")
            || self.content_type.starts_with("application/xhtml")
    }

    pub fn is_image(&self) -> bool {
        self.content_type.starts_with("image/")
    }
}

/// A source of bytes for a URL.
///
/// Blocking on purpose. A capture is a page fetch followed by up to a couple
/// of dozen image fetches that depend on it, which is a sequence, not a fan of
/// independent callbacks — so the engine runs start to finish on one worker
/// thread and reports progress from there. The alternative, threading
/// `rinch_http::fetch`'s main-thread callback through every step, would turn a
/// readable loop into a state machine for no gain on the two platforms this
/// app ships to.
pub trait Fetcher {
    fn get(&self, url: &str) -> Result<Fetched, Failure>;
}

/// The real one.
#[cfg(not(target_arch = "wasm32"))]
pub struct HttpFetcher {
    user_agent: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl HttpFetcher {
    pub fn new(limits: &Limits) -> Self {
        Self {
            user_agent: limits.user_agent.clone(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Fetcher for HttpFetcher {
    fn get(&self, url: &str) -> Result<Fetched, Failure> {
        // `Credentials::Omit` gets a throwaway ureq agent with an empty cookie
        // jar. That is the point: this app has no session with anybody, and a
        // capture must not carry a cookie one site set into a request to the
        // next. It costs the connection pool, which for a handful of requests
        // is nothing.
        let request = rinch_http::Request::get(url)
            .credentials(rinch_http::Credentials::Omit)
            .max_response_bytes(MAX_BODY_BYTES)
            .timeout(REQUEST_TIMEOUT)
            .header("User-Agent", &self.user_agent)
            .header("Accept", "text/html,application/xhtml+xml,image/*;q=0.8,*/*;q=0.5")
            .header("Accept-Language", "en")
            // Ask for no compression. ureq transparently inflates gzip, but
            // Brotli is not in its feature set here and a br-encoded body
            // would arrive as bytes that parse as nothing at all — a silent
            // empty capture rather than an honest failure.
            .header("Accept-Encoding", "gzip, identity");

        let response = rinch_http::fetch_blocking(request).map_err(|e| match e {
            rinch_http::HttpError::InvalidRequest(m) => Failure::NotAUrl(m),
            // `Body` is a body that stopped arriving, which to the reader is
            // the same thing as a site that never answered.
            rinch_http::HttpError::Network(m) | rinch_http::HttpError::Body(m) => {
                Failure::Unreachable(m)
            }
            rinch_http::HttpError::TooLarge => Failure::TooLarge(format!(
                "it is more than {} MB",
                MAX_BODY_BYTES / (1024 * 1024)
            )),
            e => Failure::Unreachable(e.to_string()),
        })?;

        Ok(Fetched {
            content_type: response
                .header("content-type")
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase(),
            status: response.status,
            body: response.body,
        })
    }
}

#[cfg(test)]
pub mod test_support {
    use super::*;
    use std::collections::HashMap;

    /// A canned network. Every test in this module that needs a page uses one,
    /// so the suite runs with the wifi off.
    #[derive(Default)]
    pub struct Canned {
        pages: HashMap<String, Fetched>,
    }

    impl Canned {
        pub fn html(mut self, url: &str, body: &str) -> Self {
            self.pages.insert(
                url.to_string(),
                Fetched {
                    status: 200,
                    content_type: "text/html; charset=utf-8".into(),
                    body: body.as_bytes().to_vec(),
                },
            );
            self
        }

        pub fn image(mut self, url: &str, bytes: &[u8]) -> Self {
            self.pages.insert(
                url.to_string(),
                Fetched {
                    status: 200,
                    content_type: "image/png".into(),
                    body: bytes.to_vec(),
                },
            );
            self
        }

        pub fn status(mut self, url: &str, status: u16, body: &str) -> Self {
            self.pages.insert(
                url.to_string(),
                Fetched {
                    status,
                    content_type: "text/html".into(),
                    body: body.as_bytes().to_vec(),
                },
            );
            self
        }
    }

    impl Fetcher for Canned {
        fn get(&self, url: &str) -> Result<Fetched, Failure> {
            self.pages
                .get(url)
                .cloned()
                .ok_or_else(|| Failure::Unreachable(format!("nothing canned at {url}")))
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// The one test here that opens a socket, to this machine and nowhere else.
    /// A ceiling that lives in another crate's builder can only be proved by
    /// something trying to go past it: the last time it moved, everything still
    /// compiled and every canned test still passed.
    #[test]
    fn a_body_past_the_ceiling_is_refused_and_not_read_to_its_end() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let url = format!("http://{}/", server.local_addr().expect("its address"));
        let sent = std::thread::spawn(move || {
            let (mut to, _) = server.accept().expect("the fetcher connects");
            let _ = to.read(&mut [0u8; 4096]);
            // No Content-Length, so nothing says up front how long this is.
            let _ = to.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n");
            let piece = vec![b'x'; 1024 * 1024];
            (0..64).take_while(|_| to.write_all(&piece).is_ok()).count()
        });

        let got = HttpFetcher::new(&Limits::default()).get(&url);
        assert!(matches!(got, Err(Failure::TooLarge(_))), "{:?}", got.map(|f| f.body.len()));
        let sent = sent.join().expect("the server ran");
        assert!(sent < 64, "all {sent} MiB were taken before it was refused");
    }
}
