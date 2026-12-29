# Handover: performance of the compiler, `parse` and the Node addon

Branch `perf/compile`, one commit (`b5488c88dc`) on `7e8b1d99db`. The goal is wins of at least 10%
of a real workload, or cases that grow faster than their input and occur in real files. Output must
stay byte-identical.

How to read the numbers:

- **Ir** is callgrind's instruction count, one thread, one pass. Load on the machine does not change
  it, so it is not provisional. It is not time: caches and branches are not in it.
- **Provisional** marks every time. The machine had 4 cores with a load of 8 to 12 from other
  builds. The same binary on the same input gave 299 ms and later 477 ms.
- **UNMEASURED** marks what nobody measured. Guesses say so.

Paths below start at the repository's root; `L` is `crates/languages`.

## Main result

The addon converted each source map position three times. Writing the printer's positions directly
saves 11 to 12% of the instructions of a `compile` with a map, which is every `compile` through the
npm package:

| `outcome()`, as the addon calls it | Base, Ir | Changed, Ir | Change |
| --- | ---: | ---: | ---: |
| shadcn-svelte, client | 2,116,992,014 | 1,863,954,973 | -12.0% |
| shadcn-svelte, server | 1,861,825,966 | 1,648,990,464 | -11.4% |
| flowbite-svelte, client | 1,006,393,568 | 883,156,879 | -12.2% |
| flowbite-svelte, server | 857,968,404 | 762,105,842 | -11.2% |

Time before and after: UNMEASURED. The addon built with the change: UNMEASURED.

## What was measured

Inputs: shadcn-svelte is 2,192 components, 3.49 MB; flowbite-svelte is 1,296, 2.02 MB; "the mix" is
the packs of networking-toolbox, appwrite-console, kener, primo, svelte-commerce, threlte,
kite-public, skeleton, svelte-inspect-value and svelte-material-ui, 4,000 files, 14.1 MB. "The
corpus" is all of `corpus/svelte`, 47,804 files, 46.0 MB.

Thread CPU of the base, median / minimum in ms, 5 rounds (3 for the mix), harness `time`.
**All provisional.**

| Mode | shadcn-svelte | flowbite-svelte | mix |
| --- | ---: | ---: | ---: |
| `task:client`, no map | 240.9 / 236.0 | 120.4 / 119.7 | 1291.0 / 1235.1 |
| `task:server`, no map | 217.0 / 203.7 | 102.7 / 102.0 | |
| `task:client,server`, one shared context | 487.4 / 322.1 | 157.9 / 156.5 | |
| `api-client` | 437.3 / 299.2 | 150.8 / 150.0 | 1638.9 / 1615.1 |
| `api-server` | 255.8 / 252.7 | 125.2 / 124.7 | 1375.0 / 1351.6 |
| `api-client-dev` | 349.5 / 335.1 | | |
| `parse` | 102.1 / 100.5 | 60.5 / 59.8 | 757.8 / 732.6 |
| `syntax`, Svelte syntax alone | 24.5 / 23.9 | 13.1 / 13.0 | 166.2 / 164.7 |

Totals of the base in Ir, shadcn-svelte: `api-client` 2,117M, `api-server` 1,862M, `task:client`
1,622M, `parse` 1,078M. `api-client`: networking-toolbox 1,751M, the mix 6,546M.

The addon of the base in Node 26.15.1, shadcn-svelte, main thread CPU in ms, 7 rounds.
**All provisional.**

| Arm of `addon.mjs` | median | minimum |
| --- | ---: | ---: |
| compile client, package | 400.6 | 387.0 |
| compile client, binding alone | 375.0 | 355.9 |
| compile server, package | 399.6 | 324.7 |
| parse, package | 342.8 | 225.9 |
| parse, binding alone | 143.1 | 139.4 |
| `JSON.parse` of the maps | 4.0 | 0.0 (below the clock's step) |

By the minima, JavaScript is about 8% of a package `compile` and 38% of a package `parse`, which
rebuilds the tree from the transfer (`apps/rsvelte/syntax-tree.js`). Three interleaved runs of the
binding alone and the Rust harness were within noise of each other, so the binding adds no cost that
these runs could see.

UNMEASURED: loading and importing the addon, the first compile, flowbite-svelte through the addon.

## Hot spots

`api-client` of the base on shadcn-svelte, share of all 2,117M Ir (45M of them are the
harness):

| Pass | Ir | Share |
| --- | ---: | ---: |
| print, with the printer's own map (249M without a map) | 596M | 28.2% |
| lower (client template 382M, rune walks 57M, TypeScript strip 48M, script 25M, each-index names 12M) | 546M | 25.8% |
| parse (Svelte, CSS, oxc) | 245M | 11.6% |
| warnings | 135M | 6.4% |
| `Emitter::source_map` | 120M | 5.7% |
| validate | 113M | 5.4% |
| resolve | 102M | 4.8% |
| render plan | 63M | 3.0% |
| compiler tree | 59M | 2.8% |
| analyze | 47M | 2.2% |
| line index | 17M | 0.8% |

The map: (596 - 249) + 120 = 467M, 22.1%. In detail:

| Where, in the base | Ir | Share |
| --- | ---: | ---: |
| `L/typescript/compile/src/print.rs:210` `print_mapped_with`, back to byte offsets by `Cursor::seek` (`:243`) | 165M | 7.8% |
| `crates/language_independent/kernel/src/output/emitter.rs:293` `Emitter::source_map`, to lines and columns again | 120M | 5.7% |
| the oxc fork's `crates/oxc_codegen/src/sourcemap_builder.rs`: `add_mapping` 77M, of which `update_generated_line_and_column` 51M; `flush_pending` 6M of its own | 84M | 4% |

Smaller: `L/svelte/compile/src/lower/names.rs:68` `Names::allocate` 68.6M (3.2%; four hashes and
three allocations a name); `L/svelte/semantic/src/identifiers.rs:73` `sanitize_identifier` 21.5M
(1%); malloc, free and realloc 120M (5.7%); memcpy and memcmp 61M (2.9%).

Stylesheets: the map of the stylesheet (`render_mapped`, `L/css/compile/src/scope.rs`) was 265M of
1,751M (15.1%) on networking-toolbox and 450M of 6,546M (6.9%) on the mix. Matching selectors to
elements (`L/svelte/semantic/src/analyze/stylesheet.rs:59`, `L/css/semantic/src/matcher.rs:140`
`match_from` and `:365` `compound`) was 165M (9.4%) on networking-toolbox.

`parse`: 669M of 1,078M (62%) writes the ESTree transfer (`L/svelte/compile/src/parse/transfer/`:
`Builder::key` 105M, strings 59M, places 40M, `LineIndex::on_line` 40M, settle 39M); semantic checks
57M, two line indexes 36M. No single spot stands out.

## Scaling

`bench scale api-client 250` compiles 106 synthetic shapes at 250, 500, 1000 and 2000 repeats
(`data/scale.*.txt`; times, so **provisional**, but the causes come from Ir in `data/dims.txt`).
Nearly all grow x1.7 to x2.2 for each doubling. The exceptions in the base:

| Shape | Growth for each doubling | Cause |
| --- | --- | --- |
| `p ~ p` over siblings | x3.3 x2.9 x4.5 | each candidate walks all siblings: `L/svelte/semantic/src/analyze/stylesheet/topology/traversal.rs:25`, `match_from` |
| `p + p` in `{#each}` | x3.5 x2.3 x5.1 | the same |
| nested `:has()` | x3.8 x3.6 x3.8 | `match_from`, and `transitive` in `analyze/stylesheet/relations.rs:54` |
| nested descendant selectors | x3.4 x4.2 x3.8 | the same, over every ancestor |
| N `@keyframes` on one line | x2.6 x2.9 x3.3 | the stylesheet map's `locate`, `L/css/compile/src/scope/map.rs:122` in the base: it counts from the line's start for each edit |
| chain of `{@const}` | x3.3 x3.6 x3.7 | `L/svelte/semantic/src/evaluate/expressions.rs:10` `eval_into` evaluates the chain again for each link |
| private class fields | x2.2 x2.5 x2.5 | oxc's linear `ClassTable::get_element_ids` (`oxc_semantic/src/class/table.rs:83`), and `L/svelte/compile/src/lower/class_fields.rs:103` |
| slots | x2.2 x2.3 x2.6 | `L/svelte/semantic/src/warnings/found.rs:81`: every warning against every silenced span |
| nested elements | x3.0 x3.0 x3.1 | `L/svelte/semantic/src/warnings/template/element.rs:147` and `L/svelte/semantic/src/markup_tree.rs:158` walk all ancestors |
| nested `{#if}`, `{#each}`, components, functions | x2.2 to x4.4 | the output is indented by depth, so it is quadratic itself; the largest excess was the byte seek in `print.rs`, 31% to 33% of `{#if}` and components |

They need hundreds of repeats or levels, and no file of the corpus shows it: the client compile takes
3,830 ms in total (83.3 ns/byte), the slowest file 7.8 ms (55 KB, 142 ns/byte), and the densest
files above 3 KB are at about 160 to 250 ns/byte. `parse` takes 1,822 ms (39.6 ns/byte), the slowest
file 3.4 ms (`data/each.*.txt`, **provisional**).

## What is changed so far, and why

All in `b5488c88dc`:

1. `crates/language_independent/kernel/src/output/source_map.rs`, new: `SourceMapWriter` encodes a
   version 3 map segment by segment. `Emitter::source_map` uses it too, so its own encoder is gone.
2. `L/typescript/compile/src/print.rs`: `print_after` (`:151`) takes the source's name and returns the
   code and the map. It replaces `emit_with` and `emit_after`. `source_map` (`:177`) hands the
   printer's lines and columns to the writer. `Newlines` (`:213`) translates them only for a text
   with a lone CR, LS or PS, which the printer counts as line ends and the official map does not.
3. `L/svelte/compile/src/{task,module,compiler}.rs` pass the source's name instead of a line index.
4. `L/css/compile/src/scope/map.rs`: the stylesheet's map uses the same writer, a `LineCursor` that
   reads forward once, steps from location to location instead of character by character, and copies
   JSON text a run at a time.
5. Not for merging: `L/svelte/compile/examples/bench.rs`, and the `mimalloc-safe`
   development dependency in `L/svelte/compile/Cargo.toml` and `Cargo.lock`.

Verified:

- Hashes of every output are identical to the base: code, map, CSS, warnings and errors, for client,
  server, development, hot reload, injected styles and whitespace options, and every compile and
  parse task. Over shadcn-svelte and flowbite-svelte (66,272 lines) and the corpus (430,236 lines;
  the harness skips tasks for files above 200 KB).
- `cargo clippy --all-targets` is clean and `cargo test` passes for `rsvelte_kernel`,
  `rsvelte_stylesheet_compile`, `rsvelte_typescript_compile` and `rsvelte_svelte_compile`.
  `cargo fmt` ran after them and changed layout only.

Not verified:

- `Emitter::source_map` also writes the type checker's projection map
  (`L/svelte/typescript_projection/src/computation.rs:118`). The kernel's tests of it pass, but that
  crate's tests did not run, and no projection map was compared.
- The rest of the workspace: build, clippy and tests, the corpus gate, `mise run structure`.
- Formatting with the pinned nightly of `rustfmt.toml`; only the stable `cargo fmt` ran.
- What change 4 saves on stylesheet-heavy sources: UNMEASURED. Its count on the mix was stopped.

## Tried or examined, and rejected

- **Sharing one context between the client and the server compile.** Saves 27% to 29% of the pair,
  about 54 µs a component (**provisional**). A bundler runs them as separate passes, so it needs a
  cache of whole contexts or a compile nobody asked for yet.
- **Rendering the stylesheet once in `compile_component`.** The extra render is 11.7M of 6,546M Ir
  (0.2%) on the mix.
- **The map in JavaScript.** `JSON.parse` and `sourceMap()` take at most 4 ms of about 390 ms
  (**provisional**).
- **Profile-guided optimization, ThinLTO, one codegen unit.** The release has them (`tools/release/pgo.ts`,
  `Cargo.toml`). A gap in the training is idea 1 below.
- **Stack segments for long sources** (`kernel/src/performance/stack.rs:49`). 340 `mmap` calls in
  6,576 compiles, those of Node included.
- **A faster parser.** Svelte's syntax alone is about a quarter of `parse`; the rest is the transfer.

## Ideas not tried, by expected gain

The gains are guesses unless a share is given, and a share is an upper bound.

1. **Train the release's profile on `parse`.** `tools/release/pgo.ts` trains format, lint, typecheck
   and, for the addon, `compile` (`tools/release/compile-training.ts`). Nothing calls the addon's
   `parse`, so the ESTree writer has no counts and LLVM may treat it as cold. That could cost the
   released `parse` more than 10%, for a fix of a few lines. UNMEASURED, and that the writer goes cold
   is an inference.
2. **JavaScript's half of `parse`.** 38% of a package `parse` (**provisional**) rebuilds the tree.
   Not profiled.
3. **The rest of the map.** After the change, a compile with a map still counts about 240M Ir (13%)
   more than `task:client` without one; the two entry points differ in more than the map. Most of it
   is in the oxc fork: `SourcemapBuilder` counts the output's columns, and collects names that rsvelte
   drops. Needs a change in the fork.
4. **Selector matching.** 9.4% on networking-toolbox, 1% on shadcn-svelte.
5. **`Names::allocate` and `sanitize_identifier`.** 4.3% together.
6. **The TypeScript strip over the whole output.** 2.3%.
7. **The superlinear shapes above.** No gain on real files; worth it only as protection. Memoizing
   `{@const}` evaluation and indexing silenced spans look the simplest.

## The exact next step

Finish the proof of the change, then idea 1.

1. Build a base harness in a second worktree: check out `7e8b1d99db`, copy in `bench.rs` as
   `crates/languages/svelte/compile/examples/bench.rs`, add `mimalloc-safe.workspace = true` to that
   crate's `[dev-dependencies]`, build, and keep the binary as `$WORK/bin/base`. Build the branch as
   `$WORK/bin/new`.
2. Count `api-client` and `api-server` on the mix and on networking-toolbox with both (this proves
   change 4), and run `dims.sh api-client 500 css-keyframes if-nested` with each binary.
3. Time both on a quiet machine, interleaved, 7 rounds or more. Report the median and the minimum.
4. Build the addon at both commits (`cargo build --release -p rsvelte_node`) and run `addon.mjs`.
5. Run `cargo fmt` with the nightly of `rustfmt.toml`, `cargo clippy --all-targets -- -D warnings`,
   `cargo test`, `cargo test -p rsvelte_command_line --test corpus` and `mise run structure`.
6. Split the commit: the shared writer with the stylesheet's map, then the module's map. Leave out the
   harness and its dependency. Add a changeset (`.changeset/`).
7. Idea 1 with the harness, which builds much less than the addon:

   ```sh
   export CARGO_TARGET_DIR=$WORK/target-pgo
   RUSTFLAGS="-Cprofile-generate=$WORK/pgo/raw" cargo build --release -p rsvelte_svelte_compile --example bench
   # Train as the release does, merge; then add `parse` to the training and merge again.
   $CARGO_TARGET_DIR/release/examples/bench time "api-client;api-server;api-client-dev;api-server-dev" 1 corpus/svelte/<training source>
   llvm-profdata merge -o $WORK/pgo/compile.profdata $WORK/pgo/raw
   RUSTFLAGS="-Cprofile-use=$WORK/pgo/compile.profdata" cargo build --release -p rsvelte_svelte_compile --example bench
   ```

   Compare the time of `parse` between the two profiles and a build without one. The release also
   trains format and lint, which run the parsers but not the ESTree writer. The training sources are in
   `tools/release/pgo-training.json`. If it holds, call `parse` in `compile-training.ts`, and confirm
   with `node tools/release/pgo.ts addon --target x86_64-unknown-linux-gnu`.

## Measuring

```sh
export WORK=<a scratch directory>; mkdir -p $WORK/{bin,cg,dim}; cp *.py *.sh *.mjs $WORK/
CARGO_BUILD_JOBS=2 cargo build --release -p rsvelte_svelte_compile --example bench
cp target/release/examples/bench $WORK/bin/new
B=$WORK/bin/new; U=corpus/svelte/shadcn-svelte
$B time "api-client;api-server;task:client;parse;syntax" 7 $U   # median and minimum thread CPU
$B each api-client 3 corpus/svelte                              # slowest and densest files
$B scale api-client 250 [shape...]                              # growth of synthetic shapes
$B synth if-nested 500 > if.svelte                              # one shape's source
$B dump corpus/svelte > new.txt                                 # hashes; `cmp` with the base's
valgrind --tool=callgrind --callgrind-out-file=cg.out --main-stacksize=100000000 $B one api-client 1 $U
```

An input is a pack, a directory of packs, `corpus/svelte`, one `.svelte` file, or a directory of
units (`<name>/input.svelte`), which `mkunits.py <project> <outdir>` makes.

| Script | Use |
| --- | --- |
| `cga.sh <cg.out>` | inclusive table of a callgrind file |
| `phases.py <cga output> <min %> [regex]` | that table, filtered |
| `edges.py <cg.out> <caller regex> [n]` | inclusive cost of each callee of a function |
| `selfgroups.py <cg.out> [group regex]` | self cost by area |
| `growth.py <n.out> <2n.out>` | the functions that grow faster than the input |
| `dims.sh <mode> <n> <shape>...` | both sizes of each shape, then `growth.py`; runs `$WORK/bin/base` |
| `tog.sh <bin> <mode> <function> <tag> [input]` | self costs only inside one function |
| `addon.mjs <addon.node> <units> <rounds> [api directory]` | the addon against its JavaScript, arm by arm |
| `addon1.mjs <addon.node> <units> <rounds> <client, server or parse>` | the binding alone |

`callgrind_annotate`, `rustfilt` and Python 3 must be on `PATH`.
`data/` holds the raw tables behind this file.

## Setup traps

- **Toolchain.** `rust-toolchain.toml` pins 1.101.0 (LLVM 23.1.8), and only applies inside the
  repository. Used with it: valgrind 3.22.0, Node 26.15.1.
- **Build time** with `CARGO_BUILD_JOBS=2` on the loaded machine (**provisional**): the harness 4.5
  minutes after a change to the kernel, 77 s after a change to the harness alone; the addon 17.5
  minutes, most of it the last crate, whose ThinLTO needs several GB. Two such links at once can run a
  16 GB machine out of memory.
- **The PGO build does not work yet.** The instrumented harness was stopped in its last crates, so
  nothing was trained. LLVM's own `llvm-profdata` 18 of the system is too old for the profiles. Use the
  one of the toolchain: `rustup component add llvm-tools`, or unpack
  `https://static.rust-lang.org/dist/llvm-tools-1.101.0-x86_64-unknown-linux-gnu.tar.xz` and run its
  `llvm-profdata` with `LD_LIBRARY_PATH` set to the toolchain's `lib`. That one starts and reports
  23.1.8.
- **The inputs.** The shadcn-svelte and flowbite-svelte figures come from directories of components
  that are not in the repository. The flowbite-svelte pack holds nearly the same components (1,261 of
  1,263 distinct files); the shadcn-svelte pack holds only 1,251 of 2,164. Measure base and
  change on the same input, and expect other totals from the packs.
- **The corpus** is committed. Its sources' commits are in `corpus/_registry/sources.json`.
- **`addon.mjs`** loads `apps/rsvelte/compiler-api.js`, whose dependencies need `pnpm install`. Rename
  `librsvelte_node.so` to end in `.node`. It expects a directory of units, not a pack.
- **`tog.sh`** takes the demangled name; valgrind demangles before it matches. A mangled name
  collects nothing.
- **`compare_components` and `Components::next`** in a profile (about 24M Ir) are the harness sorting
  its input, not rsvelte.
- **`node_modules` links**, at the root and in `apps/rsvelte`, are untracked, because `.gitignore`
  names directories only. Stage files by name.
