use std::borrow::Cow;
mod old { use super::*;
pub fn normalize_string(
    raw_content: &str,
    preferred_quote: u8,
    quotes_will_change: bool,
) -> Cow<'_, str> {
    // Most strings have no byte to rewrite: find the first one all at once
    let Some(first) = memchr::memchr3(b'\\', b'\r', preferred_quote, raw_content.as_bytes()) else {
        return Cow::Borrowed(raw_content);
    };
    let alternate_quote = if preferred_quote == b'"' { b'\'' } else { b'"' };
    let mut reduced_string = String::new();
    let mut copy_start = 0;
    let mut bytes = raw_content.bytes().enumerate().skip(first).peekable();
    while let Some((byte_index, byte)) = bytes.next() {
        match byte {
            // If the next character is escaped
            b'\\' => {
                if let Some(&(escaped_index, escaped)) = bytes.peek() {
                    if escaped == b'\r' {
                        bytes.next(); // consume the \r
                        // Copy up to (not including) the \r
                        reduced_string.push_str(&raw_content[copy_start..escaped_index]);
                        if bytes.next_if(|(_, b)| *b == b'\n').is_some() {
                            // \\\r\n -> keep \\ and \n, skip \r
                            // The \n will be included when we copy from copy_start
                        } else {
                            // \\\r -> convert \r to \n
                            reduced_string.push('\n');
                        }
                        copy_start = escaped_index + 1;
                    } else if quotes_will_change && escaped == alternate_quote {
                        bytes.next(); // consume the escaped character
                        // Unescape alternate quotes if quotes are changing
                        reduced_string.push_str(&raw_content[copy_start..byte_index]);
                        copy_start = escaped_index;
                    } else {
                        bytes.next(); // consume the escaped character
                    }
                }
            }
            // Normalize \r\n and \r to \n
            b'\r' => {
                reduced_string.push_str(&raw_content[copy_start..byte_index]);
                if bytes.next_if(|(_, b)| *b == b'\n').is_some() {
                    // \r\n -> skip \r, the \n will be included when we copy from copy_start
                } else {
                    // Single \r -> convert to \n
                    reduced_string.push('\n');
                }
                copy_start = byte_index + 1;
            }
            _ => {
                // Escape unescaped preferred-quote occurrences.
                if byte == preferred_quote {
                    reduced_string.push_str(&raw_content[copy_start..byte_index]);
                    reduced_string.push('\\');
                    copy_start = byte_index;
                }
            }
        }
    }

    if copy_start == 0 && reduced_string.is_empty() {
        Cow::Borrowed(raw_content)
    } else {
        // Copy the remaining characters
        reduced_string.push_str(&raw_content[copy_start..]);
        Cow::Owned(reduced_string)
    }
}
}
mod new { use super::*;
pub fn normalize_string(
    raw_content: &str,
    preferred_quote: u8,
    quotes_will_change: bool,
) -> Cow<'_, str> {
    let bytes = raw_content.as_bytes();
    // Only these bytes decide anything: jump from one to the next
    let next_special = |from: usize| {
        memchr::memchr3(b'\\', b'\r', preferred_quote, &bytes[from..]).map(|found| from + found)
    };
    let alternate_quote = if preferred_quote == b'"' { b'\'' } else { b'"' };
    let mut reduced_string = String::new();
    let mut copy_start = 0;
    let mut from = 0;
    while let Some(index) = next_special(from) {
        from = index + 1;
        match bytes[index] {
            b'\\' => {
                let Some(&escaped) = bytes.get(from) else { break };
                from += 1;
                if escaped == b'\r' {
                    // Copy up to (not including) the \r
                    reduced_string.push_str(&raw_content[copy_start..index + 1]);
                    copy_start = from;
                    if bytes.get(from) == Some(&b'\n') {
                        // \\\r\n -> keep \\ and \n, skip \r
                        // The \n will be included when we copy from copy_start
                        from += 1;
                    } else {
                        // \\\r -> convert \r to \n
                        reduced_string.push('\n');
                    }
                } else if quotes_will_change && escaped == alternate_quote {
                    // Unescape alternate quotes if quotes are changing
                    reduced_string.push_str(&raw_content[copy_start..index]);
                    copy_start = index + 1;
                }
            }
            // Normalize \r\n and \r to \n
            b'\r' => {
                reduced_string.push_str(&raw_content[copy_start..index]);
                copy_start = from;
                if bytes.get(from) == Some(&b'\n') {
                    // \r\n -> skip \r, the \n will be included when we copy from copy_start
                    from += 1;
                } else {
                    // Single \r -> convert to \n
                    reduced_string.push('\n');
                }
            }
            // Escape unescaped preferred-quote occurrences.
            _ => {
                reduced_string.push_str(&raw_content[copy_start..index]);
                reduced_string.push('\\');
                copy_start = index;
            }
        }
    }

    if copy_start == 0 && reduced_string.is_empty() {
        Cow::Borrowed(raw_content)
    } else {
        // Copy the remaining characters
        reduced_string.push_str(&raw_content[copy_start..]);
        Cow::Owned(reduced_string)
    }
}
}
fn main() {
    let al = ['\\', '\r', '\n', '"', '\'', 'a', '\u{e9}'];
    let mut n = 0u64;
    for len in 0..=8usize {
        for mut k in 0..al.len().pow(len as u32) {
            let mut s = String::new();
            for _ in 0..len { s.push(al[k % al.len()]); k /= al.len(); }
            for q in [b'"', b'\''] { for ch in [false, true] {
                let (a, b) = (old::normalize_string(&s, q, ch), new::normalize_string(&s, q, ch));
                assert_eq!(a, b, "{s:?} {q} {ch}");
                assert_eq!(matches!(a, Cow::Borrowed(_)), matches!(b, Cow::Borrowed(_)), "borrow {s:?}");
                n += 1;
            } }
        }
    }
    println!("{n} cases equal");
}
