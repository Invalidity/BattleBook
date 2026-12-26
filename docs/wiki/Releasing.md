# Releasing

1. Bump `version` in the workspace `Cargo.toml` in a pull request and merge
   it into `main`.
2. Tag that commit with the same version and push the tag:
   ```sh
   git tag v0.2.0
   git push origin v0.2.0
   ```
   Once the repository's rulesets are on (see
   [`.github/rulesets`](../../.github/rulesets/README.md)), only admins can
   push `v*` tags.
3. The Release workflow runs the tests, builds the Windows zip and the Linux
   tarball, and publishes both on a GitHub Release with `SHA256SUMS.txt` and
   notes generated from the merged pull requests. It stops if the tag doesn't
   match the version in `Cargo.toml`.

Running the Release workflow by hand from the Actions tab builds the same
archives as workflow artifacts and publishes nothing. Use it to check a build
before tagging.

Before tagging, check that everyone whose change is in the release is in
[CONTRIBUTORS.md](../../CONTRIBUTORS.md). Labels on merged pull requests
(`bug`, `data`, `enhancement`) sort them into sections of the notes; see
`.github/release.yml`.
