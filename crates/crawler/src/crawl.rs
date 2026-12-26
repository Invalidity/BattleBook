//! The crawl loop: take the next page from the queue, read it from the cache
//! or the wiki, store what it says and queue what it needs.

use crate::fetch::{Fetched, Fetcher};
use crate::parse::{self, ExtractError, Parsed};
use crate::polite::Slug;
use crate::store::{Job, Store};

#[derive(Debug, Clone)]
pub struct Options {
    /// Most requests to the wiki in this run. Cache hits don't count.
    pub max_fetches: usize,
    /// How far to follow prerequisites from a seed. An item's merge
    /// materials are one step; an item, its quest and the quest's items are two.
    pub max_depth: u32,
    /// Pages older than this (seconds) are fetched again.
    pub max_age: i64,
    /// Tries per page across runs before it is marked failed.
    pub max_attempts: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            max_fetches: 100,
            max_depth: 10,
            max_age: 30 * 24 * 3600,
            max_attempts: 3,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub fetched: usize,
    pub from_cache: usize,
    pub missing: usize,
    pub failed: usize,
    pub stopped_at_limit: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum CrawlError {
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
}

/// Crawls until the queue is empty or `max_fetches` requests have gone out.
/// Stopping at any point is safe: the next run carries on.
pub fn run<F: Fetcher>(
    store: &mut Store,
    fetcher: &mut F,
    opts: &Options,
    now: &dyn Fn() -> i64,
    log: &mut dyn FnMut(&str),
) -> Result<Report, CrawlError> {
    let mut report = Report::default();
    while let Some(job) = store.next_job()? {
        let t = now();
        let fresh = |at: i64| t - at < opts.max_age;

        if let Some(cached) = store.cached(&job.slug)?
            && fresh(cached.fetched_at)
        {
            let parsed = parse::parse(&cached.page);
            // Saved again so a parser fix reaches stored pages on `refresh`
            // without asking the wiki for them.
            store.put_page(&cached.page, &parsed, cached.fetched_at)?;
            follow(store, &job, &parsed, opts)?;
            store.finish(&job.slug, "done", None)?;
            report.from_cache += 1;
            continue;
        }
        if store.missing_since(&job.slug)?.is_some_and(fresh) {
            store.finish(&job.slug, "missing", Some("no such page on the wiki"))?;
            report.missing += 1;
            continue;
        }
        if report.fetched >= opts.max_fetches {
            report.stopped_at_limit = true;
            break;
        }

        report.fetched += 1;
        match fetcher.fetch(&job.slug) {
            Ok(Fetched::Page(html)) => match parse::extract(&job.slug, &html) {
                Ok(page) => {
                    let parsed = parse::parse(&page);
                    store.put_page(&page, &parsed, t)?;
                    follow(store, &job, &parsed, opts)?;
                    store.finish(&job.slug, "done", None)?;
                    log(&format!(
                        "{} [{}] {}",
                        job.slug,
                        page.kind.as_str(),
                        page.title
                    ));
                }
                Err(ExtractError::Missing) => missing(store, &job, t, &mut report, log)?,
                Err(e) => fail(store, &job, &e.to_string(), opts, &mut report, log)?,
            },
            Ok(Fetched::NotFound) => missing(store, &job, t, &mut report, log)?,
            Ok(Fetched::Disallowed) => {
                store.finish(&job.slug, "disallowed", Some("robots.txt"))?;
                log(&format!("{}: skipped, robots.txt disallows it", job.slug));
            }
            Err(e) => fail(store, &job, &e.to_string(), opts, &mut report, log)?,
        }
    }
    Ok(report)
}

fn missing(
    store: &mut Store,
    job: &Job,
    t: i64,
    report: &mut Report,
    log: &mut dyn FnMut(&str),
) -> rusqlite::Result<()> {
    store.put_missing(&job.slug, t)?;
    store.finish(&job.slug, "missing", Some("no such page on the wiki"))?;
    report.missing += 1;
    log(&format!("{}: no such page", job.slug));
    Ok(())
}

fn fail(
    store: &mut Store,
    job: &Job,
    error: &str,
    opts: &Options,
    report: &mut Report,
    log: &mut dyn FnMut(&str),
) -> rusqlite::Result<()> {
    let attempts = store.retry_later(&job.slug, error)?;
    if attempts >= opts.max_attempts {
        store.finish(&job.slug, "failed", Some(error))?;
        report.failed += 1;
    }
    log(&format!(
        "{}: {error} (try {attempts} of {})",
        job.slug, opts.max_attempts
    ));
    Ok(())
}

/// Queues what a page needs, in the same tier one step deeper.
fn follow(store: &mut Store, job: &Job, parsed: &Parsed, opts: &Options) -> rusqlite::Result<()> {
    let depth = job.depth + 1;
    if depth > opts.max_depth {
        return Ok(());
    }
    let mut next: Vec<Slug> = Vec::new();
    match parsed {
        Parsed::Item(info) => {
            next.extend(info.recipes.iter().flatten().map(|l| l.slug.clone()));
            for q in &info.reward_from {
                store.want_quest(&q.page, &q.quest)?;
                next.push(q.page.clone());
            }
            next.extend(info.dropped_by.iter().map(|l| l.slug.clone()));
        }
        Parsed::Quests(quests) => {
            // Only the quests an item asked for, unless the page itself was
            // a seed or request.
            let wanted = store.wanted_quests(&job.slug)?;
            // A name that no quest here has: the item page only named this
            // page, so it's the quests that reward the item.
            let mut items: Vec<String> = Vec::new();
            for w in &wanted {
                if !quests.iter().any(|q| same_quest(w, &q.name)) {
                    items.extend(store.items_from_quest(&job.slug, w)?);
                }
            }
            for q in quests {
                let rewards = || {
                    let mut given = q.rewards.iter().chain(&q.random);
                    given.any(|l| items.iter().any(|i| i == l.slug.as_str()))
                };
                if job.depth == 0 || wanted.iter().any(|w| same_quest(w, &q.name)) || rewards() {
                    next.extend(q.required.iter().map(|l| l.slug.clone()));
                }
            }
        }
        // Shops and monsters are leaves: an item page already lists its merge
        // and its drops, and monster drop lists would fan out to everything.
        Parsed::Shop(_) | Parsed::Monster { .. } | Parsed::Nothing => {}
    }
    next.retain(|s| s != &job.slug);
    for slug in next {
        store.enqueue(&slug, job.tier, depth, Some(&job.slug))?;
    }
    Ok(())
}

/// Quest names as an item page and the quest page spell them.
pub fn same_quest(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>()
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    norm(a) == norm(b)
}
