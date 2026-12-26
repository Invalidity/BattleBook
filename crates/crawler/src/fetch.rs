//! Fetching wiki pages, one at a time.

use std::io::Read;
use std::time::Duration;

use crate::polite::{Clock, Pacer, Robots, Slug, USER_AGENT, WIKI_HOST};

/// What a fetch found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// The page's HTML.
    Page(String),
    /// The wiki has no page by that name.
    NotFound,
    /// robots.txt asks crawlers not to fetch it.
    Disallowed,
}

/// A fetch that failed and may work later.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct FetchError(pub String);

/// Something that fetches wiki pages. The crawler holds exactly one and
/// calls it from one thread, so requests never overlap.
pub trait Fetcher {
    fn fetch(&mut self, slug: &Slug) -> Result<Fetched, FetchError>;
}

/// The largest page the crawler reads (wiki pages are well under 1 MB).
const MAX_BODY: u64 = 8 * 1024 * 1024;

/// Tries per page before giving up for this run.
const TRIES: u32 = 4;

/// Fetches pages from the live wiki over HTTPS, paced by a [`Pacer`].
pub struct HttpFetcher<C: Clock> {
    agent: ureq::Agent,
    pacer: Pacer<C>,
    robots: Option<Robots>,
    requests: u64,
}

impl<C: Clock> HttpFetcher<C> {
    pub fn new(clock: C, delay: Duration) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .user_agent(USER_AGENT)
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .max_redirects(3)
            .tls_config(tls)
            .build();
        HttpFetcher {
            agent: config.into(),
            pacer: Pacer::new(clock, delay),
            robots: None,
            requests: 0,
        }
    }

    /// Requests sent so far, robots.txt included.
    pub fn requests(&self) -> u64 {
        self.requests
    }

    pub fn delay(&self) -> Duration {
        self.pacer.delay()
    }

    /// One paced GET with retries on 429 and 5xx. Returns the status and body.
    fn get(&mut self, path: &str) -> Result<(u16, String), FetchError> {
        let url = format!("https://{WIKI_HOST}{path}");
        let mut last_error = String::new();
        for attempt in 0..TRIES {
            self.pacer.wait();
            self.requests += 1;
            match self.agent.get(&url).call() {
                Ok(mut response) => {
                    let status = response.status().as_u16();
                    if status == 429 || status >= 500 {
                        let wait = response
                            .headers()
                            .get("retry-after")
                            .and_then(|v| v.to_str().ok())
                            .and_then(|v| v.trim().parse::<u64>().ok())
                            .map(Duration::from_secs)
                            .unwrap_or(Duration::from_secs(30 << attempt));
                        if status == 429 {
                            // Asked to slow down: stay slower for the rest of the run.
                            let slower = self.pacer.delay() * 2;
                            self.pacer.slow_to(slower);
                        }
                        last_error = format!("{url}: HTTP {status}");
                        self.pacer.back_off(wait);
                        continue;
                    }
                    let mut body = String::new();
                    response
                        .body_mut()
                        .as_reader()
                        .take(MAX_BODY)
                        .read_to_string(&mut body)
                        .map_err(|e| FetchError(format!("{url}: {e}")))?;
                    return Ok((status, body));
                }
                Err(e) => {
                    last_error = format!("{url}: {e}");
                    self.pacer.back_off(Duration::from_secs(15 << attempt));
                }
            }
        }
        Err(FetchError(format!(
            "gave up after {TRIES} tries: {last_error}"
        )))
    }

    fn robots(&mut self) -> Result<&Robots, FetchError> {
        if self.robots.is_none() {
            let (status, body) = self.get("/robots.txt")?;
            let robots = match status {
                200 => Robots::parse(&body),
                404 | 410 => Robots::default(),
                other => return Err(FetchError(format!("robots.txt: HTTP {other}"))),
            };
            if let Some(d) = robots.crawl_delay() {
                self.pacer.slow_to(d);
            }
            self.robots = Some(robots);
        }
        Ok(self.robots.as_ref().expect("robots loaded above"))
    }
}

impl<C: Clock> Fetcher for HttpFetcher<C> {
    fn fetch(&mut self, slug: &Slug) -> Result<Fetched, FetchError> {
        let path = format!("/{slug}");
        if !self.robots()?.allowed(&path) {
            return Ok(Fetched::Disallowed);
        }
        let (status, body) = self.get(&path)?;
        match status {
            200 => Ok(Fetched::Page(body)),
            404 | 410 => Ok(Fetched::NotFound),
            other => Err(FetchError(format!("{}: HTTP {other}", slug.url()))),
        }
    }
}
