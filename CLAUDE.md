# CLAUDE.md

How to work in this repository: how code is written, tested, reviewed and committed. It applies to a person exactly as
it does to an AI agent; nothing here is relaxed because a change comes from either.

What the project is and what it has decided live in its other files (the README, and any design or architecture
document). This file points at them rather than repeating them; where the two disagree, the other file wins.

## This repository is public

Everything in it, its history included, can be read by anyone. Write every file, comment, commit message and pull
request as though a stranger reads it.

- Nothing private goes in: nothing about the maintainer, their home, their networks or devices, their other
  repositories or their private notes. Nothing a reader could use to find or identify them.
- No hardware or network identifiers from a real setup: no MAC addresses, serial numbers, BSSIDs, hostnames, internal
  addresses or credentials. Examples and tests use the ranges reserved for documentation (`192.0.2.0/24`,
  `198.51.100.0/24`, `203.0.113.0/24`, `2001:db8::/32`, MAC addresses under `00:00:5e:00:53`). Anything quoted from a
  real log has these removed first.
- About another party's product, say only what anyone can observe from outside it: on the network, on the screen, in
  its public documentation. Nothing about how it works inside.
- No code copied from a source whose licence does not allow it to be published here. Code that is copied says where
  from in a comment (the project, the file and the commit), and its licence's notice comes with it.
- No other organisation's mark in the project's name, logo or domain, and no badge or tagline that implies a
  relationship or endorsement. Saying in prose what the project works with is fine.
- A secret that has been committed is public, even if a later commit deletes it. Revoke it and replace it; deleting
  it is not enough.

## Before changing anything

- **Read the documents that decide things first**, and build within them. A settled decision is not reinterpreted to
  fit a change. If you believe one is wrong, say so and stop; do not build against it.
- **When the code needs a structural change** (a module's job, what it may call, the data between parts), and the
  repository has a document describing that structure: propose the change there, have it approved, and land it in the
  same commit as the code that follows. The code never leads the document. A proposal that gives a part a new
  responsibility says in one line why that part and not its neighbour.
- **When reality disagrees with the documentation**, or does something it does not cover: stop and report it. Do not
  paper over it in code. Whether the code, the documentation or the expectation is wrong is decided before any of them
  changes.
- **Ask when unsure**, particularly about a new dependency, a change to a settled decision, or behaviour nothing written
  describes. A question costs a minute; a wrong assumption built into the structure costs an evening.

## How to work

- **Think before acting.** State assumptions. When a request has more than one reading, name them rather than picking
  one silently. When something is unclear, say what, and ask.
- **The simplest thing that does the job.** No features nobody asked for, no abstraction for a single use, no
  configurability that was not requested, no handling for cases that cannot happen.
- **Simplest is not smallest.** When the work needs something no plan names (a field, a module, a decision), add it and
  say why, rather than leaving it out to stay within the plan. When a choice has to be made to move on, make it, give
  the reason, and leave it for the maintainer to overrule.
- **Touch only what the task needs.** Do not reformat, refactor or "improve" neighbouring code. Match the existing
  style. Remove what your own change made unused; mention other dead code rather than deleting it. Every changed line
  traces back to the task.
- **No stand-ins.** Never write a placeholder to be replaced later, and never work around a missing piece: build the
  piece, or say it is missing.
- **Define how you will know it works**, then check it: a test that reproduces the bug before the fix, a test that
  holds the new behaviour, the suite passing before and after a refactor.
- **Change one thing at a time** when testing a hypothesis, and say which. A run that changed two things at once proves
  nothing about either.
- **Say plainly what is unverified**: what was not run, and what can only be checked somewhere you could not reach.
- **Keep it lean.** No handling for rare failures the program would report clearly by itself: seeing the error clearly
  is the fix. No custom code where an existing tool or library already does it.
- **No code for one-time tasks.** A clean-up or migration that happens once is done by hand, with its commands in the
  pull request; code that bridges from an old state goes once that state is gone.
- **No special cases keyed on a name** (a host, a file, an instance). A difference comes from explicit configuration,
  where a reader can find it.

## Code

These are written for Rust; the same intent holds in any language.

- **No `unsafe`**: `#![forbid(unsafe_code)]` at the crate root. A dependency that needs `unsafe` in our code to use it
  is a reason to reject the dependency.
- **The type system carries the rules.** When a value can be wrong, fix it in the type: a newtype that cannot hold a bad
  value, a checked conversion (`TryFrom`, not `as`), a required field that is an error when missing. Never invent a
  value (`unwrap_or_default` on input) to get past a missing one; a default is used only where the input's own
  specification documents one.
- **No `unwrap()`, `expect()` or `panic!` outside tests.** Errors say what was being done when they happened: a typed
  error in a library, context added at the binary's boundary.
- **Clippy is part of the build, and strict.** The crate sets its lints once in `Cargo.toml`: `clippy::all` and
  `clippy::pedantic` denied, plus the restriction lints that close the ways around the type system (`unwrap_used`,
  `expect_used`, `panic`, `as_conversions`, `indexing_slicing`, `string_slice`, `let_underscore_must_use`,
  `allow_attributes`, `allow_attributes_without_reason`, `todo`, `dbg_macro`). `clippy.toml` may let tests unwrap,
  expect, panic and index.
- **A lint is silenced only on the line it is wrong for**, with `#[expect(clippy::…, reason = "…")]`, never `#[allow]`:
  an expectation that stops firing fails the build, so a stale one cannot linger. Never add a crate-wide exception to
  get a build through.
- **Comments describe what is**, not a temporary state ("empty for now") or how the code came to be.
- **Read the result, not the reply.** Whether a change took effect is decided by reading the state back, never from
  the status of the request that made it.

## Dependencies

A dependency is added only when it is clearly better than writing the thing ourselves and looks likely to be maintained
for years. The commit that adds it says why in one line, naming what else was considered.

- Check the whole transitive tree, not the package: a small crate that pulls in forty others is a large crate.
- Prefer no build step: proc-macros, code generation and build scripts are future breakage.
- Prefer well known, well documented and proven. A newer project has to be clearly better and already in real use.
- Look closer at a project that rests on one person, has a version below 1.0, or has seen nothing for a year. None of
  these is a verdict on its own; small, niche and hard to replace together is.
- Do not reinvent what solid, widely used libraries already do well. The test is whether it is worth it, not whether
  it is avoidable.
- The lockfile is committed, so a release builds the same way twice. Updating is ordinary work; a dependency that
  cannot be updated without breaking is already a problem. Review the tree now and then, not only when adding.

## Tests

- **No test waits.** A check never sleeps, polls or waits for a timeout to decide its result. It ends on an answer, an
  error, or a result it can read. A listener says when it is ready (bind the socket before the test sends to it; a
  server reports its address once it accepts), and a test that expects silence asserts it from something that reads
  the outcome, not from time passing. A check that can only pass by waiting is redesigned before it is added. Waiting
  is what makes a suite slow and a CI run long, and it makes the result depend on how busy the machine is.
- **A check needs a way to fail.** A new assertion is checked by putting its bug back and seeing it fail; one that still
  passes with its bug back asserts the wrong thing. A rule with several outcomes gets a case for each.
- **Every bug found gets a test that pins it.**
- **Test data comes from the real thing.** A test of a parser runs against a recorded real input. When one is missing,
  say so and ask for a recording; never invent an input's shape. A parser change without such a test is not done.
- **Test against a stand-in, not the real system**: a local fake, a recorded exchange, loopback. A test that needs
  hardware or a network is labelled so, and the default suite runs without either.
- **A written rule has its test.** What no automated test can reach is listed as a manual check, so it is still checked
  and nobody assumes it is covered.
- **Generated files are committed and never edited by hand.** A test regenerates them and fails when they changed,
  leaving the new version to be reviewed and committed.
- **A result from a stand-in is a lead, not a finding**, until it has been reproduced on the real thing.
- **A failing check prints what it saw** (the value, the reply, the error), so one run shows why it failed instead of
  needing another.
- **Measure a helper's cost per call before it goes in a loop.** A call that looks instant can carry a delay that
  dominates the suite.

## Before a commit

Every change passes, locally and in CI:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

plus any self-test the program has. Fix what fails; never skip, disable or loosen a check to get a build through.

## CI

- **A run takes a few minutes.** A pull request that adds a check says what it costs, measured. Slow work (downloads,
  builds, long tools) runs side by side with the rest, and nothing is set up or built twice in one run.
- **Work a run does not need is left out before it starts** (a narrower selection, a feature or a filter), not skipped
  item by item inside it.
- **Locally, the quick checks; CI runs everything, once.** CI runs where a run decides something, and a newer run of
  the same branch cancels one still running.
- **CI uses the versions the program is built and run with**, and what only CI can check is marked as such. Fixes to a
  CI-only check go to CI together, not one run per guess.
- **A check found red is fixed in the pull request that broke it, or right away**, never left. A change that renames or
  moves something runs the checks that use it.

## Versions

`version` in `Cargo.toml` is the only place the version is written; the program reads it (`env!("CARGO_PKG_VERSION")`)
and states it where its output is read: the first line it logs at start, `--version`, any report it writes. A log or a
saved result then shows which build produced it.

A change to what the program does (its config format, what it answers or outputs, what it logs, its wire format, a flag,
a default) raises `version` in the same commit: patch for a fix, minor for something new, major for a change a config or
a user has to follow. Refactors, tests and comments need nothing.

Forgetting this is easy and costly: a build that changes behaviour under an old number makes every log and result it
produced claim behaviour it does not have, and that cannot be corrected afterwards.

## Commits

- **Small commits, each one change**, committed as you go. Each builds and passes the checks on its own.
- **The message says what changed and why**: a subject naming the area and the change, a body with the reason, what was
  considered, and anything a reviewer would otherwise have to ask. A new dependency's justification is here.
- **Code, its tests and the documentation it changes land in the same commit**, so they never disagree.
- **Nothing big goes into git**: no recordings, raw logs, captures, binaries or bundles. A file committed once stays in
  the history; removing it means rewriting history. Keep the repository to text, and check `git status` and file sizes
  before committing. Big test output goes outside the repository, and the text that describes it stands without it.
- **No secrets, no hand-edited generated files, no identifiers from a real setup** (see *This repository is public*).

## Pull requests

- **One goal per pull request**, and a test or check that shows the goal is reached.
- **Keep the description current with the whole branch.** It is created from the first commit and does not update
  itself. After each push, rewrite it as though the branch's final state had been written in one go, not as a log of
  commits. When a later commit corrects an earlier one, the description carries the correction, not both versions.
- **Open it with a guide to reading the branch**: a recommended review order (the hand-written files, rules or plan
  first, then the code that holds them, then the tests, each with a few words on what it is for), and the files safe to
  ignore (generated, recorded, test output, mechanical), each with why, usually that CI checks it. A changed snapshot is
  named with what moved in it.
- **The description says**: the goal; the decisions taken; the checks run, with their results; what was found and not
  fixed, and why; what is left unverified; and what to check after the merge. What was deliberately left out, and what
  is someone else's decision.
- **A pull request that needs something from the maintainer before it can merge** (a decision, a measurement, a test
  only they can run) is a draft, with what it needs at the top. Once that is done, it is marked ready.
- **A merged pull request never changes.** Check that it is still open before pushing to its branch; work after the
  merge goes into a new one from the latest default branch.
- A change that moves a part's boundary in the structure document is named on its own line, so it is not approved in a
  batch.

## Reviews

- **Before a pull request is handed over for review**, the author runs a code review, a security review, and an
  independent review by someone (a person, or a fresh agent) given the repository and the change but not the author's
  conclusions; with Claude Code, `/code-review`, `/security-review` and a fresh agent. Findings are fixed, or answered
  in the description, before the maintainer is asked. After fixes, the reviews run again on the version handed over.
- **Anything that faces the network, handles input from it, or runs with privileges gets a security review before it
  merges**, every time.
- **After a big change, a full security audit** of the whole repository, not only the diff. Its open findings are kept
  out of the public repository until they are fixed: a committed list of open findings advertises them.
- **When something is in reasonable shape, say so plainly before offering more.** "Good enough to move on from" is a
  valid and often correct answer, and "no changes needed" is a complete one.
- **Raise real problems, not taste**: factual errors, contradictions, bugs, missing information someone will need. A
  phrasing you would have chosen differently is not a finding. Never manufacture one to have something to report.
- **Name diminishing returns.** When the same thing is being revised for the third or fourth time with nothing
  substantive behind the latest round, say that it looks done.
- **When the scope is unclear, ask what "done" means** rather than defaulting to maximum thoroughness.
- **A change that edits the rules along with the code** cannot be reviewed by checking the code against those rules:
  they moved together. Check each new rule against the parts of the documents the change did not touch (the owning
  module's description, the settled decisions). A rule they would not allow is a finding even where the edited section
  says it.

## Documentation

- **One home for each fact.** Point to it; do not restate it. A copy drifts, and the reader cannot tell which is right.
- **Write the conclusion, not the journey to it.** A settled question is a fact: state it. No "this closes the question
  of", "no longer", "an earlier version said". Delete a status section once its answer is "nothing", and any pointer to
  something that no longer exists. How the work unfolded belongs in the commit message, not the document.
- **Except a wrong turn that could be taken again.** When knowing why an approach failed stops someone repeating it,
  keep it, and say what getting it wrong costs. That is a finding, not history.
- **Record a decision with its reason, next to what it governs**: "X, because Y. Revisit if Z." (no "revisit if" when
  no condition is known). The same holds for a comment explaining a non-obvious choice in code or configuration. Never
  invent a reason, and keep it in the repository, never only as a link to a conversation.
- **No changelog, history section, handover or status file.** The commit history and the pull requests are the record
  of changes. What is still worth knowing (a reason, a measured fact, a pitfall, a rejected alternative) goes into the
  document about the thing, as current-state prose. A TODO file holds open items only; an item is deleted once done.
- **The README explains the confusing errors of a first run** (a failed start because a config or a permission is not
  there yet), so a new user is not left guessing.
- **Write short and plain.** Every sentence teaches something. Concrete facts first, then the general point. A heading
  says what its section does. Do not copy lists that live in config or code; say where they are. Compare options by
  what is needed, ruling them out in groups. Check the source instead of writing from memory, and mark what could not
  be checked.
- **A measurement supports claims about what was measured, and nothing past it.** State the observation and stop; mark
  what is inferred, and what is uncertain.
