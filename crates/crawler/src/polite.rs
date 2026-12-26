//! The rules that keep the crawler polite to the AQW Wiki.
//!
//! - Only pages on `aqwwiki.wikidot.com` are fetched, by slug. Images and
//!   files (Artix art among them) can't be named, so they are never fetched.
//! - One request at a time, at least [`MIN_DELAY`] apart, slower if
//!   robots.txt asks for a crawl delay or the wiki answers 429.
//! - robots.txt is read before the first page and obeyed.

use std::time::{Duration, Instant};

/// The wiki's host. The crawler never talks to any other.
pub const WIKI_HOST: &str = "aqwwiki.wikidot.com";

/// The shortest gap allowed between two requests. `--delay` can't go lower.
pub const MIN_DELAY: Duration = Duration::from_secs(2);

/// The gap used when none is given.
pub const DEFAULT_DELAY: Duration = Duration::from_secs(4);

/// The longest wait the crawler accepts from a Retry-After header.
pub const MAX_BACKOFF: Duration = Duration::from_secs(600);

/// The crawler's user agent: names the project and where to reach it.
pub const USER_AGENT: &str = concat!(
    "BattleBook-crawler/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/Invalidity/BattleBook; one request every few seconds)"
);

/// The token robots.txt groups are matched against.
pub const ROBOTS_TOKEN: &str = "battlebook";

/// A wiki page name such as `void-aura` or `braeus-quests`.
///
/// Only lowercase letters, digits and hyphens are allowed, so a slug can't
/// name a file, an image, a system page or another site.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Slug(String);

impl Slug {
    /// Checks a page name. Accepts a bare slug or a wiki URL or path to it.
    pub fn parse(input: &str) -> Option<Slug> {
        let s = input.trim();
        let s = s
            .strip_prefix("https://")
            .or_else(|| s.strip_prefix("http://"))
            .map(|rest| rest.strip_prefix(WIKI_HOST).unwrap_or("\u{0}"))
            .unwrap_or(s);
        let s = s.strip_prefix('/').unwrap_or(s);
        let s = s.split(['#', '?']).next().unwrap_or("");
        let s = s.to_ascii_lowercase();
        let ok = !s.is_empty()
            && s.len() <= 200
            && !s.starts_with('-')
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        ok.then_some(Slug(s))
    }

    /// Reads the slug from a link on a wiki page (`/void-aura#2`). Links to
    /// other sites, system pages and files give `None`.
    pub fn from_href(href: &str) -> Option<Slug> {
        let href = href.trim();
        if !href.starts_with('/') || href.starts_with("//") {
            return None;
        }
        let path = href.split(['#', '?']).next().unwrap_or("");
        if path[1..].contains('/') {
            return None;
        }
        Slug::parse(path)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The page's address on the wiki.
    pub fn url(&self) -> String {
        format!("https://{WIKI_HOST}/{}", self.0)
    }
}

impl std::fmt::Display for Slug {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Time as the pacer sees it. Tests use a fake clock that doesn't sleep.
pub trait Clock {
    /// Time since some fixed start.
    fn elapsed(&self) -> Duration;
    fn sleep(&mut self, d: Duration);
}

/// The real clock.
pub struct SystemClock(Instant);

impl SystemClock {
    pub fn new() -> Self {
        SystemClock(Instant::now())
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }
    fn sleep(&mut self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// Spaces requests out: each [`Pacer::wait`] returns no sooner than the delay
/// after the previous one.
pub struct Pacer<C: Clock> {
    clock: C,
    delay: Duration,
    last: Option<Duration>,
}

impl<C: Clock> Pacer<C> {
    /// A pacer with the given gap, raised to [`MIN_DELAY`] if lower.
    pub fn new(clock: C, delay: Duration) -> Self {
        Pacer {
            clock,
            delay: delay.max(MIN_DELAY),
            last: None,
        }
    }

    pub fn delay(&self) -> Duration {
        self.delay
    }

    /// Never lowers the gap; raises it if `d` is longer.
    pub fn slow_to(&mut self, d: Duration) {
        self.delay = self.delay.max(d);
    }

    /// Waits until the next request may go out, then marks it as sent.
    pub fn wait(&mut self) {
        if let Some(last) = self.last {
            let next = last + self.delay;
            let now = self.clock.elapsed();
            if now < next {
                self.clock.sleep(next - now);
            }
        }
        self.last = Some(self.clock.elapsed());
    }

    /// Waits `d` (capped at [`MAX_BACKOFF`]) after the wiki asked us to.
    pub fn back_off(&mut self, d: Duration) {
        self.clock.sleep(d.min(MAX_BACKOFF));
    }

    pub fn clock(&self) -> &C {
        &self.clock
    }
}

/// The rules from robots.txt that apply to the crawler.
#[derive(Debug, Clone, Default)]
pub struct Robots {
    rules: Vec<(bool, String)>,
    crawl_delay: Option<Duration>,
}

impl Robots {
    /// Reads robots.txt. Uses the group naming [`ROBOTS_TOKEN`] if there is
    /// one, otherwise the `*` group.
    pub fn parse(text: &str) -> Robots {
        #[derive(Default)]
        struct Group {
            agents: Vec<String>,
            robots: Robots,
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut in_agents = false;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "user-agent" => {
                    if !in_agents {
                        groups.push(Group::default());
                    }
                    in_agents = true;
                    if let Some(g) = groups.last_mut() {
                        g.agents.push(value.to_ascii_lowercase());
                    }
                }
                "allow" | "disallow" => {
                    in_agents = false;
                    if let Some(g) = groups.last_mut()
                        && !value.is_empty()
                    {
                        g.robots.rules.push((key == "allow", value.to_string()));
                    }
                }
                "crawl-delay" => {
                    in_agents = false;
                    if let (Some(g), Ok(secs)) = (groups.last_mut(), value.parse::<f64>())
                        && secs.is_finite()
                        && secs >= 0.0
                    {
                        g.robots.crawl_delay = Some(Duration::from_secs_f64(secs.min(600.0)));
                    }
                }
                _ => in_agents = false,
            }
        }
        let ours = groups
            .iter()
            .position(|g| g.agents.iter().any(|a| a.contains(ROBOTS_TOKEN)))
            .or_else(|| {
                groups
                    .iter()
                    .position(|g| g.agents.iter().any(|a| a == "*"))
            });
        ours.map(|i| groups.swap_remove(i).robots)
            .unwrap_or_default()
    }

    /// Whether a path such as `/void-aura` may be fetched. The longest
    /// matching rule wins, and Allow wins a tie.
    pub fn allowed(&self, path: &str) -> bool {
        let mut best: Option<(usize, bool)> = None;
        for (allow, pattern) in &self.rules {
            if pattern_matches(pattern.as_bytes(), path.as_bytes()) {
                let len = pattern.len();
                best = match best {
                    Some((l, a)) if l > len || (l == len && a) => Some((l, a)),
                    _ => Some((len, *allow)),
                };
            }
        }
        best.is_none_or(|(_, allow)| allow)
    }

    pub fn crawl_delay(&self) -> Option<Duration> {
        self.crawl_delay
    }
}

/// robots.txt matching: a prefix match where `*` is any run of characters
/// and a final `$` anchors the end.
fn pattern_matches(pattern: &[u8], path: &[u8]) -> bool {
    match pattern.first() {
        None => true,
        Some(b'$') if pattern.len() == 1 => path.is_empty(),
        Some(b'*') => (0..=path.len()).any(|i| pattern_matches(&pattern[1..], &path[i..])),
        Some(&c) => path.first() == Some(&c) && pattern_matches(&pattern[1..], &path[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_page_names_only() {
        assert_eq!(Slug::parse("void-aura").unwrap().as_str(), "void-aura");
        assert_eq!(Slug::parse("/Void-Aura#2").unwrap().as_str(), "void-aura");
        assert_eq!(
            Slug::parse("https://aqwwiki.wikidot.com/braeus-quests")
                .unwrap()
                .as_str(),
            "braeus-quests"
        );
        assert!(Slug::parse("https://aqwwiki.wdfiles.com/local--files/x.png").is_none());
        assert!(Slug::parse("https://i.imgur.com/9OzLTIJ.png").is_none());
        assert!(Slug::parse("system:page-tags").is_none());
        assert!(Slug::parse("a.png").is_none());
        assert!(Slug::parse("").is_none());
        assert!(Slug::from_href("http://www.aq.com/").is_none());
        assert!(Slug::from_href("javascript:;").is_none());
        assert!(Slug::from_href("/system:page-tags/tag/ac#pages").is_none());
        assert!(Slug::from_href("/local--files/image-tags/acsmall.png").is_none());
        assert_eq!(
            Slug::from_href("/lae-s-quests#HBKnight").unwrap().as_str(),
            "lae-s-quests"
        );
    }

    #[test]
    fn robots_wildcards_and_groups() {
        let text = "User-agent: *\nDisallow: /*/p/*/p/\nDisallow: /*_p/*_p/\n\n\
                    Sitemap: https://aqwwiki.wikidot.com/sitemap.xml\nUser-agent: voltron\nDisallow: /\n";
        let r = Robots::parse(text);
        assert!(r.allowed("/void-aura"));
        assert!(!r.allowed("/forum/p/1/p/2/"));
        assert!(r.allowed("/forum/p/1/"));

        let ours = Robots::parse(
            "User-agent: *\nDisallow:\n\nUser-agent: BattleBook\nDisallow: /secret\nCrawl-delay: 10\n",
        );
        assert!(!ours.allowed("/secret-page"));
        assert!(ours.allowed("/void-aura"));
        assert_eq!(ours.crawl_delay(), Some(Duration::from_secs(10)));

        let longest = Robots::parse("User-agent: *\nDisallow: /a\nAllow: /a-b$\n");
        assert!(longest.allowed("/a-b"));
        assert!(!longest.allowed("/a-bc"));
        assert!(Robots::parse("").allowed("/anything"));
    }
}
