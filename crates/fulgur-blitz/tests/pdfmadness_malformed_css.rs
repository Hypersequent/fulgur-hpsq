//! pdfmadness: malformed CSS must not stop the engine. In WebAssembly a panic is a trap, which
//! the caller sees as "unreachable" with nothing to say what was wrong.

use fulgur_blitz::Engine;

fn render(style: &str) -> usize {
    let html = format!(
        "<!doctype html><html><head><style>{style}</style></head><body><p>Hello</p></body></html>"
    );
    Engine::builder()
        .build()
        .render_html(&html)
        .expect("render")
        .len()
}

#[test]
fn a_stylesheet_that_starts_with_a_block_renders() {
    for style in [
        "{",
        "{}",
        "{ color: red }",
        "{ color: red } p { color: blue }",
        "p {",
        "}",
        "@",
        "@page",
        "@page {",
        "@media print {",
    ] {
        assert!(render(style) > 0, "{style:?}");
    }
}

#[test]
fn unfinished_rules_strings_and_comments_render() {
    for style in [
        "p { color: red",
        "p { content: \"abc",
        "p { content: 'abc",
        "/* never closed",
        "p { color: red } /*",
        "li::marker {",
        "li::marker { content: url(",
        "li::marker { content: url(\"a.png",
        "@page { @top-center {",
        "@page { @top-center { content: element(",
        "@page { @bottom-right { content: \"Page \" counter(page",
        ".h { position: running(",
        "@media print { @page { margin: 44px",
        "@layer a { @media print { p { break-after: avoid",
        "@font-face { font-family: X; src: url(",
        "p { break-inside: ; break-before }",
        "p { zoom: }",
        "@import",
        "@import url(",
        "\\",
        "p { content: \"\\",
    ] {
        assert!(render(style) > 0, "{style:?}");
    }
}
