//! The source map `magic-string` writes for the edits of a development stylesheet, which Svelte
//! appends to a stylesheet it injects.

use std::fmt::Write as _;

use rsvelte_kernel::output::source_map::SourceMapWriter;
use rsvelte_kernel::source::positions::{LineCursor, Span};

/// `magic-string`'s `Mappings`: segments of 0-based lines and UTF-16 columns.
struct Mappings {
    writer: SourceMapWriter,
    /// Where the text written so far ends.
    line: u32,
    column: u32,
}

impl Mappings {
    fn segment(&mut self, at: (u32, u32)) {
        self.writer.segment((self.line, self.column), at);
    }

    const fn newline(&mut self) {
        self.line += 1;
        self.column = 0;
    }

    fn advance(&mut self, text: &str) {
        let mut lines = text.split('\n');
        let mut last = lines.next().unwrap_or_default();
        for line in lines {
            self.newline();
            last = line;
        }
        self.column += utf16(last);
    }

    /// `addEdit`: a segment at the start of each line of `content`, all at `at`.
    fn edit(&mut self, content: &str, at: (u32, u32)) {
        if content.is_empty() {
            return;
        }
        let mut rest = content;
        while let Some(newline) = rest.find('\n')
            && newline + 1 < rest.len()
        {
            self.segment(at);
            self.newline();
            rest = &rest[newline + 1..];
        }
        self.segment(at);
        self.advance(rest);
    }

    /// `addUneditedChunk`: a segment at the start of the chunk and of each of its lines, and at
    /// each location the walk marked, but none at a line's end.
    fn unedited(&mut self, source: &str, chunk: Span, mut at: (u32, u32), locations: &[u32]) {
        let after = locations.partition_point(|&location| location <= chunk.start_offset);
        let mut locations = locations[after..].iter().copied().peekable();
        let mut start = chunk.start_offset;
        for line in chunk.text(source).split_inclusive('\n') {
            let text = line.strip_suffix('\n').unwrap_or(line);
            let end = start + text.len() as u32;
            let mut from = start;
            while from < end {
                self.segment(at);
                while locations.next_if(|&location| location <= from).is_some() {}
                let to = locations.next_if(|&location| location < end).unwrap_or(end);
                let units = utf16(Span::new(from, to).text(source));
                at.1 += units;
                self.column += units;
                from = to;
            }
            if text.len() < line.len() {
                at = (at.0 + 1, 0);
                self.newline();
            }
            start += line.len() as u32;
        }
    }
}

/// The source map of the stylesheet that `edits` make of `range` of `source`, with `locations`
/// sorted: `magic-string`'s `generateMap({ includeContent: true, source: filename, file: filename
/// })` as JSON.
pub(super) fn json(
    source: &str,
    filename: &str,
    edits: &[(u32, u32, &str)],
    range: Span,
    locations: &[u32],
) -> String {
    let name = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    // About nine bytes a segment, and at most one segment for each location.
    let mut fields =
        String::with_capacity(128 + 2 * name.len() + source.len() * 9 / 8 + 9 * locations.len());
    fields.push_str("{\"version\":3,\"file\":");
    json_string(&mut fields, name);
    fields.push_str(",\"sources\":[");
    json_string(&mut fields, name);
    fields.push_str("],\"sourcesContent\":[");
    json_string(&mut fields, source);
    fields.push(']');
    let mut mappings = Mappings {
        writer: SourceMapWriter::after(fields),
        line: 0,
        column: 0,
    };
    // The edits are in order, so one pass over the source locates them all.
    let mut lines = LineCursor::new(source, None);
    let mut locate = |offset: u32| {
        let (line, column) = lines.line_column(offset);
        (line - 1, column)
    };
    let mut position = range.start_offset;
    for &(start, end, text) in edits {
        if position < start {
            let chunk = Span::new(position, start);
            mappings.unedited(source, chunk, locate(position), locations);
        }
        if start == end {
            mappings.advance(text);
        } else {
            mappings.edit(text, locate(start));
        }
        position = end;
    }
    if position < range.end_offset {
        let chunk = Span::new(position, range.end_offset);
        mappings.unedited(source, chunk, locate(position), locations);
    }
    mappings.writer.reach_line(mappings.line);
    mappings.writer.finish()
}

/// `SourceMap.toUrl()`.
pub(super) fn url(json: &str) -> String {
    format!(
        "data:application/json;charset=utf-8;base64,{}",
        base64(json.as_bytes())
    )
}

fn utf16(text: &str) -> u32 {
    if text.is_ascii() {
        text.len() as u32
    } else {
        text.encode_utf16().count() as u32
    }
}

/// `JSON.stringify` of a string, the text between escapes copied a run at a time. The kernel's
/// writer spells `\b` and `\f` in another way.
fn json_string(out: &mut String, text: &str) {
    out.push('"');
    let mut run = 0;
    for (i, &b) in text.as_bytes().iter().enumerate() {
        if b >= 0x20 && b != b'"' && b != b'\\' {
            continue;
        }
        out.push_str(&text[run..i]);
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x8 => out.push_str("\\b"),
            0xC => out.push_str("\\f"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            _ => write!(out, "\\u{b:04x}").expect("a String takes any write"),
        }
        run = i + 1;
    }
    out.push_str(&text[run..]);
    out.push('"');
}

const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
