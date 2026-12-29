# Handover: `rsvelte typecheck` performance

Branch `perf/typecheck`, one commit `870768f4d7` on base `7e8b1d99db`. **No optimization is
implemented.** The commit is measurement code and must be removed before a real change ships.

Main result so far: checker 1 opens the whole program five times in a row, and a second process opens it
once more. Those five opens are 67-78% of the wall time with tsrs and 74% with TypeScript 7
(provisional). The checking itself is 13-25%.

**PROVISIONAL** marks a number taken while other jobs shared the 4 cores (load average 8 to 13): wall
times there are 4 to 5 times too long, so read them as proportions. **UNMEASURED** marks what nobody
measured. No number here comes from an ABAB comparison, because there is no "after" yet.

Placeholders: `$WT` the rsvelte worktree, `$BENCH` the flowbite-svelte checkout, `$SCRATCH` a scratch
directory, `$TSRS` and `$TSC` the two checker binaries.

## 1. What was measured

| What | Result | How | Status |
| --- | --- | --- | --- |
| Whole command, tsrs | 2,275 ms wall, 5,464 ms CPU (published 0.14.2: 2,050 and 4,915) | median, base release binary, `rs.json` | machine mostly idle, before the other jobs started |
| Whole command, TypeScript 7 | 3,519 ms wall, 10,890 ms CPU | same, `rs7.json` | machine mostly idle |
| `tsrs --noEmit` alone | 128 ms wall | same | machine mostly idle |
| Findings of both checkers | 917 errors in 836 files, exit code 1 | base release binary | exact |
| Traced run, tsrs, 3 runs | 11.8, 11.1, 8.4 s wall | `RSV_TRACE=1`, `timeline.py` | PROVISIONAL |
| Traced run, TypeScript 7, 3 runs | 16.9, 16.8, 16.1 s wall | same | PROVISIONAL |

### Timeline of the third tsrs run (8.4 s; whole trace in `timeline-rs.txt`) - PROVISIONAL

| from ms | to ms | ms | process | step | waits on |
| --- | --- | --- | --- | --- | --- |
| 18 | 1848 | 1830 | checker 1 | open 1: listing + its `check` project | mapper projects the components one at a time |
| 1855 | 2573 | 718 | checker 1 | open 2: the listing again (`declared::open`) | checker 1 |
| 2574 | 2753 | 180 | checker 1 | file names, parse config, release | checker 1 |
| 2753 | 2973 | 220 | rsvelte | read and project the 1,668 files | rsvelte |
| 2973 | 3071 | 98 | rsvelte | file layer, mapper store | rsvelte |
| 3071 | 4250 | 1179 | checker 1 | open 3: selection + untyped probe | checker 1, mapper with the store |
| 4262 | 4598 | 336 | checker 1 | open 4: the selection again (`declared::open`) | checker 1 |
| 4598 | 4673 | 75 | checker 1 | file names, probe findings, release | checker 1 |
| 4687 | 6290 | 1603 | checker 1 | open 5: final overlay | checker 1 |
| 4693 | 7550 | 2857 | checker 2 | open 6: the same final overlay | runs beside the row above |
| 6302 | 8398 | 2096 | both | semantic findings, in shares | checker 2 joins about 1.2 s late |
| 8398 | 8406 | 8 | rsvelte | map the findings | rsvelte |

### The opens in each traced run, in ms - PROVISIONAL

| run | checker 1, opens 1 to 5 | sum, share of wall | checker 2 | check phase |
| --- | --- | --- | --- | --- |
| tsrs 1 | 1990, 1120, 2182, 756, 3229 | 9277, 78% | 3729 | 13% |
| tsrs 2 | 1940, 842, 1846, 628, 3445 | 8701, 78% | 3130 | 13% |
| tsrs 3 | 1830, 718, 1179, 336, 1603 | 5666, 67% | 2857 | 25% |
| TypeScript 7, 1 | 3153, 1391, 2470, 646, 4773 | 12433, 74% | 5021 | 23% |
| TypeScript 7, 2 | 3212, 1290, 2268, 767, 4887 | 12424, 74% | 5140 | 21% |
| TypeScript 7, 3 | 3168, 1025, 2138, 625, 4873 | 11829, 74% | 4893 | 22% |

### CPU of each kind of open (`l0.py`, two runs, checker process only, 10 ms ticks) - PROVISIONAL

| step | tsrs ms | TypeScript 7 ms |
| --- | --- | --- |
| first open of the listing | 1170, 1160 | 2340, 1590 |
| the mapper process during it | 260, 260 | 210, 150 |
| the same open again, same process | 540, 370 | 990, 590 |
| listing + `check` in one snapshot | 1210, 1350 | 2350, 1820 |
| `check` project alone | 370, 300 | 880, 650 |
| `updateSnapshot` from `check`, adding the listing | 950, 710 | 1410, 1200 |

A second project in one snapshot costs little; a second snapshot costs a third to a half of the first.

## 2. Hot spots

Samples by process name (7,766 `cpu-clock` samples of the base binary, tsrs; profile made before my
work, machine load at the time unknown to me):

| process | share |
| --- | --- |
| `tsrs` and its threads (`contentmapper-c`, `api-reader`, `project-timers`) | 86.8% |
| `rsvelte-content-mapper` | 8.1% |
| `rsvelte` | 5.1% |

`tsrs` is stripped, so 62% of all samples have no symbol. The largest named entries are kernel and
libc: `memmove` 3.5%, `__d_lookup_rcu` 2.8%, page faults 2.2%, `memcmp` 2.1%; then
`structured_data::write_string` 1.8%. Nothing inside rsvelte alone is worth 10%.

Where the opens come from. Lines are those of commit `870768f4d7`; paths below
`crates/languages/typescript/check/src/check/`:

- `run/project.rs:52` `root_files`: opens 1 and 2, through `declared::open` at `:90`. Line 140 releases
  the snapshot when the program holds a component, so nothing of it is reused.
- `run/base.rs:66`: opens 3 and 4, for nearly the same project, to learn the roots, `reached`,
  `external` and the modules; released at `:138`.
- `run/shares.rs:114`: open 5; `run/shares.rs:98`: open 6, in the helper process.
- `run/declared.rs:36` `open`: opens twice when a selected component has a declaration beside it. Here
  4 of 1,296 components have one (`src/routes/docs-examples/components/breadcrumb/*.svelte.d.ts`), and
  they alone cause opens 2 and 4.
- `run.rs:405` `AT_ONCE`, `:431` `FILES_PER_PROCESS`, `:434` `MOST_PROCESSES` decide on the helper.
- `crates/languages/typescript/content_mapper/src/lib.rs:92` `serve_on`: one request at a time. In the
  listing it projects every component; rsvelte projects them again afterwards, in parallel.

## 3. What is changed so far, and why

Commit `870768f4d7`, 4 files, only to see the timeline:

- `RSV_TRACE=1`: each checker request with its times and sizes, and rsvelte's own marks, on stderr.
- `RSV_DUMP=<dir>`: saves every request and answer, and keeps the temporary directories.
- `RSV_MAPTRACE=<file>`: the mapper's requests and busy time. Written but **never run**.

Verified: a build without link-time optimization prints the same bytes and exits with the same code as
the base release binary, with both checkers. Not verified: crate tests, `cargo fmt`, `cargo clippy`,
and a build of the final code with the release profile.

## 4. Tried and rejected

- **Several requests at once to one project in one process** (`--api --async`, JSON-RPC, `par2.py`).
  The checker runs them one after another. PROVISIONAL:

  | requests at once | tsrs wall s, CPU s | TypeScript 7 wall s, CPU s |
  | --- | --- | --- |
  | 1 | 15.0, 11.2 | 24.7, 23.3 |
  | 2 | 16.0, 11.1 | 29.0, 25.8 |
  | 4 | 16.0, 11.6 | stopped before it finished |

  This checked the listing's project, which lacks Svelte's shims and so has 27,574 findings: compare
  these times only with each other. `par1.py`, on the project without components, was too noisy to use.
- **Checking the listing's program as it is**, from reading the code only: its mapper projects for an
  editor (`crates/languages/svelte/typescript_projection/src/content_mapper.rs:66` and `:69`), which adds
  text in start tags, so the checker would read another text. How many components differ: UNMEASURED.

## 5. Not tried, by expected gain

Every gain is UNMEASURED. "Ceiling" is the wall share of the opens that would go, from the PROVISIONAL
runs above; the real gain is lower if a later open then does work an earlier one had cached.

1. **Open once** (ceiling 47-51% with tsrs, 43-45% with TypeScript 7: opens 1 to 4, less the roots'
   cost). Get the roots without a program, project in rsvelte, write the store, open only the final
   overlay, in both processes at once, and take the file list from it. `parseJsonConfigFileContent` may
   list the roots with the mapped extensions: check in both checkers. Highest risk: it needs today's path
   as a fallback for a document that is not a root, for `skipLibCheck` off, for stand-ins and for untyped
   JavaScript, and it changes how the host asks for the project's files.
2. **Two identical projects in one snapshot, one request to each at once** in `--async`, instead of a
   helper process. If they run in parallel, open 6 goes, with its CPU and memory; on 16 cores the limit of
   two processes, which exists for memory, could then rise (a guess). Cheap to test, and unknown: it may
   be serialized like the case in section 4.
3. **Answer `base_project` from the listing's snapshot** (ceiling 24-34%: opens 2 to 4 together with
   item 4; opens 3 and 4 alone 17-25%). Same roots and options; the projections, the replaced files and
   the untyped probe differ. Put the probe in the listing's snapshot.
4. **Never open twice in `declared::open`** (ceiling 10-16% here: opens 2 and 4). Find the declared
   components from the parsed roots first, and hand the listing's to `base_project`. Lowest risk, but it
   gains nothing in a project without such declarations, probably most (a guess).
5. **`updateSnapshot` with the file layer** instead of a new snapshot: does it reuse parsed files?
6. **Start the helper during the listing**, so it does not join late.

## 6. Exact next step

Test item 2, as it needs no rsvelte build. Take the saved request of open 5 (the first `createSnapshot`
after the helper's `initialize` in the dump), add a second overlay config with the same text under
another name in the same directory, open both in one snapshot with `Async` from `api.py`, and send
`getSemanticDiagnostics` for half of the files to each project at once. Compare wall and CPU with one
request to one project. The dump keeps the mapper's store and package, which the request names.
Then do item 4, then item 3, measuring each on a quiet machine: ABAB, at least 7 runs each, median and
minimum of wall and CPU, both checkers, also on a copy without the 4 `.svelte.d.ts` files and on a small
project. Output must stay byte-identical, exit codes equal, and the touched crates' tests must pass.

## 7. Setup and traps

- Toolchain: `rust-toolchain.toml` pins 1.101.0. `mise.toml` pins Node 26.15.1; the `node` on `PATH`
  was 22.
- The release profile uses thin link-time optimization and one codegen unit: the first build took
  about 19 minutes with `CARGO_BUILD_JOBS=2` on the busy machine, most of the end in the link. Use
  `slim/` to iterate: replace `@WT@`, copy `$WT/Cargo.lock` beside its `Cargo.toml`, then
  `cargo build --release`. Its first build took 11.5 minutes with 3 jobs (PROVISIONAL). It has no
  link-time optimization, so confirm results with the real release build.
- `rsvelte` looks for `rsvelte-content-mapper` beside itself: copy both.
- Bench: flowbite-svelte 1.32.0 at `85f20a048ec51598e2be099bd57b5f555fe7a5b4`, svelte 5.55.1,
  @sveltejs/kit 2.56.1, dependencies installed and `svelte-kit sync` run. 1,296 components, and 1,222
  `.ts` and `.js` files under `src`.
- Checkers: tsrs 7.1.0 (`@tsrs/linux-x64-gnu`) and TypeScript 7.1.2 (`@typescript/typescript-linux-x64`,
  `lib/tsc`), both from the rsvelte workspace's own `node_modules`.
- rsvelte kills the checker when it is done, so what a mapper prints at its end can be lost, and a
  mapper's stderr did not reach the terminal.
- The worktree holds an untracked `node_modules` link: do not commit it.
- Only `cpu-clock` works in `perf` in this VM: no hardware counters.

## Files here

- `rs.json`, `rs7.json`: the options for the two checkers. Replace `@BENCH@`, `@TSRS@` and `@TSC@`.
- `mapper-package.json`: replace `@MAPPER@` with the path of `rsvelte-content-mapper`, and save it as
  `$SCRATCH/pkg/rsvelte-project-mapper-0/package.json`, which the scripts link to.
- `api.py`: clients of both API protocols. `l0.py`: CPU of each kind of open. `par1.py`, `par2.py`:
  requests at once. All read `SCRATCH`, `BENCH`, `TSRS` and `TSC` from the environment. `api.py` and
  `l0.py` ran in this form; in `par1.py` and `par2.py` only the paths changed since they ran.
- `timeline.py`: prints a trace as a timeline. `timeline-rs.txt`, `timeline-rs7.txt`: the third runs.
- `slim/`: the small program to iterate with.

```sh
cd $BENCH
RSV_TRACE=1 <rsvelte> typecheck --config rs.json 2> $SCRATCH/rs.trace > $SCRATCH/rs.out
python3 timeline.py $SCRATCH/rs.trace
mkdir -p $SCRATCH/dump
RSV_DUMP=$SCRATCH/dump TMPDIR=$SCRATCH/dump <rsvelte> typecheck --config rs.json > $SCRATCH/rs.out
```
