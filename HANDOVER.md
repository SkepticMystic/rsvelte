# Handover: lint performance

## The original request, word for word

> Go looking for big perf boosts in rsvelte. Do it as it you're a maintainer there. Even tho it's a different repo. Use subagents, profiling, then report back

Said later:

> i know it's difficult once they're in progress, but is it possible to push the work to multiple separate cloud machines each?

> you can make a fork

How the request was read here (an interpretation, not something the requester said): look for large wins, not 1-2% ones; follow the repository's `AGENTS.md`; prove that output does not change; no pull requests or issues on the original repository, because none were asked for.

## State

- Branch `perf/lint`, two commits on `7e8b1d99db464156c86478521059c83cf388f084`. The code is complete; the last checks are not run (see "Exact next step").
  - `9bc78e23e2` performance(lint): evaluate a directory's Svelte configuration once
  - `d468783660` performance(lint): build a file's configuration once for all files that share it
- This branch (`handover/lint`) holds only this file and the measurement scripts.
- It was not checked whether the original repository already has an issue or pull request about this: this session had no API access to it.

## What was measured

Machine: 4-core Xeon VM, 15 GB, no hardware counters. Binaries: `cargo build --release`, not PGO. Projects: shadcn-svelte (2,192 `.svelte`, 1,186 `.ts`) and flowbite-svelte (1,296 `.svelte`).

### Baseline, machine mostly idle

`rsvelte lint -c lint33.json .`, median wall time:

| Project | 1 thread | 4 threads | published 0.14.2 (PGO), 1 / 4 threads |
|---|---|---|---|
| shadcn-svelte | 1,078 ms | 290 ms | 987 / 333 ms |
| flowbite-svelte | 573 ms | 178 ms | 531 / 155 ms |

Effect of `env`, shadcn-svelte, 1 thread: `lint33` 1,068 ms; `browser` only 1,038 ms; no `env` 607 ms; default configuration 597 ms. So the `env` globals were about 43% of the run.

### Before and after: PROVISIONAL

Interleaved with `ab.py`, but at a load average of about 12 on 4 cores. The CPU ratios are more trustworthy than wall time; repeat both on an idle machine.

| Project | Configuration | CPU, 1 thread | CPU, 4 threads |
|---|---|---|---|
| shadcn-svelte | `lint33` (`env` set) | 1,213 -> 271 ms (4.48x) | 4.85x |
| shadcn-svelte | `lint33-noenv` | 2.29x | 2.46x |
| shadcn-svelte | default | not measured | 2.29x |
| flowbite-svelte | `lint33` (`env` set) | 958 -> 188 ms (5.09x) | 4.10x |
| flowbite-svelte | `lint33-noenv` | 1.71x | 1.70x |
| flowbite-svelte | default | not measured | 1.61x |

Wall time, shadcn-svelte, `lint33`, 1 thread: 1,292 -> 282 ms (4.58x). Peak memory rises by 3-5 MB (28 -> 32 and 35 -> 40 MB).

UNMEASURED: a PGO build of the patch; the language server; watch mode; other operating systems; projects other than these two.

### Correctness

- `lintall.sh` output (findings, standard error, exit codes) is identical before and after for 2 projects x 5 configurations, more than 201,000 lines of findings. The five are `lint33`, `lint33-browser`, `lint33-noenv`, `lintall` (all categories) and `lintover` (overrides).
- `lintover` is only a real test because its globs start with `**/`: globs are relative to the configuration file's directory, and the first version matched nothing.
- Passed: `cargo test -p rsvelte_svelte_lint -p rsvelte_svelte_compile -p rsvelte_kernel --lib` (457 tests) and `node --run structure`.

## Hot spots (`profd.sh`, dwarf call graph, shadcn-svelte)

Before, inclusive share of samples:

| Share | Where |
|---|---|
| 24.1% with `env`, 35.6% without | `rsvelte_svelte_lint::project::svelte_config_near` (`crates/languages/svelte/lint/src/project.rs`) |
| 18.5% with `env` | building the globals map, `configuration(file)` in `crates/hosts/oxc_extension/src/lint.rs` (around line 230 at the base commit) |
| 5.5% with `env` | dropping that configuration again |
| 5.4% with `env` | `javascript_globals::GlobalSet::global_id` |

The rows overlap, so do not add them up.

After, the profile is flat (largest self share 3.5%). What is left, inclusive: `resolve_scripts` 7.3%, `svelte_kit_project` 7.0%, `HostLinter::scripts` 4.9%, `svelte_config_near` 4.1%.

## What changed and why

1. **`9bc78e23e2`.** Only the *text* of `svelte.config.*` and `vite.config.*` was cached, so both were parsed, resolved and evaluated for every component. The evaluated result is now a `FileFact` per directory (`DirectoryConfiguration`). Facts gained `depends_on(path, changed)`, default `true`, so a change to an unrelated file does not drop a directory's configuration. The type checker already caches per directory (`ConfigFile` in `crates/languages/svelte/check/src/compiler.rs`), which is the precedent.
2. **`d468783660`.** Every file, `.ts` files included, rebuilt every rule and a map of more than 1,000 `env` globals. `Configurations` (`crates/hosts/oxc_extension/src/lint/configuration.rs`) keeps built configurations, compared by value (rules, options and severity, `settings.svelte`, env, globals, unused-directive reporting). It keeps 64 and drops the oldest.

Risks to review: anything that changes a configuration but is missing from the comparison in `is_of` would give stale results; `depends_on` must cover every file that `in_directory` reads (an evaluated configuration that imports another file is the case to look at).

## Tried or considered, and rejected

- **Allocator.** `malloc` and `free` are visible in the profile, but glibc malloc on Linux is a deliberate choice for memory (`2b31281083`, #5799), with a cost of up to 7% accepted there. Memory hand-off at exit (`aec4d9e164`) is deliberate too.
- **Build flags.** Shipped binaries already use PGO, thin LTO and one codegen unit.
- **Parsing the markup only once in lint** (`HostLinter::scripts` parses it a second time). 2.3% before, 4.9% after: not a big win, not prototyped.
- **The same configuration bug in the type checker.** Not there; see the precedent above.

## Not tried, in rank order

Shares are ceilings from the patched profile, not measured gains.

1. `svelte_kit_project`, up to about 7%: it walks a file's ancestors for every file. Cache the answer per directory.
2. `HostLinter::scripts`, up to about 5%: reuse the host's parse in place of a second markup parse.
3. `svelte_config_near`, up to about 4%: what is left is walking directories and hashing paths.

## Exact next step

On an idle machine, on `perf/lint`:

1. `cargo test -p rsvelte_oxc_extension`. NOT RUN YET, and it includes the three new tests in `lint/configuration/tests.rs`.
2. `cargo clippy --workspace --all-targets -- -D warnings`. NOT RUN YET.
3. `cargo test -p rsvelte_command_line --test corpus`, then the other command-line tests. NOT RUN YET.
4. Build the base commit and `perf/lint`, then time them for both projects, with and without `env`, at 1 and 4 threads:
   `cd <project> && ab.py 15 <base>/rsvelte <new>/rsvelte lint -c <this directory>/lint33.json --threads=1 .`
5. Correct `.changeset/lint-configuration-once.md`. It says "about twice as fast, and about four times as fast with `env`", but flowbite-svelte without `env` was only 1.6-1.7x.

## Scripts here

| Script | Use |
|---|---|
| `ab.py N baseBin newBin args...` | interleaved before/after timing: wall, CPU, memory |
| `t.py N cmd...` | timing of one command |
| `lintall.sh <bin> <outdir>` | sorted findings for both projects x 5 configurations; compare two with `diff -rq` |
| `profd.sh <tag> <dir> <cmd...>` | `perf` with dwarf call graph, folded by `fold.py` into `prof/<tag>.txt` |
| `prof.sh` | the same with frame pointers |
| `mkunits.py <project> <outdir>`, `arms.sh <rsvelte-dev> <units> <task>` | units and runner for `rsvelte-dev benchmark` |

Set `BENCH` to the directory that holds the two projects (default `/home/user/bench`) and `S` to change where output goes. `profd.sh` needs `rustfilt` (`cargo install rustfilt`) on the path.

## Setup traps

- The toolchain is pinned to 1.101.0 in `rust-toolchain.toml` and rustup installs it by itself. Formatting needs `nightly-2026-11-03` (`cargo +nightly-2026-11-03 fmt --all`).
- `cargo +nightly-2026-11-03 fmt` reports an error in `crates/languages/svelte/lint/src/rules/prefer_derived_over_derived_by.rs:146` ("a comment would be lost"). It is there at the base commit too.
- First full build: `cargo build --release --bins`, about 10 minutes on 4 idle cores. Rebuilding `rsvelte` for this patch took 23 minutes while other builds were running. A `target/` directory copied from an existing checkout saves most of it.
- `perf` comes from `apt-get install linux-tools-generic`. The VM has no hardware counters, so use `-e cpu-clock`.
- Projects, both `git clone --depth 1`:
  - `https://github.com/huntabyte/shadcn-svelte.git` at `664e76ca6241483bbc93c86dde2cf118e0b93f39`, dependencies not installed
  - `https://github.com/themesberg/flowbite-svelte.git` at `85f20a048ec51598e2be099bd57b5f555fe7a5b4`, then `npx -y pnpm@10.33.0 install --frozen-lockfile --ignore-scripts` and `node_modules/.bin/svelte-kit sync`
- `node --run structure` needs the repository's own dependencies (`pnpm install`).
- `lint33.json` has 35 rules, despite its name.
