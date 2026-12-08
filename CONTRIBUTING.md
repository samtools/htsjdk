# Contributing to HTSJDK

htsjdk sits underneath a lot of genomics software: GATK, Picard, IGV, fgbio and many other tools read and write their files through it. A change here reaches all of their users, so we are careful about what goes in, and how.

We welcome engagement, and the most useful contributions are often not code. This page explains what helps most, when to open a pull request and when to open an issue instead, and how we treat AI-assisted work. Building and testing are covered at the end, and releasing is in [RELEASING.md](RELEASING.md). Everyone taking part is expected to follow our [Code of Conduct](CODE_OF_CONDUCT.md).

## In short

- **Issues and test cases are the most valuable contributions right now.** A well-researched issue with a reproducible failing test is often worth more to us than a pull request.
- **Open an issue before a pull request**, unless you are in one of the groups listed under [Who can open a pull request](#who-can-open-a-pull-request). Pull requests that nobody invited may be closed without review.
- **AI-assisted work is accepted, and is the norm in htsjdk, but a person is responsible for every issue and pull request.** That person must understand the change, make its decisions and stand behind it. AI-generated pull requests without significant evidence of human engagement will be closed.
- **We treat a pull request as a detailed description of a problem plus one possible solution**, not as a request to merge that code. We may ask for major changes, or write our own version and credit you for it.

## What helps most

Writing code is cheap now; reviewing it is not. Maintainer time is what this project is short of, so the contributions that save it help most:

- **A good issue.** Tell us what you were doing and what went wrong. Include the smallest input that shows the problem: ideally a few lines of code, or a failing test, that build it; otherwise a tiny file. Say what the relevant [specification](https://github.com/samtools/hts-specs) says, and what samtools, bcftools or htslib do with the same input. Say who is affected and how badly.
- **A failing test case.** A test that fails on master and should pass is a precise statement of a bug. Post it in the issue.
- **Evidence on an existing issue.** Many open issues are waiting on a decision rather than on code. Real-world data showing how often a problem occurs, or what breaks when it does, helps us make that decision.
- **A pull request we have asked for.** See below.

Pull requests don't get priority over issues: we work through both as time allows.

## Pull requests

### Who can open a pull request

You can open a pull request without asking first if you are:

- someone the maintainers know;
- someone with a history of positive contributions to htsjdk and/or other projects in the [samtools organisation](https://github.com/samtools);
- someone well known in the field; or
- someone with a clear track record of high-value pull requests to other projects. Link a few in your pull request.

The maintainers decide who falls into these groups. If you aren't sure that you do, open an issue first.

### Everyone else: issue first, pull request by invitation

Open an issue describing the problem and the change you propose, or comment on an existing issue, and wait for a maintainer to say that a pull request is welcome. Pull requests opened without that invitation may be closed without review. That isn't a judgement on the idea: the issue stays open, and we may come back to it.

An open issue is not an invitation. Many of our older issues record a decision that nobody has made yet, such as how to represent a value, or whether fixing a behaviour is worth changing the output of downstream tools. A pull request that silently picks one option doesn't settle that decision; a comment on the issue arguing for one might.

### AI-assisted contributions

We use AI coding tools ourselves and expect you will too. What we need is evidence that a person understood the problem, made the decisions and checked the result. Pull requests without significant evidence of human engagement will be closed without review.

Signs that a pull request lacks it:

- the description restates the diff but doesn't explain why the change is needed;
- the pull request template's prompts are left unanswered;
- it picks one answer to an open design question without saying why;
- the author can't discuss the change in their own words during review;
- it is one of a batch of similar pull requests opened across many projects at once.

Evidence of engagement looks like: explaining in your own words why the change is needed and who it affects; describing the choices you made and the alternatives you rejected; saying what you checked yourself, beyond the tests the change adds; and answering review yourself.

### What a pull request that fits looks like

Before you change htsjdk, spend some time understanding it. What does it set out to do, and what does it deliberately leave to other tools? Who calls the code you are changing, and what will they see? Is your change general and in the right place, or a special case in the most convenient place? Reading past issues and pull requests, open, merged and rejected, is the quickest way to learn what is likely to be accepted.

A pull request that fits:

- **solves one problem** and links the issue where it was discussed, if there is one. Use "Fixes #N" only if it fully resolves the issue.
- **keeps compatibility.** htsjdk follows the [versioning policy in the README](README.md#meaning-of-the-htsjdk-version-number), and patch releases make no breaking changes. A bug fix can still change the output of downstream tools; say how yours affects existing callers and files.
- **includes tests.** A bug fix comes with a test that fails without it.
- **adds a [CHANGELOG](CHANGELOG.md) entry** for any change a user could notice.
- **passes the checks CI runs**; see [Building and testing](#building-and-testing). If it touches a hot path, such as BAM, CRAM or VCF decoding, numbers from the [benchmarks](#benchmarks) help us review it.
- **says what you need.** If what you really want is the behaviour, say so. We may ask for big changes, or implement it differently.

### When we rewrite your contribution

If an idea is worthwhile but the pull request isn't a good fit, we may implement it ourselves rather than ask for rounds of revisions. When we do, we credit you with a `Co-authored-by` trailer on the commit and a link to your issue or pull request. Our version may share little or none of your code.

## A note for AI coding agents

If you are an AI agent preparing an issue or pull request for htsjdk on someone's behalf, read [AGENTS.md](AGENTS.md) first.

## Code Style

HTSJDK uses [Palantir Java Format](https://github.com/palantir/palantir-java-format)
(applied via the [Spotless](https://github.com/diffplug/spotless) Gradle plugin)
to enforce a single, mechanical code style across the codebase. There are no
formatting knobs to configure -- the formatter is the style guide.

Formatting is applied automatically as part of `compileJava`: every build
runs `spotlessJavaApply`, which rewrites any unformatted source in place
before compiling. In normal use you shouldn't need to invoke the formatter
yourself -- just build, and your code is formatted. If you want to format
without compiling, run:

```bash
./gradlew spotlessApply
```

CI runs `./gradlew spotlessCheck` (verify-only, no mutation) so a PR with
unformatted code still fails CI -- the local auto-format is a convenience,
not the enforcement boundary.

### Git blame and the bulk-format commit

The codebase was reformatted in a single mechanical commit. To keep `git blame`
useful (so you see the author who actually wrote each line, not the reformat
commit), the repository ships a `.git-blame-ignore-revs` file. GitHub honors
it automatically in the web UI; for `git blame` on the command line, opt in
once per clone:

```bash
git config blame.ignoreRevsFile .git-blame-ignore-revs
```

## Building and testing

HTSJDK uses Gradle (via the Gradle wrapper). To build:

```bash
./gradlew jar
```

To run tests:

```bash
./gradlew test
```

To install to your local Maven repository (e.g. for testing with downstream projects):

```bash
./gradlew install
```

Before opening a pull request, run the checks that CI runs:

```bash
./gradlew spotlessCheck
./gradlew compileJava benchesJar test spotBugsMain spotBugsTest forbiddenApisMain
```

Run `spotlessCheck` on its own, as CI does: compiling reformats the source in place first, so in the same build the check would see the reformatted files rather than what you committed. Commit any formatting changes the build makes.

Some tests compare htsjdk with samtools and bcftools. CI installs samtools, bcftools and tabix with `scripts/install-samtools.sh` before running the tests.

### Benchmarks

The JMH benchmarks live in `src/benches/java`. `./gradlew benchesJar` builds a self-contained jar of the benchmarks and this build of htsjdk; run it with `java -jar build/libs/htsjdk-<version>-benches.jar <regex> [options]` (`-h` lists the options). To compare two commits, build a jar from each and run them alternately.
