//! Source map (version 3) encoding.

use super::structured_data::write_string;

#[cfg(test)]
mod tests;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Writes the source map of a text to its one source as JSON, segment by segment in the order of
/// the generated text.
#[derive(Debug)]
pub struct SourceMapWriter {
    /// ASCII after the fields before the mappings, so it is pushed as bytes.
    json: Vec<u8>,
    /// Of the last segment, each a line and a UTF-16 column from 0.
    generated: (u32, u32),
    original: (u32, u32),
    first_in_line: bool,
}

impl SourceMapWriter {
    /// A writer that names the source `source_name`, with room for `mappings` bytes of mappings.
    #[must_use]
    pub fn new(source_name: &str, mappings: usize) -> Self {
        let mut fields = String::with_capacity(64 + source_name.len() + mappings);
        fields.push_str("{\"version\":3,\"sources\":[");
        write_string(&mut fields, source_name);
        fields.push(']');
        Self::after(fields)
    }

    /// A writer that goes on after `json`, the start of the source map's object up to its `names`.
    #[must_use]
    pub fn after(mut json: String) -> Self {
        // The mappings are base64 digits, commas and semicolons, which JSON writes unescaped.
        json.push_str(",\"names\":[],\"mappings\":\"");
        Self {
            json: json.into_bytes(),
            generated: (0, 0),
            original: (0, 0),
            first_in_line: true,
        }
    }

    /// Maps `generated` to `original`, each a line and a UTF-16 column from 0.
    pub fn segment(&mut self, generated: (u32, u32), original: (u32, u32)) {
        debug_assert!(
            generated >= self.generated,
            "segments follow the generated text"
        );
        self.reach_line(generated.0);
        if !self.first_in_line {
            self.json.push(b',');
        }
        self.first_in_line = false;
        self.delta(self.generated.1, generated.1);
        // The one source.
        self.json.push(b'A');
        self.delta(self.original.0, original.0);
        self.delta(self.original.1, original.1);
        (self.generated, self.original) = (generated, original);
    }

    /// Ends the generated lines before `line`, from 0, which a segment on it does too.
    pub fn reach_line(&mut self, line: u32) {
        while self.generated.0 < line {
            self.json.push(b';');
            self.generated = (self.generated.0 + 1, 0);
            self.first_in_line = true;
        }
    }

    /// Maps each character of `line` after its first, both columns moving alike from the last
    /// segment, which maps the first. Returns the UTF-16 units of all but the last.
    pub fn steps(&mut self, line: &str) -> u32 {
        const ASCII: &[u8] =
            b",CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC,CAAC";
        let mut units = 0;
        if line.is_ascii() {
            // A line is part of the output, whose offsets are u32.
            units = (line.len() as u32).saturating_sub(1);
            self.json.reserve(units as usize * 5);
            let mut left = units as usize;
            while left > 0 {
                let n = left.min(ASCII.len() / 5);
                self.json.extend_from_slice(&ASCII[..n * 5]);
                left -= n;
            }
        } else {
            let mut chars = line.chars().peekable();
            while let (Some(c), Some(_)) = (chars.next(), chars.peek()) {
                let (segment, step) = if u32::from(c) > 0xFFFF {
                    (b",EAAE", 2)
                } else {
                    (b",CAAC", 1)
                };
                self.json.extend_from_slice(segment);
                units += step;
            }
        }
        self.generated.1 += units;
        self.original.1 += units;
        units
    }

    /// The source map's JSON.
    ///
    /// # Panics
    ///
    /// Never: the bytes pushed after the first fields are ASCII.
    #[must_use]
    pub fn finish(mut self) -> String {
        self.json.extend_from_slice(b"\"}");
        String::from_utf8(self.json).expect("a string and ASCII")
    }

    /// The step from `from` to `to` as a base64 VLQ.
    #[inline]
    fn delta(&mut self, from: u32, to: u32) {
        let step = i64::from(to) - i64::from(from);
        let mut rest = (step.unsigned_abs() << 1) | u64::from(step < 0);
        while rest > 31 {
            self.json.push(BASE64[(rest & 31 | 32) as usize]);
            rest >>= 5;
        }
        self.json.push(BASE64[rest as usize]);
    }
}
