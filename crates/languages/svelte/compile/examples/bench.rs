//! Measurement harness of the performance work; HANDOFF.md says how to run it. Drop before merging.
#![allow(
    unsafe_code,
    warnings,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::restriction
)]
use std::path::{Path, PathBuf};
use std::time::Instant;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::performance::stack::for_text;
use rsvelte_kernel::source::document::Document;
use rsvelte_svelte_compile::*;

#[global_allocator]
static A: mimalloc_safe::MiMalloc = mimalloc_safe::MiMalloc;

fn pack(file: &Path, out: &mut Vec<(String, String)>) {
    let text = std::fs::read_to_string(file).unwrap();
    let mut at = "# rsvelte pack 1\n".len();
    while at < text.len() {
        let eol = at + text[at..].find('\n').unwrap();
        let header = &text[at + 4..eol];
        let (len, path) = header.split_once(' ').unwrap();
        let len: usize = len.parse().unwrap();
        out.push((
            format!(
                "{}:{path}",
                file.parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
            ),
            text[eol + 1..eol + 1 + len].to_owned(),
        ));
        at = eol + 1 + len + 1;
    }
}

fn load(args: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for arg in args {
        let p = PathBuf::from(arg);
        if p.is_file() && arg.ends_with(".pack") {
            pack(&p, &mut out);
        } else if p.is_file() {
            out.push(("App.svelte".into(), std::fs::read_to_string(&p).unwrap()));
        } else {
            let mut dirs: Vec<_> = std::fs::read_dir(&p)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            dirs.sort();
            for d in dirs {
                let f = d.join("input.svelte");
                if f.exists() {
                    out.push((
                        d.file_name().unwrap().to_str().unwrap().to_owned(),
                        std::fs::read_to_string(f).unwrap(),
                    ));
                } else if d.join("inputs.pack").exists() {
                    pack(&d.join("inputs.pack"), &mut out);
                }
            }
        }
    }
    out.retain(|(n, _)| n.contains(".svelte"));
    out
}

fn options(mode: &str, name: &str) -> CompileOptions {
    CompileOptions {
        filename: name.to_owned(),
        generate: if mode.contains("server") {
            Target::Server
        } else {
            Target::Client
        },
        development: Development {
            dev: mode.contains("dev"),
            hmr: mode.contains("hmr"),
        },
        inject_stylesheet: mode.contains("injected"),
        preserve_whitespace: mode.contains("ws"),
        ..Default::default()
    }
}

fn fnv(s: &str) -> u64 {
    let mut h = 0xCBF29CE484222325u64;
    for b in s.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001B3);
    }
    h
}

/// Runs one mode over one source.
fn run(mode: &str, reg: &Registry, name: &str, src: &str) -> usize {
    match mode {
        "parse" => parse(src, false).map_or(0, |t| t.transfer.into_tables(0, 0).tokens.len()),
        "parse-loose" => parse(src, true).map_or(0, |t| t.transfer.into_tables(0, 0).tokens.len()),
        "syntax" => rsvelte_svelte_syntax::parse::parse(src).map_or(0, |_| 1),
        m if m.starts_with("api-") => outcome(src, &options(m, name))
            .iter()
            .map(String::len)
            .sum(),
        m if m.starts_with("task:") => {
            let tasks: Vec<&str> = m[5..].split(',').collect();
            let doc = Document::new(name.to_owned(), src.to_owned()).unwrap();
            for_text(src.len(), || {
                let ctx = DocumentContext::new(&doc, reg.artifacts());
                let mut n = 0;
                for t in tasks {
                    let mut out = TaskOutput::default();
                    let dev = Development {
                        dev: t.contains("dev"),
                        hmr: false,
                    };
                    let target = if t.contains("server") {
                        Target::Server
                    } else {
                        Target::Client
                    };
                    Compile {
                        mapped: t.contains("map"),
                        ..Compile::new(target, dev)
                    }
                    .run(&ctx, &mut out);
                    n += 1;
                }
                n
            })
        }
        _ => panic!("mode {mode}"),
    }
}

fn synth(dim: &str, n: usize) -> String {
    let r = |f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<String>();
    match dim {
        "script-stmts" => format!(
            "<script>\n{}</script>\n<p>x</p>",
            r(&|i| format!("console.log({i});\n"))
        ),
        "consts" => format!(
            "<script>\n{}</script>\n<p>{{v0}}</p>",
            r(&|i| format!("const v{i} = {i};\n"))
        ),
        "state" => format!(
            "<script>\n{}</script>\n<p>{{v0}}</p>",
            r(&|i| format!("let v{i} = $state({i});\n"))
        ),
        "state-used" => format!(
            "<script>\n{}</script>\n{}",
            r(&|i| format!("let v{i} = $state({i});\n")),
            r(&|i| format!("<button onclick={{() => v{i}++}}>{{v{i}}}</button>\n"))
        ),
        "derived" => format!(
            "<script>\nlet v = $state(0);\n{}</script>\n<p>{{d0}}</p>",
            r(&|i| format!("let d{i} = $derived(v + {i});\n"))
        ),
        "derived-chain" => format!(
            "<script>\nlet d0 = $state(0);\n{}</script>\n<p>{{d{n}}}</p>",
            r(&|i| format!("let d{} = $derived(d{i} + 1);\n", i + 1))
        ),
        "functions" => format!(
            "<script>\nlet v = $state(0);\n{}</script>\n<p>{{f0()}}</p>",
            r(&|i| format!("function f{i}(a) {{ v += a; return v; }}\n"))
        ),
        "functions-chain" => format!(
            "<script>\nlet v = $state(0);\nfunction f0() {{ return v; }}\n{}</script>\n<p>{{f{n}()}}</p>",
            r(&|i| format!("function f{}(a) {{ return f{i}(a); }}\n", i + 1))
        ),
        "one-state-many-reads" => format!(
            "<script>\nlet v = $state(0);\n{}</script>\n<p>{{v}}</p>",
            r(&|i| format!("v = v + {i};\n"))
        ),
        "props" => format!(
            "<script>\nlet {{ {} }} = $props();\n</script>\n<p>{{p0}}</p>",
            r(&|i| format!("p{i} = {i}, "))
        ),
        "props-used" => format!(
            "<script>\nlet {{ {} }} = $props();\n</script>\n{}",
            r(&|i| format!("p{i} = {i}, ")),
            r(&|i| format!("<p>{{p{i}}}</p>\n"))
        ),
        "effects" => format!(
            "<script>\nlet v = $state(0);\n{}</script>\n<p>{{v}}</p>",
            r(&|i| format!("$effect(() => {{ console.log(v, {i}); }});\n"))
        ),
        "class-fields" => format!(
            "<script>\nclass A {{\n{}}}\nconst a = new A();</script>\n<p>{{a.f0}}</p>",
            r(&|i| format!("f{i} = $state({i});\n"))
        ),
        "class-private-fields" => format!(
            "<script>\nclass A {{\n{}\n{}}}\nconst a = new A();</script>\n<p>x</p>",
            r(&|i| format!("#f{i} = $state({i});\n")),
            r(&|i| format!("get g{i}() {{ return this.#f{i}; }}\n"))
        ),
        "classes" => format!(
            "<script>\n{}</script>\n<p>x</p>",
            r(&|i| format!("class A{i} {{ f = $state({i}); }}\n"))
        ),
        "imports" => format!(
            "<script>\n{}</script>\n<p>{{v0}}</p>",
            r(&|i| format!("import v{i} from './v{i}.js';\n"))
        ),
        "import-components" => format!(
            "<script>\n{}</script>\n{}",
            r(&|i| format!("import V{i} from './V{i}.svelte';\n")),
            r(&|i| format!("<V{i} a={{1}} />\n"))
        ),
        "siblings" => r(&|i| format!("<p>text {i}</p>\n")),
        "siblings-dyn" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>\n{}",
            r(&|i| format!("<p>text {{v}}</p>\n"))
        ),
        "siblings-alternate" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>\n{}",
            r(&|i| if i % 2 == 0 {
                "<p>static</p>\n".into()
            } else {
                "<p>{v}</p>\n".into()
            })
        ),
        "text-expr" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>\n<p>{}</p>",
            r(&|i| "a {v} ".into())
        ),
        "nested" => format!("{}x{}", r(&|_| "<div>".into()), r(&|_| "</div>".into())),
        "nested-dyn" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>{}{{v}}{}",
            r(&|_| "<div class={v}>".into()),
            r(&|_| "</div>".into())
        ),
        "nested-indent" => format!(
            "{}x{}",
            (0..n)
                .map(|i| format!("{}<div>\n", "\t".repeat(i)))
                .collect::<String>(),
            (0..n)
                .rev()
                .map(|i| format!("{}</div>\n", "\t".repeat(i)))
                .collect::<String>()
        ),
        "each" => format!(
            "<script>\nlet v = $state([1]);\n</script>\n{}",
            r(&|i| "{#each v as x, i}<p>{x}</p>{/each}\n".into())
        ),
        "each-nested" => format!(
            "<script>\nlet v = $state([1]);\n</script>\n{}<p>x</p>{}",
            r(&|i| format!("{{#each v as x{i}}}")),
            r(&|i| "{/each}".into())
        ),
        "each-nested-use" => format!(
            "<script>\nlet v = $state([1]);\n</script>\n{}<p>x</p>{}",
            r(&|i| format!(
                "{{#each {} as x{i}}}<b>{{x{i}.a}}</b>",
                if i == 0 {
                    "v".into()
                } else {
                    format!("x{}", i - 1)
                }
            )),
            r(&|i| "{/each}".into())
        ),
        "if" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>\n{}",
            r(&|i| format!("{{#if v}}<p>{i}</p>{{/if}}\n"))
        ),
        "if-nested" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>\n{}<p>x</p>{}",
            r(&|i| "{#if v}".into()),
            r(&|i| "{/if}".into())
        ),
        "else-if" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>\n{{#if v == -1}}a{}{{/if}}",
            r(&|i| format!("{{:else if v == {i}}}<p>{i}</p>"))
        ),
        "snippets" => format!(
            "{}\n{{@render s0()}}",
            r(&|i| format!("{{#snippet s{i}()}}<p>x</p>{{/snippet}}\n"))
        ),
        "snippets-render" => format!(
            "{}{}",
            r(&|i| format!("{{#snippet s{i}(a)}}<p>{{a}}</p>{{/snippet}}\n")),
            r(&|i| format!("{{@render s{i}(1)}}\n"))
        ),
        "snippets-chain" => format!(
            "<script>let v=$state(0); v++;</script>{{#snippet s0(a)}}<p>{{v}}</p>{{/snippet}}\n{}{{@render s{n}(1)}}",
            r(&|i| format!(
                "{{#snippet s{}(a)}}{{@render s{i}(a)}}{{/snippet}}\n",
                i + 1
            ))
        ),
        "snippets-nested" => format!(
            "{}<p>x</p>{}",
            r(&|i| format!("{{#snippet s{i}()}}")),
            (0..n)
                .rev()
                .map(|i| format!("{{/snippet}}{{@render s{i}()}}"))
                .collect::<String>()
        ),
        "attributes" => format!("<div {}>x</div>", r(&|i| format!("data-a{i}=\"{i}\" "))),
        "attributes-dyn" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>\n<div {}>x</div>",
            r(&|i| format!("data-a{i}={{v}} "))
        ),
        "component-props" => format!(
            "<script>\nimport C from './C.svelte';\nlet v = $state(0);\nv++;</script>\n<C {} />",
            r(&|i| format!("a{i}={{v}} "))
        ),
        "components" => format!(
            "<script>\nimport C from './C.svelte';\nlet v = $state(0);\nv++;</script>\n{}",
            r(&|i| "<C a={v} b=\"x\" />\n".into())
        ),
        "components-nested" => format!(
            "<script>\nimport C from './C.svelte';\n</script>\n{}<p>x</p>{}",
            r(&|i| "<C>".into()),
            r(&|i| "</C>".into())
        ),
        "components-static" => format!(
            "<script>\nimport C from './C.svelte';\n</script>\n{}",
            r(&|i| "<C.Item a=\"b\">text</C.Item>\n".into())
        ),
        "bind" => format!(
            "<script>\n{}</script>\n{}",
            r(&|i| format!("let v{i} = $state('');\n")),
            r(&|i| format!("<input bind:value={{v{i}}} />\n"))
        ),
        "bind-group" => format!(
            "<script>\nlet g = $state([]);\n</script>\n{}",
            r(&|i| format!("<input type=\"checkbox\" value=\"{i}\" bind:group={{g}} />\n"))
        ),
        "bind-this" => format!(
            "<script>\n{}</script>\n{}",
            r(&|i| format!("let v{i} = $state();\n")),
            r(&|i| format!("<input bind:this={{v{i}}} />\n"))
        ),
        "class-directives" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>\n<div {}>x</div>",
            r(&|i| format!("class:a{i}={{v}} "))
        ),
        "style-directives" => format!(
            "<script>\nlet v = $state(0);\nv++;</script>\n<div {}>x</div>",
            r(&|i| format!("style:--a{i}={{v}} "))
        ),
        "css-rules" => format!(
            "<p class=\"a0\">x</p>\n<style>\n{}</style>",
            r(&|i| format!(".a{i} {{ color: red; }}\n"))
        ),
        "css-rules-elements" => format!(
            "{}\n<style>\n{}</style>",
            r(&|i| format!("<p class=\"a{i}\">x</p>\n")),
            r(&|i| format!(".a{i} {{ color: red; }}\n"))
        ),
        "css-tag-rules-elements" => format!(
            "{}\n<style>\n{}</style>",
            r(&|i| format!("<p class=\"a{i}\">x</p>\n")),
            r(&|i| format!("p {{ color: red; }}\n"))
        ),
        "css-desc-elements" => format!(
            "<div class=\"r\">{}</div>\n<style>\n{}</style>",
            r(&|i| format!("<p class=\"a{i}\">x</p>\n")),
            r(&|i| format!(".r .a{i} {{ color: red; }}\n"))
        ),
        "css-sibling-elements" => format!(
            "{}\n<style>\n.a0 ~ .z {{ color: red; }} .a0 + .a1 {{ color: red; }}</style>",
            r(&|i| format!("<p class=\"a{i}\">x</p>\n"))
        ),
        "css-sibling-all" => format!(
            "{}\n<style>\np ~ p {{ color: red; }}</style>",
            r(&|i| format!("<p class=\"a{i}\">x</p>\n"))
        ),
        "css-sibling-rules" => format!(
            "{}\n<style>\n{}</style>",
            r(&|i| format!("<p class=\"a{i}\">x</p>\n")),
            r(&|i| format!(".a{i} ~ .a0 {{ color: red; }}\n"))
        ),
        "css-sibling-each" => format!(
            "<script>let v=$state([])</script>{{#each v as x}}{}{{/each}}\n<style>\np + p {{ color: red; }}</style>",
            r(&|i| format!("{{#if x}}<p>x</p>{{/if}}\n"))
        ),
        "css-has" => format!(
            "<div>{}</div>\n<style>\ndiv:has(.zz) {{ color: red; }}\ndiv:has(p) {{ color: red; }}</style>",
            r(&|i| format!("<p>x</p>\n"))
        ),
        "css-has-nested" => format!(
            "{}<p>x</p>{}\n<style>\ndiv:has(p) {{ color: red; }}</style>",
            r(&|i| "<div>".into()),
            r(&|i| "</div>".into())
        ),
        "css-nested-desc" => format!(
            "{}<p>x</p>{}\n<style>\ndiv p {{ color: red; }}\ndiv div {{ color: red; }}</style>",
            r(&|i| "<div>".into()),
            r(&|i| "</div>".into())
        ),
        "css-nested-selectors" => format!(
            "<div>x</div>\n<style>\n{}color: red;{}</style>",
            r(&|i| "div { ".into()),
            r(&|i| "}".into())
        ),
        "css-keyframes" => format!(
            "<div>x</div>\n<style>\ndiv {{ {} }}\n{}</style>",
            r(&|i| format!("animation: k{i} 1s;")),
            r(&|i| format!("@keyframes k{i} {{ from {{ top: 0 }} }}\n"))
        ),
        "css-only" => format!(
            "<style>\n{}</style>",
            r(&|i| format!(":global(.a{i}) {{ color: red; }}\n"))
        ),
        "text-long" => format!("<p>{}</p>", r(&|i| "lorem ipsum & ".into())),
        "text-lines" => format!("<p>{}</p>", r(&|i| "lorem ipsum\n\t\t".into())),
        "entities" => format!("<p>{}</p>", r(&|i| "&lt;b&gt; ".into())),
        "comments-html" => r(&|i| "<!-- comment --><p>x</p>\n".into()),
        "comments-only-html" => r(&|i| "<!-- comment -->\n".into()),
        "comments-js" => format!(
            "<script>\n{}</script>\n<p>x</p>",
            r(&|i| "// comment\nfoo();\n".into())
        ),
        "comments-js-only" => format!(
            "<script>\n{}foo();\n</script>\n<p>x</p>",
            r(&|i| "// comment\n".into())
        ),
        "comments-ts" => format!(
            "<script lang=\"ts\">\n{}</script>\n<p>x</p>",
            r(&|i| format!("// comment\ntype A{i} = {{ /** b */ a: 1 }};\nfoo();\n"))
        ),
        "comments-template" => format!("{}", r(&|i| "<p>{/* c */ foo}</p>\n".into())),
        "template-literal" => format!(
            "<script>\nconst a = `{}`;\n</script>\n<p>{{a}}</p>",
            r(&|i| format!("line {i} ${{b}}\n"))
        ),
        "string-long" => format!(
            "<script>\nconst a = '{}';\n</script>\n<p>{{a}}</p>",
            r(&|i| "lorem ipsum ".into())
        ),
        "data-array" => format!(
            "<script>\nconst a = [{}];\n</script>\n<p>{{a}}</p>",
            r(&|i| format!("{{ id: {i}, name: 'n{i}', v: [1, 2, 3] }},\n"))
        ),
        "data-numbers" => format!(
            "<script>\nconst a = [{}];\n</script>\n<p>{{a}}</p>",
            r(&|i| format!("{i},"))
        ),
        "data-state" => format!(
            "<script>\nlet a = $state([{}]);\n</script>\n<p>{{a}}</p>",
            r(&|i| format!("{{ id: {i}, name: 'n{i}', v: [1, 2, 3] }},\n"))
        ),
        "types" => format!(
            "<script lang=\"ts\">\n{}\nlet a: A0;</script>\n<p>{{a}}</p>",
            r(&|i| format!("interface A{i} {{ a: string; b: number }}\n"))
        ),
        "ts-as" => format!(
            "<script lang=\"ts\">\n{}</script>\n<p>x</p>",
            r(&|i| format!("const v{i} = {i} as number;\n"))
        ),
        "svg-paths" => format!(
            "<svg>{}</svg>",
            r(&|i| "<path d=\"M10 10 L 20 20 Z\" />\n".into())
        ),
        "const-tags" => format!(
            "<script>let v = $state([])</script>{{#each v as x}}{}<p>{{c0}}</p>{{/each}}",
            r(&|i| format!("{{@const c{i} = x + {i}}}\n"))
        ),
        "const-tags-chain" => format!(
            "<script>let v = $state([])</script>{{#each v as x}}{{@const c0 = x}}{}<p>{{c{n}}}</p>{{/each}}",
            r(&|i| format!("{{@const c{} = c{i} + 1}}\n", i + 1))
        ),
        "events" => format!(
            "<script>\nlet v = $state(0);\n</script>\n{}",
            r(&|i| "<button onclick={() => v++}>x</button>\n".into())
        ),
        "spread" => format!(
            "<script>\nlet {{ ...rest }} = $props();\n</script>\n{}",
            r(&|i| "<p {...rest}>x</p>\n".into())
        ),
        "spread-attrs" => format!(
            "<script>\nlet {{ ...rest }} = $props();\n</script>\n<p {}>x</p>",
            r(&|i| format!("{{...rest}} a{i}={{1}} "))
        ),
        "stores" => format!(
            "<script>\n{}</script>\n{}",
            r(&|i| format!("import {{ s{i} }} from './s';\n")),
            r(&|i| format!("<p>{{$s{i}}}</p>\n"))
        ),
        "store-one" => format!(
            "<script>\nimport {{ s }} from './s';\n</script>\n{}",
            r(&|i| format!("<p>{{$s}}</p>\n"))
        ),
        "exports" => format!(
            "<script>\n{}</script>\n<p>x</p>",
            r(&|i| format!("export function f{i}() {{}}\n"))
        ),
        "module-exports" => format!(
            "<script module>\n{}</script>\n<p>x</p>",
            r(&|i| format!("export const f{i} = {i};\n"))
        ),
        "shadowed-names" => format!(
            "<script>\n{}</script>\n{}",
            r(&|i| format!("{{ let div = {i}; let p_{i} = 1; }}\n")),
            r(&|i| "<div><p>{Math.random()}</p></div>\n".into())
        ),
        "ids" => format!("{}", r(&|i| "<div><b>{Math.random()}</b></div>".into())),
        "await" => format!(
            "<script>\nlet p = $state();\n</script>\n{}",
            r(&|i| "{#await p}a{:then x}<p>{x}</p>{:catch e}{e}{/await}\n".into())
        ),
        "key" => format!(
            "<script>\nlet p = $state();\n</script>\n{}",
            r(&|i| "{#key p}<p>x</p>{/key}\n".into())
        ),
        "actions" => format!(
            "<script>\nlet a = () => {{}};\n</script>\n{}",
            r(&|i| "<p use:a>x</p>\n".into())
        ),
        "transitions" => format!(
            "<script>\nimport {{fade}} from 'svelte/transition';\nlet v = $state(0); v++;</script>\n{}",
            r(&|i| "{#if v}<p transition:fade>x</p>{/if}\n".into())
        ),
        "ternary-attrs" => format!(
            "<script>\nlet v = $state(0); v++;</script>\n{}",
            r(&|i| "<p class={v ? 'a' : 'b'} title=\"a {v} b\">x</p>\n".into())
        ),
        "binary-chain" => format!(
            "<script>\nlet v = $state(0); v++;</script>\n<p>{{{}0}}</p>",
            r(&|i| "v + ".into())
        ),
        "object-literal-attr" => format!(
            "<script>\nimport C from './C.svelte'; let v = $state(0); v++;</script>\n<C a={{{{{}}}}} />",
            r(&|i| format!("k{i}: v, "))
        ),
        "ids-many-errors" => format!("{}", r(&|i| "<img src=\"a\">\n".into())),
        "a11y" => format!("{}", r(&|i| "<div onclick={() => {}}>x</div>\n".into())),
        "warn-state-ref" => format!(
            "<script>\nlet v = $state(0);\n{}</script>\n<p>{{v}}</p>",
            r(&|i| "console.log(v);\n".into())
        ),
        "pre" => format!(
            "<pre>{}</pre>",
            r(&|i| "<span class=\"tok\">x</span> = \n".into())
        ),
        "options" => format!(
            "<select>{}</select>",
            r(&|i| format!("<option value=\"{i}\">{i}</option>\n"))
        ),
        "table" => format!(
            "<table><tbody>{}</tbody></table>",
            r(&|i| "<tr><td>a</td><td>b</td></tr>\n".into())
        ),
        "nested-fns" => format!(
            "<script>\nlet v = $state(0);\n{}v++{};</script>\n<p>{{v}}</p>",
            r(&|i| "(() => {".into()),
            r(&|i| "})()".into())
        ),
        "destructure" => format!(
            "<script>\nlet {{ {} }} = $state({{}});\n</script>\n<p>{{p0}}</p>",
            r(&|i| format!("p{i}, "))
        ),
        "svelte-element" => format!(
            "<script>\nlet v = $state('a'); v='b';</script>\n{}",
            r(&|i| "<svelte:element this={v}>x</svelte:element>\n".into())
        ),
        "html-tag" => format!(
            "<script>\nlet v = $state('a'); v='b';</script>\n{}",
            r(&|i| "<p>{@html v}</p>\n".into())
        ),
        "slots" => format!(
            "<script>\nimport C from './C.svelte';\n</script>\n<C>{}</C>",
            r(&|i| format!("<p slot=\"s{i}\">x</p>\n"))
        ),
        "long-names" => format!(
            "<script>\nlet v = $state('a'); v='b';</script>\n{}",
            r(&|i| "<p>{v}</p><b>{v}</b><i>{v}</i><u>{v}</u>\n".into())
        ),
        _ => panic!("dimension {dim}"),
    }
}

const DIMENSIONS: &str = "script-stmts consts state state-used derived derived-chain functions functions-chain one-state-many-reads props props-used effects class-fields class-private-fields classes imports import-components siblings siblings-dyn siblings-alternate text-expr nested nested-dyn nested-indent each each-nested each-nested-use if if-nested else-if snippets snippets-render snippets-chain snippets-nested attributes attributes-dyn component-props components components-nested components-static bind bind-group bind-this class-directives style-directives css-rules css-rules-elements css-tag-rules-elements css-desc-elements css-sibling-elements css-sibling-all css-sibling-rules css-sibling-each css-has css-has-nested css-nested-desc css-nested-selectors css-keyframes css-only text-long text-lines entities comments-html comments-only-html comments-js comments-js-only comments-ts comments-template template-literal string-long data-array data-numbers data-state types ts-as svg-paths const-tags const-tags-chain events spread spread-attrs stores store-one exports module-exports shadowed-names ids await key actions transitions ternary-attrs binary-chain object-literal-attr ids-many-errors a11y warn-state-ref pre options table nested-fns destructure svelte-element html-tag slots long-names";

fn cpu() -> f64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut now) };
    now.tv_sec as f64 * 1e3 + now.tv_nsec as f64 / 1e6
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || real(args))
        .unwrap()
        .join()
        .unwrap();
}

fn real(args: Vec<String>) {
    let mut reg = Registry::new();
    register(&mut reg);
    match args[0].as_str() {
        // bench time <modes;> <rounds> <paths...>
        "time" => {
            let modes: Vec<&str> = args[1].split(';').collect();
            let rounds: usize = args[2].parse().unwrap();
            let files = load(&args[3..]);
            let bytes: usize = files.iter().map(|f| f.1.len()).sum();
            let mut t = vec![Vec::new(); modes.len()];
            for round in 0..=rounds {
                for (k, m) in modes.iter().enumerate() {
                    let start = cpu();
                    let mut n = 0;
                    for (name, src) in &files {
                        n += std::hint::black_box(run(m, &reg, name, src));
                    }
                    if round > 0 || rounds == 0 {
                        t[k].push(cpu() - start);
                    }
                }
            }
            println!("{} files {bytes} bytes", files.len());
            for (k, m) in modes.iter().enumerate() {
                t[k].sort_by(f64::total_cmp);
                println!(
                    "{m:40} median {:8.1} ms  min {:8.1} ms",
                    t[k][t[k].len() / 2],
                    t[k][0]
                );
            }
        }
        // bench each <mode> <rounds> <paths..>: slowest by ns/byte
        "each" => {
            let rounds: usize = args[2].parse().unwrap();
            let files = load(&args[3..]);
            let mut out = Vec::new();
            for (name, src) in &files {
                let mut best = f64::MAX;
                for _ in 0..rounds {
                    let s = cpu();
                    std::hint::black_box(run(&args[1], &reg, name, src));
                    best = best.min(cpu() - s);
                }
                out.push((best, src.len(), name));
            }
            let total: f64 = out.iter().map(|o| o.0).sum();
            let bytes: usize = out.iter().map(|o| o.1).sum();
            println!(
                "total {total:.1} ms, {} files {bytes} bytes, {:.1} ns/byte",
                out.len(),
                total * 1e6 / bytes as f64
            );
            out.sort_by(|a, b| b.0.total_cmp(&a.0));
            println!("-- slowest");
            for (t, l, n) in out.iter().take(25) {
                println!("{t:9.3} ms {l:8} B {:7.1} ns/B {n}", t * 1e6 / *l as f64);
            }
            out.sort_by(|a, b| (b.0 / b.1 as f64).total_cmp(&(a.0 / a.1 as f64)));
            println!("-- by ns/byte, over 3000 bytes");
            for (t, l, n) in out.iter().filter(|o| o.1 > 3000).take(40) {
                println!("{t:9.3} ms {l:8} B {:7.1} ns/B {n}", t * 1e6 / *l as f64);
            }
        }
        "synth" => print!("{}", synth(&args[1], args[2].parse().unwrap())),
        // bench scale <mode> <base N> <dims...>
        "scale" => {
            let base: usize = args[2].parse().unwrap();
            let dims: Vec<&str> = if args.len() > 3 {
                args[3..].iter().map(String::as_str).collect()
            } else {
                DIMENSIONS.split(' ').collect()
            };
            for d in dims {
                let mut row = Vec::new();
                for n in [base, base * 2, base * 4, base * 8] {
                    let src = synth(d, n);
                    let mut best = f64::MAX;
                    let begin = cpu();
                    for _ in 0..7 {
                        let s = cpu();
                        std::hint::black_box(run(&args[1], &reg, "App.svelte", &src));
                        best = best.min(cpu() - s);
                        if cpu() - begin > 1500.0 {
                            break;
                        }
                    }
                    row.push((best, src.len()));
                }
                let ok = if args[1].starts_with("api") {
                    let s = synth(d, base);
                    let o = outcome(&s, &options(&args[1], "App.svelte"));
                    if o.len() == 1 {
                        format!("ERROR {}", &o[0][..o[0].len().min(120)])
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                println!(
                    "{d:26} {:8.3} {:8.3} {:8.3} {:8.3} ms  x{:.2} x{:.2} x{:.2}  {:6.0} ns/B {ok}",
                    row[0].0,
                    row[1].0,
                    row[2].0,
                    row[3].0,
                    row[1].0 / row[0].0,
                    row[2].0 / row[1].0,
                    row[3].0 / row[2].0,
                    row[3].0 * 1e6 / row[3].1 as f64
                );
            }
        }
        // bench dump <paths...>: hashes of every output
        "dump" => {
            for (name, src) in load(&args[1..]) {
                for m in [
                    "api-client",
                    "api-server",
                    "api-client-dev",
                    "api-server-dev",
                    "api-client-dev-hmr",
                    "api-client-injected",
                    "api-server-injected",
                    "api-client-dev-injected",
                    "api-client-ws",
                ] {
                    let r = std::panic::catch_unwind(|| outcome(&src, &options(m, &name)));
                    match r {
                        Ok(o) => println!(
                            "{name} {m} {}",
                            o.iter()
                                .map(|s| format!("{:x}", fnv(s)))
                                .collect::<Vec<_>>()
                                .join(" ")
                        ),
                        Err(_) => println!("{name} {m} PANIC"),
                    }
                }
                if src.len() > 200_000 {
                    continue;
                }
                let docs = [Document::new(name.clone(), src.clone()).unwrap()];
                let opts = rsvelte_kernel::computation::pipeline::RunOptions {
                    tasks: &[],
                    sharing: rsvelte_kernel::computation::pipeline::Sharing::Isolated,
                    threads: Some(1),
                };
                for r in rsvelte_kernel::computation::pipeline::run(&reg, &docs, &opts).unwrap() {
                    if let Some(p) = &r.panic {
                        println!("{name} PANIC {p}");
                    }
                    for (t, out) in &r.outputs {
                        println!("{name} {t} {:x}", fnv(&format!("{out:?}")));
                    }
                }
            }
        }
        // bench one <mode> <rounds> <paths..>: silent, for callgrind
        "one" => {
            let files = load(&args[3..]);
            for _ in 0..args[2].parse::<usize>().unwrap() {
                for (name, src) in &files {
                    std::hint::black_box(run(&args[1], &reg, name, src));
                }
            }
        }
        _ => panic!(),
    }
}
