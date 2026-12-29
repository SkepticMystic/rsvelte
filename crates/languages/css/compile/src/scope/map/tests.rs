use rsvelte_kernel::source::positions::Span;

use super::{base64, json};

#[test]
fn base64_pads_like_btoa() {
    assert_eq!(base64(b"a"), "YQ==");
    assert_eq!(base64(b"ab"), "YWI=");
    assert_eq!(base64(b"abc"), "YWJj");
}

// `new MagicString(s)` with `remove(0, 7)`, `appendLeft(10, '.x')`, `remove(12, 20)` and a
// location at 12, then `generateMap({ includeContent: true, source: 'a/App.svelte', file:
// 'a/App.svelte' }).toString()` in magic-string 0.30.21.
#[test]
fn a_map_matches_magic_string() {
    let source = "<style>p {}\n</style>";
    let edits = [(10, 10, ".x")];
    assert_eq!(
        json(source, "a/App.svelte", &edits, Span::new(7, 12), &[12]),
        "{\"version\":3,\"file\":\"App.svelte\",\"sources\":[\"App.svelte\"],\"sourcesConten\
         t\":[\"<style>p {}\\n</style>\"],\"names\":[],\"mappings\":\"AAAO,KAAG;\"}"
    );
}

// As above, with `appendLeft(12, '.x')`, `overwrite(18, 22, 'c\nd')` and a location at each offset
// below; magic-string counts the two emoji units where the offsets here count four bytes.
#[test]
fn a_location_maps_at_a_chunks_start_but_not_on_a_newline_or_in_an_edit() {
    let source = "<style>\np\u{1f600}a{}\r\n\r\nb,\ni{}</style>";
    let edits = [(14, 14, ".x"), (20, 24, "c\nd")];
    let locations = [7, 8, 9, 13, 16, 17, 18, 19, 20, 21, 24, 25];
    let range = Span::new(7, 26);
    let map = json(source, "App.svelte", &edits, range, &locations);
    let mappings = "\"mappings\":\";AACA,CAAC,EAAE,GAAC,EAAE;AACN;AACA;AAAA,CACC,CAAC\"}";
    assert!(map.ends_with(mappings), "{map}");
}
