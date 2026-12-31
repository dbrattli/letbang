# Releasing

[EasyBuild.ShipIt](https://github.com/easybuild-org/EasyBuild.ShipIt) turns the
[Conventional Commits](https://www.conventionalcommits.org/) on `main` into releases.
Both crates always have the same version.

1. Push to `main`. If there is something to release, the `Publish` workflow opens or
   updates a pull request, which raises the versions and adds to `CHANGELOG.md`.
2. Squash and merge that pull request when you want to release, and keep its title. The
   commit must start with `chore: release `, which a merge commit does not.
3. The workflow then runs the tests, without access to secrets, publishes `letbang-macros` and `letbang` to
   crates.io, and creates the tag and GitHub release. If it fails, run it again: it
   skips what is already published.

A published version cannot be replaced.

## Versions

| Commit | Next version |
|---|---|
| `fix:` | Patch, such as 0.1.1 |
| `feat:`, `perf:` | Minor, such as 0.2.0 |
| Any type with `!` | Major, such as 1.0.0 |

Other types do not cause a release. ShipIt has no special rule for versions before 1.0,
so a breaking change goes straight to 1.0.0. To release it as 0.2.0 instead, add this to
the header of `CHANGELOG.md`, and ShipIt removes it again:

```yaml
force_version: 0.2.0
```

ShipIt reads the current version from the newest heading in `CHANGELOG.md`, which must have
a date, as in `## 0.1.0 - 2026-12-31`.

Run `just shipit` to preview the next release. It needs the .NET SDK.

## Setup

- The repository secret `CARGO_REGISTRY_TOKEN` is an API token from crates.io that may
  publish new crates and updates.
- In the repository's settings, under Actions and then General, "Allow GitHub Actions to
  create and approve pull requests" must be on.
- After the first release, replace the token with
  [trusted publishing](https://crates.io/docs/trusted-publishing), for the workflow
  `publish.yml` and the environment `crates-io`, and delete the secret.
