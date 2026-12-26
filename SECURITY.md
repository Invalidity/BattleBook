# Security

## Reporting a problem

Report security problems privately, not in a public issue. On GitHub, open
the repository's **Security** tab and choose **Report a vulnerability**. If
that option isn't there, open an issue that asks for a private contact and
leave the details out of it.

Please include what you found, how to reproduce it, and which version or
commit you tested. You'll get a reply once the report has been read, and
credit in the fix's release notes if you want it.

## What counts

- Anything that makes BattleBook run code it shouldn't, for example through
  a crafted `ultras.yaml` or a page the crawler reads.
- A release archive whose contents don't match its tagged commit or its
  checksum.
- Anything that sends data off your computer without the app saying so.

Mistakes in the Ultra data are ordinary issues, not security problems.

## Supported versions

Only the newest release gets fixes.
