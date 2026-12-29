use std::time::Instant;
fn main() {
    let options = rsvelte_svelte_format::Options::default();
    for path in std::io::stdin().lines() {
        let path = path.unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let mut best = u128::MAX;
        for _ in 0..15 {
            let start = Instant::now();
            let _ = std::hint::black_box(rsvelte_svelte_format::format(&text, &options));
            best = best.min(start.elapsed().as_nanos());
        }
        println!("{best}\t{}\t{path}", text.len());
    }
}
