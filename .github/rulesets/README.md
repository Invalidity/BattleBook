# Rulesets

GitHub rulesets for BattleBook, ready to import. GitHub enforces rulesets on
public repositories, and on private ones only with a paid plan. To apply
them: Settings → Rules → Rulesets → New ruleset → Import a ruleset, once per
file.

## `main.json`, the default branch

- No deleting `main` and no force-pushes.
- Changes go through a pull request, merged by squash only, which keeps the
  history linear, one commit per pull request.
- Every review thread must be resolved before merging. No approving review is
  required, since the maintainer is the only reviewer today; raise
  `required_approving_review_count` when there are more.
- CI must pass: `fmt`, `data` and `build and test` on Linux and Windows.
- Repository admins can bypass the rules, but only inside a pull request
  (`bypass_mode: pull_request`), never by pushing to `main` directly.

The bypass matters for one case: CI skips pull requests that change only
Markdown, `docs/wiki` or `docs/img` (see `paths-ignore` in
`.github/workflows/ci.yml`), so the required checks never report on them.
An admin merges those with the bypass; everyone else's docs-only pull
requests wait for the maintainer.

## `release-tags.json`, the `v*` tags

Pushing a `v*` tag publishes a release (`.github/workflows/release.yml`), so
only admins may create, move or delete release tags. See
[Releasing](../../docs/wiki/Releasing.md).

## Also set by hand

- Settings → General → Pull Requests → **Automatically delete head
  branches**, so merged branches go away on their own.
- In the same place, allow squash merging only, to match `main.json`.
