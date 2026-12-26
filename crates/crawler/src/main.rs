//! `battlebook-crawler`: crawls the AQW Wiki into a local SQLite file.
//!
//! Run `battlebook-crawler help` for the commands.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use battlebook_crawler::polite::{DEFAULT_DELAY, MIN_DELAY, USER_AGENT};
use battlebook_crawler::store::NOTICE;
use battlebook_crawler::{
    HttpFetcher, Options, Slug, Store, SystemClock, Tier, crawl, export, seeds, tree,
};

const HELP: &str = "\
battlebook-crawler: reads the AQW Wiki slowly into a local SQLite file

USAGE
  battlebook-crawler [--db FILE] COMMAND [OPTIONS]

COMMANDS
  crawl     Queue the seeds and requests, then crawl. Stop it any time
            (Ctrl+C); the next run carries on where it left off.
              --limit N         most requests to the wiki this run (default 100)
              --delay SECS      seconds between requests (default 4, at least 2)
              --max-depth N     how far to follow prerequisites (default 10)
              --max-age DAYS    fetch cached pages again after this (default 30)
              --seeds FILE      seed list (default: the built-in data/crawl/seeds.yaml)
              --requests FILE   request list (default: the built-in data/crawl/requests.yaml)
  request SLUG...
            Queue pages players asked for, after the seeds. A slug is the
            page name from the wiki address, e.g. void-aura.
  status    What's queued, done and failed.
  tree SLUG [--depth N]
            Print what an item needs, from the pages crawled so far.
  export [--out FILE]
            Write the item data file the app's Ledger page reads (default
            aqw-items.json). Stored pages are read again first with this
            version's parser. Asks the wiki for nothing.
  refresh   Queue every page again. On the next crawl, fresh pages are parsed
            again from the cache; pages older than --max-age are fetched again.
  credits   The license and the wiki pages the data comes from.
  help      This text.

  --db FILE defaults to aqw.sqlite in the current folder.

The data comes from the AQW Wiki and is licensed CC BY-SA 3.0.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("battlebook-crawler: {e}");
            ExitCode::FAILURE
        }
    }
}

struct Args {
    rest: Vec<String>,
}

impl Args {
    /// Removes `--name VALUE` and returns the value.
    fn take(&mut self, name: &str) -> Result<Option<String>, String> {
        let Some(i) = self.rest.iter().position(|a| a == name) else {
            return Ok(None);
        };
        if i + 1 >= self.rest.len() {
            return Err(format!("{name} needs a value"));
        }
        let value = self.rest.remove(i + 1);
        self.rest.remove(i);
        Ok(Some(value))
    }

    fn take_num<T: std::str::FromStr>(&mut self, name: &str) -> Result<Option<T>, String> {
        self.take(name)?
            .map(|v| {
                v.parse::<T>()
                    .map_err(|_| format!("{name}: not a number: {v}"))
            })
            .transpose()
    }

    fn done(self) -> Result<(), String> {
        match self.rest.first() {
            Some(extra) => Err(format!(
                "unexpected argument: {extra} (see `battlebook-crawler help`)"
            )),
            None => Ok(()),
        }
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn run(args: Vec<String>) -> Result<(), String> {
    let mut args = Args { rest: args };
    let db = PathBuf::from(args.take("--db")?.unwrap_or_else(|| "aqw.sqlite".into()));
    if args.rest.is_empty() {
        print!("{HELP}");
        return Ok(());
    }
    let command = args.rest.remove(0);
    if matches!(command.as_str(), "help" | "--help" | "-h") {
        print!("{HELP}");
        return Ok(());
    }
    let open = || {
        Store::open(&db).map_err(|e| {
            format!(
                "can't open {}: {e} (is another crawler using it?)",
                db.display()
            )
        })
    };

    match command.as_str() {
        "crawl" => {
            let defaults = Options::default();
            let opts = Options {
                max_fetches: args.take_num("--limit")?.unwrap_or(defaults.max_fetches),
                max_depth: args.take_num("--max-depth")?.unwrap_or(defaults.max_depth),
                max_age: args
                    .take_num::<i64>("--max-age")?
                    .map(|d| d * 24 * 3600)
                    .unwrap_or(defaults.max_age),
                ..defaults
            };
            let delay = args
                .take_num::<f64>("--delay")?
                .filter(|d| d.is_finite() && *d >= 0.0)
                .map(Duration::from_secs_f64)
                .unwrap_or(DEFAULT_DELAY);
            let seed_text = read_or(args.take("--seeds")?, seeds::BUILTIN_SEEDS)?;
            let request_text = read_or(args.take("--requests")?, seeds::BUILTIN_REQUESTS)?;
            args.done()?;

            let plan =
                seeds::plan(&seed_text, &request_text).map_err(|e| format!("seed list: {e}"))?;
            let mut store = open()?;
            seeds::queue(&mut store, &plan).map_err(|e| e.to_string())?;
            if delay < MIN_DELAY {
                eprintln!(
                    "--delay raised to the minimum, {} seconds",
                    MIN_DELAY.as_secs()
                );
            }
            let mut fetcher = HttpFetcher::new(SystemClock::new(), delay);
            eprintln!(
                "Crawling into {} as \"{USER_AGENT}\", one request every {:.0}s, at most {} requests.",
                db.display(),
                fetcher.delay().as_secs_f64(),
                opts.max_fetches
            );
            let report = crawl::run(&mut store, &mut fetcher, &opts, &now, &mut |line| {
                eprintln!("  {line}")
            })
            .map_err(|e| e.to_string())?;
            eprintln!(
                "Fetched {}, from cache {}, missing {}, failed {}.{}",
                report.fetched,
                report.from_cache,
                report.missing,
                report.failed,
                if report.stopped_at_limit {
                    " Stopped at --limit; run again to carry on."
                } else {
                    " Queue empty."
                }
            );
            print_disambiguations(&store)?;
            Ok(())
        }
        "request" => {
            let slugs: Vec<Slug> = std::mem::take(&mut args.rest)
                .iter()
                .map(|s| Slug::parse(s).ok_or_else(|| format!("not a wiki page name: {s}")))
                .collect::<Result<_, _>>()?;
            if slugs.is_empty() {
                return Err("request needs at least one page name".into());
            }
            let mut store = open()?;
            for s in &slugs {
                store
                    .enqueue(s, Tier::Request, 0, None)
                    .map_err(|e| e.to_string())?;
                println!("queued {s}");
            }
            Ok(())
        }
        "status" => {
            args.done()?;
            let store = open()?;
            let db_err = |e: rusqlite::Error| e.to_string();
            println!(
                "{} pages stored in {}",
                store.page_count().map_err(db_err)?,
                db.display()
            );
            for c in store.queue_counts().map_err(db_err)? {
                println!("  {:<8} {:<10} {}", c.tier, c.state, c.pages);
            }
            let problems = store.problems().map_err(db_err)?;
            if !problems.is_empty() {
                println!("Problems:");
                for (slug, state, error) in problems {
                    println!("  {slug}: {state} {}", error.unwrap_or_default());
                }
            }
            print_disambiguations(&store)?;
            Ok(())
        }
        "tree" => {
            let depth = args.take_num("--depth")?.unwrap_or(12);
            let slug = match args.rest.len() {
                1 => Slug::parse(&args.rest.remove(0)).ok_or("not a wiki page name")?,
                _ => return Err("tree needs one page name".into()),
            };
            let store = open()?;
            let node = tree::build(&store, slug.as_str(), depth).map_err(|e| e.to_string())?;
            print!("{}", tree::render(&node));
            Ok(())
        }
        "export" => {
            let out = PathBuf::from(
                args.take("--out")?
                    .unwrap_or_else(|| battlebook_core::items::ITEM_FILE.into()),
            );
            args.done()?;
            if !db.exists() {
                return Err(format!("no database at {}", db.display()));
            }
            let mut store = open()?;
            store.reparse().map_err(|e| e.to_string())?;
            let book = export::build(&store, now()).map_err(|e| e.to_string())?;
            book.validate().map_err(|e| e.to_string())?;
            if book.items.is_empty() {
                return Err("no items crawled yet, so there is nothing to export".into());
            }
            if let Some(dir) = out.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            std::fs::write(&out, book.to_json()).map_err(|e| format!("{}: {e}", out.display()))?;
            println!(
                "Wrote {} items and {} goals to {} ({}).",
                book.items.len(),
                book.goals.len(),
                out.display(),
                book.license
            );
            let unread = export::unread(&book);
            if !unread.is_empty() {
                println!(
                    "{} needed items have no page in this database, so they show without a way to get them:",
                    unread.len()
                );
                for key in unread {
                    println!("  {key}");
                }
            }
            let quests = export::unread_quests(&store, &book).map_err(|e| e.to_string())?;
            if !quests.is_empty() {
                println!(
                    "{} quest pages aren't in this database, so their quests show without what they take \
                     (`refresh`, then `crawl`, reads them):",
                    quests.len()
                );
                for page in quests {
                    println!("  {page}");
                }
            }
            Ok(())
        }
        "refresh" => {
            args.done()?;
            let mut store = open()?;
            let n = store.requeue_all().map_err(|e| e.to_string())?;
            println!("{n} pages queued again");
            Ok(())
        }
        "credits" => {
            args.done()?;
            let store = open()?;
            println!("{NOTICE}\n");
            for (url, title, credits) in store.credits().map_err(|e| e.to_string())? {
                match credits {
                    Some(c) => println!("{title} <{url}>: {c}"),
                    None => println!("{title} <{url}>"),
                }
            }
            Ok(())
        }
        other => Err(format!(
            "unknown command: {other} (see `battlebook-crawler help`)"
        )),
    }
}

fn read_or(path: Option<String>, builtin: &str) -> Result<String, String> {
    match path {
        Some(p) => std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}")),
        None => Ok(builtin.to_string()),
    }
}

fn print_disambiguations(store: &Store) -> Result<(), String> {
    let pages = store.disambiguations().map_err(|e| e.to_string())?;
    if !pages.is_empty() {
        println!("These seeds are disambiguation pages; list the exact item page instead:");
        for p in pages {
            println!("  {p}");
        }
    }
    Ok(())
}
