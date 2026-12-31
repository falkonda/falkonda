# GitHub: checks, releases, settings

- The circuit boards were the repository `falkonda-ecad` until 31 December 2026, and lie in `ecad/` of `falkonda/falkonda` since then. All about
  GitHub stands in `.github` of that repository. A branch of the old one comes over with `git format-patch` there and
  `git am --directory=ecad` here.
- `.github/workflows/boards.yml` runs clippy and all tests of this folder, on Linux for each pull request that touches it, on Windows on main and by hand; texts and pictures
  alone skip both. It also builds with the oldest Rust that `Cargo.toml` names, and `cargo deny check` looks at the libraries: known
  holes, licences, sources (`deny.toml`). Of clippy, only the
  mistakes clippy is sure of fail (its "correctness" group), its many warnings don't. There is no check of the format:
  much of the code is laid out by hand.
- The job "Boards passed" stands for all the others there, so that jobs can be renamed.
- `test.yml` builds the whole of Falkonda and runs with each change here too, as the board app is part of it.
  A pull request that changes only this folder and the lists of packages runs it on Linux alone and without the importer; Windows and the importer follow on main.
- The downloads are those of the whole Falkonda (`release.yml`), with the command alone beside them ([windows](windows.md), [user-guide](user-guide.md)).
- What is published reaches every installed Falkonda within hours of use ([renewing](renewing.md)). The names of the files must stay.
- Only GitHub's own actions (`actions/...`) are used, the organization allows no others; other programs are fetched by version, with their checksum
  where there is one.
- `dependabot.yml` asks for newer libraries once a month, small steps only, and for security holes at once. Green checks
  are not enough to merge one: look in the notes why a version is pinned (`clipper2-rust` must stay at 2.0.0).
- `falkonda/falkonda` names its contents by SHA-256. Cargo can't take a repository like that as a dependency by git, nor `cargo install --git`: clone
  it and use paths.
- Reports, ideas and questions about all of Falkonda go into the issues of `falkonda/falkonda`, whose forms ask what it is about. "New issue" in the
  other repositories only leads there (`.github/ISSUE_TEMPLATE/config.yml`). One that lands elsewhere is moved there: GitHub keeps its comments and forwards the old address.
- Pages that all repositories share (security, help, conduct, the page of the organization) are in the repository
  `.github` of the organization.
