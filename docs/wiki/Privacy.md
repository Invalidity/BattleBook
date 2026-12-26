# Privacy

## Today

The app makes no network requests. It shows the Ultra data built into it, or
a file you choose. Your theme, your Resets ticks, your Ledger goals and
counts, and your team's plan for the Ultra Helper with the names you type
there are saved in small files on your PC, `app.json`, `resets.json`,
`ledger.json` and `helper.json` in `%APPDATA%\BattleBook` (`~/.config/battlebook` on Linux).
It has no accounts, collects nothing and sends no
telemetry or crash reports.

## Live Mode

Live Mode reads network traffic on your own PC through Npcap (libpcap
on Linux), only between Start and Stop, and never sends anything. It saves two text files in a `recordings` folder next
to the exe: the session log and a list of commands BattleBook doesn't read
yet. Before saving, it removes login, system and chat messages, hides
account details, tokens and addresses, and swaps player names for player1,
player2 and so on. It doesn't upload the files; sharing them is up to you,
and they're worth a read first.

The overlay draws aura icons from the game client file the
Artix Game Launcher keeps in its cache (`%APPDATA%\Artix Game Launcher\Cache`).
It only reads that cache, and saves the icons it draws in
`%LOCALAPPDATA%\BattleBook\icons`. Nothing from it leaves your PC.

## Wiki crawler

`battlebook-crawler` is a separate command-line tool; the app doesn't run
it. When you run it, it requests public pages from `aqwwiki.wikidot.com`
only, one every few seconds, with a user agent that names BattleBook. It
sends nothing about you beyond what any web request carries (your IP address
reaches the wiki's host, Wikidot). It stores the pages in a SQLite file on
your computer (`aqw.sqlite` by default) and uploads nothing. See
[Wiki crawler](Wiki-crawler.md). BattleBook's own copy of that data will
ship as a release download.

## Planned features

- **Character import:** reads your public character page by the name you
  type. It never asks for your password, and what it reads stays on your
  computer.

If a future feature needs to send anything anywhere, this page will say what
and why before that feature ships.

## The repository

GitHub's own privacy policy covers anything you post in issues and pull
requests.
