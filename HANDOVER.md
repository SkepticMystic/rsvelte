# Handover: `rsvelte format` and shared CLI overhead

Goal: find big performance wins (at least 10% of a real workload, or superlinear cases that real files reach) in
`rsvelte format` and in what every CLI command shares (startup, configuration, file walk, scheduling, exit), prove
them with measurements, prototype the best, and report. "No big win, and why" is a valid result.

**State in one paragraph.** The base binary is profiled. Four changes are written in the oxc fork (`oxc.patch`) and
compile, but no binary with them was ever linked: the build was stopped at its last crate. So **there is no before/after
number for any change**, and byte-identical output is not checked. The largest expected win is batching the hand-off of
files to the format workers (D), then `normalize_string` (A).

**Every number here is provisional.** All were taken on a 4-core machine that other builds loaded at the same time
(load average 5-12). Wall times and CPU times are noisy for that reason. Instruction counts (callgrind) barely depend on
load, but each is a single run. "Estimate" means derived from a base profile, not measured. UNMEASURED means just that.

Paths without a repository are in the oxc fork at `079a86fc129c87c7b80bb345e7360fec50f84ce2`, line numbers before the patch.

## 1. What was measured

Base: rsvelte `7e8b1d99db`, release profile. Command: `rsvelte format --check -c oxfmtrc.json --threads=N <pattern>`, in
clones of the two benchmark projects (versions in section 7). `**/*.svelte` is Svelte only, `.` is every file type.

Wall ms median/minimum, CPU median in brackets, from `t.py` (provisional):

| project, pattern | files | 1 thread | 2 threads | 4 threads | RSS |
|---|---|---|---|---|---|
| shadcn `**/*.svelte` | 2,191 | 181.9/172.1 (199) | 100.8/89.2 (215) | 54.0/46.4 (190) | 18-20 MB |
| shadcn `.` | 6,054 | 364.5/354.6 (394) | 201.3/196.4 (412) | 109.3/89.2 (381) | 22-29 MB |
| flowbite `**/*.svelte` | not recorded | 112.6/105.3 (122.5) | UNMEASURED | 34.9/29.5 (118) | not recorded |
| flowbite `.` | 3,070 | 195.3/189.1 (213) | UNMEASURED | 57.2/53.4 (188) | 36-40 MB |

Formatting alone without the CLI (`rsvelte-dev`, mimalloc), serial median/minimum: shadcn 110.3/109.1 ms, flowbite
66.7/65.9 ms; with 4 threads 33.6 and 20.5 ms (provisional).

### CLI cost

Wall ms (provisional):

| component | 1 thread | 4 threads |
|---|---|---|
| startup (`--version`) | 1.4 | does not apply |
| `format --help` | 1.5 | does not apply |
| one small file, whole command | 2.1 | 2.3 |
| walk only (a pattern that matches nothing), shadcn | 16.3 (cpu 16) | 14.4 (cpu 23) |
| walk only, flowbite | 10.1 | 10.6 (cpu 13.8) |

CPU ms per run, perf buckets, shadcn `**/*.svelte` (provisional; profiling inflates them, so read them as shares):

| component | 1 thread, total 284 | 4 threads, total 246 |
|---|---|---|
| format | ~178 | ~170: IR build 70.8, `Document::print` 46.7, parse 37.5, rest with semantics 15.7 |
| walk | ~18.5 | ~21: visit 6.3, ignore rules 4.6, readdir 3.5, rest 5.5 and other |
| read files | 15.3 | 11.8 |
| hand-off | ~29 in the kernel (futex wakes, context switches) | ~9, plus ~7 of futex calls |
| start and exit | 2.1 | 2.0 |
| configuration | ~1.6K instructions per file, too small to see | same |
| compare, report | too small to see | too small to see |

`strace -c -f`, shadcn `**/*.svelte`: 6,201 futex calls at 1 thread, 5,079 at 4; about 4 file system calls per file.

### Scaling

`scale.py` doubles one dimension of a generated `.svelte` file at a time (best of 4 runs, minus the cost of a trivial
file). Full output: `scale.base.txt` (provisional). 2 per doubling is linear, 4 quadratic. Rows below ~5 ms are noise.

| dimension | growth | explanation |
|---|---|---|
| siblings, inline runs, `{:else if}` chain, statements, CSS rules, comments, call chains, `$props`, snippets | ~2 per doubling | linear |
| **member chain `a.b.c`** | **quadratic**: 1,832 ms at 32,000 members | `crates/oxc_formatter/src/print/member_expression.rs:170-178`: `layout` runs for each member and walks up all the parents to the first one that is not a member |
| template nesting depth 800 to 1,600 | 3.2 to 6.8 by time, 2.2 to 2.5 by instructions | output indentation (`memset` 6.39M of 24.06M instructions), O(depth^2) bytes by nature |
| nested calls, callbacks, ternaries, objects, generics, depth 256-512 | below ~5 ms, noise | no blow-up seen |

Instructions by member chain length: 3: 0.99M, 10: 1.00M, 500: 3.03M, 1,000: 6.81M, 2,000: 19.7M, 4,000: 66.4M, of which
`layout` alone is 14.1M and 56.2M in the last two. `x.a().b()` stays linear: 15.0M and 29.0M. Real code does not pay for
it: `layout` is 0.22M of 917M (shadcn `**/*.svelte`), 0.14M of 537M (flowbite), 0.48M of 2,028M and 0.15M of 1,064M (`.`).

Some rows of `scale.base.txt` have one high ratio but an ordinary cost per byte (`attributes on one element`, `import
specifiers`, `array strings`, `binary mixed`, `{@const}`, unions). Guess: noise. Not checked with callgrind.

## 2. Hot spots

callgrind, base, 1 thread (provisional):

| where | share |
|---|---|
| shadcn `**/*.svelte`, 917M in total | format task 775M (84.5%): parse 191.6M (20.9%), `of_each_part` 57M (6.2%), print 505M |
| `Document::print` in it | 230.6M (25%): `analyze_group` ~50M, `fits_with` ~32M |
| walker thread in it | 123.5M (13.5%): `visit` 64.8M, ignore rules 35.7M |
| `GlobMatcher::matches`, `apps/oxfmt/src/cli/walk.rs:317` | glob match 25.8M for 6,199 calls, `strip_prefix` 12M |
| `dispatch_format`, `apps/oxfmt/src/cli/walk.rs:583` | parent path hashed twice per file, ~12.3M |
| shadcn `.`, 2,028M in total | Svelte 776M, JSON 588M (29%, 2,458 files, 11.2 MB), TypeScript ~294M, markdown ~148M, CSS ~70M, walk 97M |
| `normalize_string`, `crates/oxc_formatter_core/src/spec/string.rs:15` | 182M self: 9.0% of shadcn `.`, ~32% of JSON |
| JSON string escapes, `crates/oxc_parser/src/lexer/string.rs` | ~160M: lexing 78M, decoding 38M, `JSStrBuilder` 44M |
| flowbite `.`, 1,064M in total | Svelte 465M, CSS 357M (34%, 251 files, one of them 1.4 MB), JS and TypeScript 134M, walk 47M |
| `print_char`, `crates/oxc_formatter_core/src/printer/mod.rs:1111` | 49.6M with callees, 803,045 calls, on flowbite `.`; 14.9M on shadcn `.` |
| hand-off, `apps/oxfmt/src/cli/walk_runner.rs:143,166`, `service.rs:57` | ~29 of 284 ms at 1 thread (perf, see above) |

## 3. What is changed so far, and why

Nothing in rsvelte's own code. All of it is `oxc.patch`. It applies cleanly to the fork revision and compiles.

- **D. Hand-off in batches** (`walk_runner.rs`, `service.rs`, `walk.rs`). Now each file goes through an `mpsc` channel to a
  service thread that feeds `par_bridge`, so most files cost a futex wake. The patch collects up to 16 files per walker
  and gives them to rayon directly with `in_place_scope`; idle workers can still steal single files. Estimate ~10% of
  wall time at 1 thread, 3-5% at 4. UNMEASURED.
  - To remove before proposing: the experiment variables `OXFMT_BATCH=<n>` and `OXFMT_CHANNEL=1` (keeps the channel).
  - Behaviour difference: when a nested configuration fails to load, files already handed over are finished before the
    error is printed; the old code returned without waiting. In write mode more files may be written. Needs a decision.
- **A. `normalize_string`** jumps between the special bytes with `memchr3`; the old code went byte by byte after the first
  hit. Verified equal to the old function on 26,902,404 cases (`normalize_string_check.rs`: all strings up to 8
  characters over 7 characters, both quotes, both flags, and Borrowed or Owned). Estimate ~8% of instructions on shadcn
  `.`, nothing on `**/*.svelte`. UNMEASURED. It pays on JSON with source code in strings, which not every project has.
- **B. Multiline `print_text`** writes whole lines instead of one character at a time. Estimate ~3.5% on flowbite `.`.
  UNMEASURED, and not tested.
- **C. Walk visitor** checks the literal end of a pattern before the glob match, and keeps the last parent's scope.
  Estimate ~6% of instructions with a glob, ~0.5% on `.`. UNMEASURED, and not tested.

Also `unit_cost.rs`, a throwaway timing example (branch: `crates/languages/svelte/format/examples/unit_cost.rs`). It has
never been compiled.

## 4. Looked at and rejected

No prototype was rejected, because none has been measured. These were ruled out from the base profile (provisional):

- Startup 1.4 ms, exit, configuration ~1.6K instructions per file, reads at ~4 calls per file: too little to win.
- Parsing twice when a template has comments: only 21 of 2,190 shadcn files.
- Skipping more of `Semantic::of_each_part`: at most ~1% (estimate).
- Scheduling slack at 4 threads: wall time is already about CPU time / 4.
- Walking `node_modules`: it is skipped already.
- Formatting inside the walker threads of `ignore`: they have 2 MiB stacks and rayon's workers 64 MiB
  (rsvelte `crates/hosts/command_line/src/release.rs:208`), which deeply nested JS and CSS need. Not prototyped.
- The quadratic member chain: real, but at most 0.03% of the measured projects.
- glibc malloc (rsvelte 2b31281083) and the memory hand-off at exit (aec4d9e164) are deliberate; do not propose reverting.

## 5. Not tried, by expected gain (all guesses, UNMEASURED)

1. JSON strings without decoding: JSON formatting prints the raw text, but the lexer still decodes escapes. Up to ~160M of
   2,028M instructions on shadcn `.` (~8%). Invasive: needs a lexer option.
2. The 1.4 MB `themes.css` in flowbite takes 65 ms on one thread by the command's own timing (provisional), so on a machine with many
   cores it sets the floor of `format .`. Starting large files first, or faster CSS, would help.
3. `Document::print` (25% of the Svelte workload): `analyze_group` and `fits_with`. No single cause found.
4. Prefix comparison on bytes instead of `strip_prefix` in the walk and in `service.rs`: ~1% or less.
5. Carrying the outer parent down in `member_expression::layout`: fixes the quadratic, gains nothing on real code.
6. The slowest real files per byte: never listed. `unit_cost.rs` was meant for that.

## 6. Exact next step

1. Build base and new (section 7), then `callgrind` both on all four workloads:
   `cg.sh base.svelte <project> <base> format --check --threads=1 -c $SCRATCH/oxfmtrc.json '**/*.svelte'`, the same for new
   and for `.`, then `cgself.py` and `cgtree.py`. That settles A, B and C.
2. `ab.py 15 <project> '**/*.svelte' 1 <base> <new> <new>@OXFMT_BATCH=1 <new>@OXFMT_BATCH=64 <new>@OXFMT_CHANNEL=1`, then with
   4 threads and with `.`. That settles D. Drop every change that does not pay.
3. Byte identity: write mode on a **copy** of both projects with base and new, `diff -r`; the same `--check` output
   after removing `(Nms)` and the "Finished in" line, and the same exit codes, also with a broken nested configuration.
4. Tests: `oxc_formatter_core`, `oxc_formatter` and `oxfmt` in the fork (the tests in `walk.rs` build a `WalkVisitor` and call
   `ScopedWalker::run`, so **they need updating for the patch**), `rsvelte_svelte_format` and `rsvelte_oxc_extension` in
   rsvelte. Add tests for `normalize_string`, multiline `print_text` and `literal_end`. Then `cargo fmt` and clippy.
5. Remove the experiment variables, one change per commit.

## 7. Setup traps

- **Versions**: Rust 1.101.0 (`rust-toolchain.toml`), valgrind 3.22.0, huntabyte/shadcn-svelte
  `664e76ca6241483bbc93c86dde2cf118e0b93f39`, themesberg/flowbite-svelte `85f20a048ec51598e2be099bd57b5f555fe7a5b4`, both clean;
  dependencies installed in flowbite-svelte only. The benchmark projects are read-only: write mode only on a copy.
- **Override**, exactly as used (`build.sh`):

  ```sh
  git clone https://github.com/baseballyama/oxc $SCRATCH/format/oxc
  git -C $SCRATCH/format/oxc checkout 079a86fc129c87c7b80bb345e7360fec50f84ce2
  git -C $SCRATCH/format/oxc apply /path/to/oxc.patch
  CARGO_BUILD_JOBS=2 cargo build --release -p rsvelte_command_line --bin rsvelte \
    --config 'paths=["'$SCRATCH'/format/oxc"]'
  ```

  cargo warns that the override "altered the original list of dependencies" and that this will become an error; a
  `[patch]` section would avoid it (not tried). To compare fairly, build the base with the same override on an
  **unpatched** copy: the base measured here was built without any override.
- **Build time**: thin LTO and one codegen unit. With 2 jobs on the loaded machine the first build with the override was
  still on its last crate after 25 minutes (provisional). It recompiles every oxc crate once.
- **callgrind** needs `RSVELTE_NO_HANDOFF=1` (in `cg.sh`): valgrind aborts on the `clone` of the memory hand-off at exit.
- **perf**: `prof.sh` has the path of one kernel's `perf` in it; change it.
- `ab.py`, `scale.py` and `chains.sh` need absolute paths to the binaries. `scale.py` needs `$SCRATCH/format/scale` to exist.
- Do not edit cargo's own checkout of the fork.

## Files here

Set `SCRATCH` to any directory and `REPO` to the rsvelte checkout. Put `t.py` and `oxfmtrc.json` in `$SCRATCH`, the rest in
`$SCRATCH/format`, and `rustfilt` at `$SCRATCH/tools/bin/rustfilt` (`cargo install rustfilt --root $SCRATCH/tools`). The scripts
were changed to read `SCRATCH` for this handover and only checked for syntax after that.

| file | use |
|---|---|
| `oxc.patch`, `build.sh` | the fork changes, and the build with them |
| `t.py N cmd...` | wall, CPU and RSS of one command |
| `ab.py N dir pattern threads bin[@VAR=value]...` | interleaved comparison |
| `cg.sh tag dir cmd...` | callgrind; writes `cg.<tag>.*` |
| `cgself.py out [n]`, `cgtree.py out regex [n] [up]` | self cost by function; callees or callers |
| `prof.sh tag dir runs cmd...`, `loop.sh`, `buckets.py script runs [hz]` | perf by component |
| `scale.py bin [filter]`, `scale.base.txt` | scaling table and its base output |
| `chains.sh bin` | instructions by member chain, call chain and template depth |
| `normalize_string_check.rs` | old against new `normalize_string`; needs a crate with `memchr` |
| `unit_cost.rs` | uncompiled example: paths on stdin, best of 15 per file |
| `mkunits.py src dst` | copies each `.svelte` file of a project into a directory of its own |
| `oxfmtrc.json` | the configuration of every run |
