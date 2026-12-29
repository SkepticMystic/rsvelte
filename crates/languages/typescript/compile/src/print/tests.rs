use oxc_allocator::Allocator;
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_parser::Parser;
use oxc_span::SourceType;
use rsvelte_kernel::output::emitter::{Emitter, Mapping};
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex};

use super::{Layout, print, print_after, print_with};

/// Checks the map after `head` against one written from the byte offsets of every token the
/// printer maps, by indexes of the lines the printer counts. Returns how many it maps.
fn mapped_by_offsets(head: &str, source: &str) -> usize {
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, SourceType::mjs())
        .parse()
        .program;
    let printed = Codegen::new()
        .with_options(CodegenOptions {
            source_map_path: Some("source".into()),
            source_map_nodes_only: true,
            ..CodegenOptions::default()
        })
        .build(&program);
    let generated = LineIndex::with_breaks(&printed.code, LineBreaks::Ecmascript);
    let original = LineIndex::with_breaks(source, LineBreaks::Ecmascript);
    let offset = |index: &LineIndex, line: u32, column: u32| {
        (index.offset(line + 1, column)).expect("a position of the text")
    };
    let mappings: Vec<_> = (printed.map.expect("a source map").get_tokens())
        .map(|token| Mapping {
            generated: head.len() as u32
                + offset(&generated, token.get_dst_line(), token.get_dst_col()),
            source_text: offset(&original, token.get_src_line(), token.get_src_col()),
            len: 0,
        })
        .collect();
    let count = mappings.len();
    let emitter = Emitter {
        out: format!("{head}{}", printed.code),
        mappings,
        ..Emitter::default()
    };
    let expected = emitter.source_map(source, &LineIndex::new(source), "a.js");
    let actual = print_after(&[head], &program, Some("a.js"), Layout::Oxc);
    assert_eq!(actual.code, emitter.out);
    assert_eq!(actual.map, Some(expected), "{:?}", actual.code);
    count
}

#[test]
fn a_map_counts_the_lines_and_columns_that_byte_offsets_give() {
    for source in [
        "let é = 'ü😀';\r\nconst t = `a\u{2028}b\r\nc`;\nf(é, t, `${é}x`);\n",
        "let a = 1;\rlet b = '\u{2029}';\u{2029}g(a, b);\n",
        "\u{feff}let a = 1; f(a);\nf(a);\n",
        "let a = 1;\nf(a);\n",
    ] {
        for head in ["", "/* a\n */\n", "/* 😀\u{2028} */ "] {
            let mapped = mapped_by_offsets(head, source);
            assert!(mapped > 4, "{mapped} in {source:?}");
        }
    }
}

#[test]
fn a_template_keeps_a_script_close_tag_as_written() {
    let source = "let a = `\\</script\\>`;\nlet b = '</script>';\n";
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, SourceType::mjs())
        .parse()
        .program;
    let printed = print(&program);
    assert!(printed.contains(r"`\</script\>`"), "{printed}");
    assert!(printed.contains("\"</script>\""), "{printed}");
}

#[test]
fn each_print_owns_exactly_its_output() {
    let allocator = Allocator::default();
    let parse = |source| {
        Parser::new(&allocator, source, SourceType::mjs())
            .parse()
            .program
    };
    let (long, short) = (parse("let a = [1, 2, 3, 4, 5, 6, 7, 8, 9];"), parse("a;"));
    let first = print(&long);
    let second = print(&short);
    assert_eq!(
        (first.as_str(), second.as_str()),
        (
            "let a = [\n\t1,\n\t2,\n\t3,\n\t4,\n\t5,\n\t6,\n\t7,\n\t8,\n\t9\n];\n",
            "a;\n"
        )
    );
    assert_eq!(second.capacity(), second.len());
}

#[test]
fn only_a_named_source_gets_a_map() {
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, "f(a);\n", SourceType::mjs())
        .parse()
        .program;
    let unmapped = print_after(&["/* a", " */\n"], &program, None, Layout::Oxc);
    let bare = print_with(&program, Layout::Oxc);
    assert_eq!(unmapped.code, format!("/* a */\n{bare}"));
    assert_eq!(unmapped.map, None);
}
