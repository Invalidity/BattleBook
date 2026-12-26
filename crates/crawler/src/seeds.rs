//! The pages a crawl starts from: `data/crawl/seeds.yaml` (most-farmed items,
//! then niche items) and `data/crawl/requests.yaml` (items players asked for).

use serde::Deserialize;

use crate::polite::Slug;
use crate::store::{Store, Tier};

/// The seed list built into the crawler.
pub const BUILTIN_SEEDS: &str = include_str!("../../../data/crawl/seeds.yaml");
/// The request list built into the crawler.
pub const BUILTIN_REQUESTS: &str = include_str!("../../../data/crawl/requests.yaml");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seed {
    pub slug: String,
    #[serde(default)]
    pub why: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeedFile {
    #[serde(default)]
    pub farmed: Vec<Seed>,
    #[serde(default)]
    pub niche: Vec<Seed>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub slug: String,
    #[serde(default)]
    pub requested_by: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestFile {
    #[serde(default)]
    pub requests: Vec<Request>,
}

#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error("{0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("not a wiki page name: {0:?}")]
    BadSlug(String),
    #[error("listed twice: {0}")]
    Duplicate(String),
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
}

/// The seeds in crawl order, each with its tier. Checks every slug and
/// refuses duplicates across both files.
pub fn plan(seeds: &str, requests: &str) -> Result<Vec<(Slug, Tier)>, SeedError> {
    let seeds: SeedFile = serde_yaml_ng::from_str(seeds)?;
    let requests: RequestFile = serde_yaml_ng::from_str(requests)?;
    let mut out: Vec<(Slug, Tier)> = Vec::new();
    let all = seeds
        .farmed
        .iter()
        .map(|s| (&s.slug, Tier::Farmed))
        .chain(seeds.niche.iter().map(|s| (&s.slug, Tier::Niche)))
        .chain(requests.requests.iter().map(|r| (&r.slug, Tier::Request)));
    for (raw, tier) in all {
        let slug = Slug::parse(raw).ok_or_else(|| SeedError::BadSlug(raw.clone()))?;
        if out.iter().any(|(s, _)| *s == slug) {
            return Err(SeedError::Duplicate(slug.to_string()));
        }
        out.push((slug, tier));
    }
    Ok(out)
}

/// Queues the seeds. Safe to run again: queued pages keep their place.
pub fn queue(store: &mut Store, plan: &[(Slug, Tier)]) -> Result<usize, SeedError> {
    for (slug, tier) in plan {
        store.enqueue(slug, *tier, 0, None)?;
    }
    Ok(plan.len())
}
