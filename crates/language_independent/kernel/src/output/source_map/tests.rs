use super::SourceMapWriter;

#[test]
fn a_segment_holds_the_steps_from_the_last_as_base64_vlq() {
    let mut writer = SourceMapWriter::new("a.svelte", 0);
    for column in [0, 1, 0, 16, 1016] {
        writer.segment((0, 0), (0, column));
    }
    writer.segment((2, 3), (1, 0));
    assert_eq!(
        writer.finish(),
        "{\"version\":3,\"sources\":[\"a.svelte\"],\"names\":[],\
         \"mappings\":\"AAAA,AAAC,AAAD,AAAgB,AAAw+B;;GACx/B\"}"
    );
}
