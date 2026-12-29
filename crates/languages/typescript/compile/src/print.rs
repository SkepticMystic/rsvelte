//! Printing a JavaScript tree with `oxc_codegen`.
//!
//! [`Layout::Oxc`] is `oxc_codegen`'s own layout; [`Layout::Esrap`] follows esrap's text where
//! the two differ.

use oxc_allocator::Allocator;
use oxc_ast::ast::{ExpressionStatement, Program};
pub use oxc_codegen::Expansion;
use oxc_codegen::{
    Codegen, CodegenOptions, CodegenReturn, CommentOptions, DirectiveStatements, StatementExpansion,
};
use rsvelte_kernel::output::source_map::SourceMapWriter;
use rsvelte_kernel::source::positions::{LineBreaks, LineCursor, LineIndex};

mod comments;
#[cfg(test)]
mod tests;

use comments::CommentCursor;

/// Whose layout the text follows where printers of the same tree differ.
#[derive(Clone, Copy, Debug)]
pub enum Layout<'o> {
    /// `oxc_codegen`'s, with each comment before the node it is attached to.
    Oxc,
    /// Upstream's printer, esrap: comments where it puts them by the source positions the printed
    /// nodes keep, operands in parentheses where its precedence table ranks them lower, and bare
    /// the string statements the lowering moved out of a prologue, wherever they landed.
    Esrap(Directives<'o>),
}

/// The string statements a lowering moved out of a prologue, by their addresses in the output
/// arena: esrap prints a statement it read as a directive bare, and any other string statement in
/// parentheses.
#[derive(Clone, Copy)]
pub struct Directives<'o>(DirectiveStatements<'o>);

impl<'o> Directives<'o> {
    /// `statements` holds the address of each moved statement, see [`address`].
    #[must_use]
    pub fn new(allocator: &'o Allocator, statements: &[usize]) -> Self {
        let statements: &'o [usize] = allocator.alloc_slice_copy(statements);
        Self(allocator.alloc(move |statement: &ExpressionStatement<'_>| {
            statements.contains(&address(statement))
        }))
    }
}

impl std::fmt::Debug for Directives<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Directives").finish_non_exhaustive()
    }
}

/// What keys a statement in [`Directives`]: an arena node does not move.
#[must_use]
pub fn address(statement: &ExpressionStatement<'_>) -> usize {
    std::ptr::from_ref(statement).addr()
}

fn codegen<'a>(program: &Program<'a>, options: CodegenOptions, layout: Layout<'a>) -> Codegen<'a> {
    let Layout::Esrap(directives) = layout else {
        return Codegen::new().with_options(options);
    };
    // The cursor writes every comment: esrap knows no annotation, so a `@__PURE__` mark is placed
    // or dropped like any other comment.
    let options = CodegenOptions {
        esrap_precedence: true,
        comments: CommentOptions::disabled(),
        ..options
    };
    let codegen = Codegen::new()
        .with_directive_statements(directives.0)
        .with_options(options);
    // Without comments the cursor would only cost allocations.
    if program.comments.is_empty() {
        return codegen;
    }
    let cursor = CommentCursor::new(program.source_text, &program.comments);
    codegen.with_comment_hook(Box::new(cursor))
}

thread_local! {
    static BUFFER: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// One buffer per thread grows once; each program gets a copy of exactly its output's length,
/// which starts with `head`.
fn printed<'a>(codegen: Codegen<'a>, program: &Program<'a>, head: &[&str]) -> CodegenReturn<'a> {
    let buffer = BUFFER.with_borrow_mut(std::mem::take);
    let mut printed = codegen.with_buffer(buffer).build(program);
    let mut code = String::with_capacity(head_len(head) + printed.code.len());
    code.extend(head.iter().copied());
    code.push_str(&printed.code);
    BUFFER.with_borrow_mut(|b| *b = std::mem::replace(&mut printed.code, code));
    printed
}

#[must_use]
pub fn print(program: &Program<'_>) -> String {
    print_with(program, Layout::Oxc)
}

#[must_use]
pub fn print_with<'a>(program: &Program<'a>, layout: Layout<'a>) -> String {
    printed(codegen(program, options(), layout), program, &[]).code
}

/// [`print()`] as TypeScript's emit lays it out: with the parentheses the tree holds, as it keeps
/// those of its source, and a space before a tagged template's template.
#[must_use]
pub fn print_with_parentheses(program: &Program<'_>) -> String {
    let options = CodegenOptions {
        parentheses_as_written: true,
        space_before_template: true,
        ..options()
    };
    printed(codegen(program, options, Layout::Oxc), program, &[]).code
}

/// [`print()`], with what `expand` returns printed in place of a statement.
#[must_use]
pub fn print_expanding<'a>(program: &Program<'a>, expand: StatementExpansion<'a>) -> String {
    let codegen = Codegen::new()
        .with_options(options())
        .with_statement_expansion(expand);
    printed(codegen, program, &[]).code
}

/// Upstream's printer keeps a template literal's text as written, `</script` too, a number's and
/// a directive's.
fn options() -> CodegenOptions {
    CodegenOptions {
        escape_script_close_tag: false,
        numbers_as_written: true,
        directives_as_written: true,
        ..CodegenOptions::default()
    }
}

/// A printed program.
#[derive(Debug)]
pub struct Printed {
    pub code: String,
    /// The source map (version 3) of `code`, as JSON.
    pub map: Option<String>,
}

/// [`print_with()`] after the pieces of `head`, which map nowhere; with `source_name`, also the
/// map to the source of that name, a segment wherever the printer maps a node back into it.
#[must_use]
pub fn print_after<'a>(
    head: &[&str],
    program: &Program<'a>,
    source_name: Option<&str>,
    layout: Layout<'a>,
) -> Printed {
    let options = CodegenOptions {
        source_map_path: source_name.map(Into::into),
        // The corpus compares the map with esrap's, which maps only where printed nodes start or
        // end.
        source_map_nodes_only: source_name.is_some(),
        ..options()
    };
    let printed = printed(codegen(program, options, layout), program, head);
    let map = source_name.and_then(|name| source_map(head, &printed, program.source_text, name));
    Printed {
        code: printed.code,
        map,
    }
}

fn head_len(head: &[&str]) -> usize {
    head.iter().map(|piece| piece.len()).sum()
}

/// The JSON of the map in `printed`, which the printer made of the code after `head`. The printer
/// counts each position from a byte offset of its text, so every one exists and none is checked.
fn source_map(
    head: &[&str],
    printed: &CodegenReturn<'_>,
    source: &str,
    source_name: &str,
) -> Option<String> {
    let map = printed.map.as_ref()?;
    let (head, code) = printed.code.split_at(head_len(head));
    let (head_line, head_column) = LineCursor::new(head, None).line_column(head.len() as u32);
    let (generated, original) = (Newlines::new(code), Newlines::new(source));
    // The compilers read a file without its byte order mark, so its first line counts from after
    // it.
    let mark = u32::from(source.starts_with('\u{feff}'));
    // About eight bytes a segment, measured over the corpus.
    let mut writer = SourceMapWriter::new(source_name, 8 * map.get_tokens().len());
    for token in map.get_tokens() {
        let mut to = generated.position(token.get_dst_line(), token.get_dst_col());
        if to.0 == 0 {
            to.1 += head_column;
        }
        let mut from = original.position(token.get_src_line(), token.get_src_col());
        if from.0 == 0 {
            from.1 = from.1.saturating_sub(mark);
        }
        // The cursor counts lines from 1.
        writer.segment((to.0 + head_line - 1, to.1), from);
    }
    Some(writer.finish())
}

/// The lines of a text as the official map counts them, each ending in `\n`, by the printer's,
/// which ECMAScript's other line terminators end too: a lone CR, LS and PS.
struct Newlines {
    /// The line and the UTF-16 column where each of the printer's lines starts; `None` when the
    /// lines are the same.
    starts: Option<Vec<(u32, u32)>>,
}

impl Newlines {
    fn new(text: &str) -> Self {
        // Single-character searches, which are fast; a pattern of several characters is not.
        let others = text.contains('\u{2028}')
            || text.contains('\u{2029}')
            || (text.match_indices('\r')).any(|(i, _)| text.as_bytes().get(i + 1) != Some(&b'\n'));
        Self {
            starts: others.then(|| Self::starts(text)),
        }
    }

    fn starts(text: &str) -> Vec<(u32, u32)> {
        let index = LineIndex::with_breaks(text, LineBreaks::Ecmascript);
        let mut newlines = LineCursor::new(text, None);
        (1..=index.line_count() as u32)
            .filter_map(|line| index.line_span(line))
            .map(|span| {
                let (line, column) = newlines.line_column(span.start_offset);
                (line - 1, column)
            })
            .collect()
    }

    /// The line and column, from 0, of a line and column the printer counts in the same text, so
    /// that its line is one of `starts`.
    fn position(&self, line: u32, column: u32) -> (u32, u32) {
        self.starts.as_ref().map_or((line, column), |starts| {
            let (line, start) = starts[line as usize];
            (line, start + column)
        })
    }
}
