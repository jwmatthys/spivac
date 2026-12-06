pub fn documented_examples(document: &str) -> (String, String) {
    // The documented JSONL checksum is defined over LF bytes, even on CRLF checkouts.
    let document = document.replace("\r\n", "\n");
    let mut blocks = document.split("```json\n").skip(1);
    let chunk = blocks
        .next()
        .expect("chunk example")
        .split("```")
        .next()
        .expect("chunk end");
    let manifest = blocks
        .next()
        .expect("manifest example")
        .split("```")
        .next()
        .expect("manifest end");
    (chunk.to_owned(), manifest.to_owned())
}
