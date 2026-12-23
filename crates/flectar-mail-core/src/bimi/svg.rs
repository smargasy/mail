//! Which logos are drawn. A mark certificate holds its logo in SVG Tiny
//! Portable/Secure, a profile without scripts, links, pictures or anything
//! else from outside the file (draft-svg-tiny-ps-abrotman). The authority
//! checked that, and it is checked again here before anything draws it. A
//! logo that needs what the app wouldn't draw, such as text in a font of its
//! own, isn't shown rather than shown wrong.

use quick_xml::{Reader, XmlVersion, events::BytesStart, events::Event};

/// The profile asks for 32 KB at most. Some certified logos are larger.
pub const MAX_BYTES: usize = 128 * 1024;
const MAX_ELEMENTS: usize = 2_000;
const MAX_DEPTH: usize = 32;
/// Copies of copies multiply, so a few are enough to fill any memory.
const MAX_COPIES: usize = 8;

const SVG: &[u8] = b"http://www.w3.org/2000/svg";

/// Whether the app draws `svg`.
pub(super) fn is_safe(svg: &str) -> bool {
    svg.len() <= MAX_BYTES && check(svg).is_some()
}

fn check(svg: &str) -> Option<()> {
    let mut reader = Reader::from_str(svg);
    // The names of the open elements.
    let mut open: Vec<Vec<u8>> = Vec::new();
    let (mut elements, mut copies, mut drawn) = (0, 0, false);
    loop {
        match reader.read_event().ok()? {
            event @ (Event::Start(_) | Event::Empty(_)) => {
                let (element, ends) = match event {
                    Event::Start(element) => (element, false),
                    Event::Empty(element) => (element, true),
                    _ => return None,
                };
                elements += 1;
                let name = element.name().as_ref().to_vec();
                if elements > MAX_ELEMENTS || open.len() >= MAX_DEPTH {
                    return None;
                }
                let root = open.is_empty();
                // What a program noted down about the file isn't drawn.
                if !open.iter().any(|name| name == b"metadata") {
                    if root {
                        // One root, in the profile's own namespace.
                        if drawn || name != b"svg" {
                            return None;
                        }
                        drawn = true;
                    } else if !is_allowed(&name) {
                        return None;
                    }
                    copies += usize::from(name == b"use");
                    if copies > MAX_COPIES || !are_safe(&element, root)? {
                        return None;
                    }
                }
                if !ends {
                    open.push(name);
                }
            }
            Event::End(element) => {
                // The reader checks that it ends what was open.
                open.pop().filter(|name| name == element.name().as_ref())?;
            }
            // Entities could stand for anything, and copy themselves.
            Event::DocType(_) => return None,
            Event::Eof => break,
            _ => {}
        }
    }
    (drawn && open.is_empty()).then_some(())
}

fn is_allowed(element: &[u8]) -> bool {
    matches!(
        element,
        b"circle"
            | b"defs"
            | b"desc"
            | b"ellipse"
            | b"g"
            | b"line"
            | b"linearGradient"
            | b"metadata"
            | b"path"
            | b"polygon"
            | b"polyline"
            | b"radialGradient"
            | b"rect"
            | b"stop"
            | b"title"
            | b"use"
    )
}

/// Whether the element's attributes name nothing outside the file, and the
/// root's say it is an SVG. `None` when they can't be read.
fn are_safe(element: &BytesStart<'_>, root: bool) -> Option<bool> {
    let mut is_svg = !root;
    for attribute in element.attributes() {
        let attribute = attribute.ok()?;
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .ok()?
            .into_owned();
        match attribute.key.as_ref() {
            b"xmlns" if value.as_bytes() != SVG => return Some(false),
            b"xmlns" => is_svg = true,
            b"href" | b"xlink:href" if !value.trim_start().starts_with('#') => return Some(false),
            _ => {}
        }
        let lower = value.to_ascii_lowercase();
        if lower
            .split("url(")
            .skip(1)
            .any(|target| !target.trim_start_matches([' ', '"', '\'']).starts_with('#'))
        {
            return Some(false);
        }
    }
    Some(is_svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logo(inside: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><svg version="1.2" baseProfile="tiny-ps" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><title>Example</title>{inside}</svg>"#
        )
    }

    #[test]
    fn a_plain_logo_is_drawn() {
        assert!(is_safe(&logo(
            r##"<defs><linearGradient id="a"><stop offset="0" stop-color="#fff"/></linearGradient></defs>
            <g fill="url(#a)"><rect width="10" height="10"/><path d="M0 0h5v5z"/></g>
            <metadata><x:note xmlns:x="urn:example">made by hand</x:note></metadata>"##
        )));
    }

    #[test]
    fn nothing_from_outside_the_file_and_nothing_that_runs_is_drawn() {
        for inside in [
            r#"<script>1</script>"#,
            r#"<image href="https://logo.example/a.png"/>"#,
            r#"<image href="data:image/png;base64,AAAA"/>"#,
            r#"<a href="https://logo.example"/>"#,
            r#"<foreignObject/>"#,
            r#"<style>path{fill:red}</style>"#,
            r#"<animate attributeName="x"/>"#,
            r#"<filter id="a"/>"#,
            r#"<text>Example</text>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#,
            r#"<use href="https://logo.example/a.svg#a"/>"#,
            r#"<use xlink:href="other.svg#a"/>"#,
            r#"<rect fill="url(https://logo.example/a.svg#a)"/>"#,
            r#"<rect style="fill:URL( 'a.svg#a')"/>"#,
        ] {
            assert!(!is_safe(&logo(inside)), "{inside}");
        }
    }

    #[test]
    fn a_logo_that_would_take_much_time_or_memory_is_not_drawn() {
        assert!(!is_safe(&logo(&"<path/>".repeat(MAX_ELEMENTS))));
        let deep = MAX_DEPTH;
        assert!(!is_safe(&logo(&format!(
            "{}{}",
            "<g>".repeat(deep),
            "</g>".repeat(deep)
        ))));
        assert!(is_safe(&logo(&r##"<use href="#a"/>"##.repeat(MAX_COPIES))));
        assert!(!is_safe(&logo(
            &r##"<use href="#a"/>"##.repeat(MAX_COPIES + 1)
        )));
        assert!(!is_safe(&logo(&" ".repeat(MAX_BYTES))));
    }

    #[test]
    fn only_a_whole_svg_is_drawn() {
        let good = logo("<rect/>");
        assert!(is_safe(&good));
        assert!(!is_safe(&good.replace(
            "<?xml version=\"1.0\"?>",
            "<!DOCTYPE svg [<!ENTITY a \"b\">]>"
        )));
        assert!(!is_safe(&good.replace("2000/svg", "2000/other")));
        assert!(!is_safe(&good.replace("</svg>", "")));
        assert!(!is_safe(&format!("{good}{good}")));
        assert!(!is_safe("<html/>"));
        assert!(!is_safe(""));
    }
}
