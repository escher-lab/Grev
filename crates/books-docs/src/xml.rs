//! A small tree of an XML document's elements by their local names, for readers that look
//! around a document rather than stream through it.
//!
//! The statement importer has one like it. This one reads files that come from outside the
//! book, so it refuses documents nested deeper or holding more elements than any invoice does.

use quick_xml::Reader;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesRef, BytesStart, Event};

/// The deepest nesting accepted. EN 16931 invoices go about twelve levels deep.
const DEEPEST: usize = 64;
/// The most elements accepted.
const MOST_ELEMENTS: usize = 200_000;

#[derive(Debug, Default)]
pub(crate) struct Element {
    /// The local name, without any namespace prefix.
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<Element>,
}

impl Element {
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|child| child.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// The element at the end of a path of child names.
    pub fn at(&self, path: &[&str]) -> Option<&Element> {
        let mut element = self;
        for name in path {
            element = element.child(name)?;
        }
        Some(element)
    }

    /// The text at the end of a path, without surrounding space, if there is any.
    pub fn text_at(&self, path: &[&str]) -> Option<String> {
        let text = self.at(path)?.text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The document's root element, or none if it is not well-formed XML in UTF-8 or goes beyond
/// the limits.
pub(crate) fn parse(bytes: &[u8]) -> Option<Element> {
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).ok()?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut open: Vec<Element> = vec![Element::default()];
    let mut count = 0;
    loop {
        match reader.read_event().ok()? {
            Event::Start(start) => {
                count += 1;
                if open.len() > DEEPEST || count > MOST_ELEMENTS {
                    return None;
                }
                open.push(element(&start));
            }
            Event::End(_) => {
                let done = open.pop()?;
                open.last_mut()?.children.push(done);
            }
            Event::Text(text) => {
                if let Some(element) = open.last_mut() {
                    element.text.push_str(&text.xml10_content());
                }
            }
            Event::CData(data) => {
                if let Some(element) = open.last_mut() {
                    element.text.push_str(&data.into_inner());
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(element) = open.last_mut() {
                    element.text.push(resolve(&reference)?);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut document = open.pop()?;
    if !open.is_empty() {
        return None;
    }
    // The document's own element, under the root of no name.
    (document.children.len() == 1).then(|| document.children.remove(0))
}

fn element(start: &BytesStart<'_>) -> Element {
    let attributes = start
        .attributes()
        .flatten()
        .filter_map(|attribute| {
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .ok()?
                .into_owned();
            Some((attribute.key.local_name().as_ref().to_owned(), value))
        })
        .collect();
    Element {
        name: start.local_name().as_ref().to_owned(),
        attributes,
        text: String::new(),
        children: Vec::new(),
    }
}

/// The character an entity or character reference stands for.
fn resolve(reference: &BytesRef<'_>) -> Option<char> {
    if reference.is_char_ref() {
        return reference.resolve_char_ref().ok().flatten();
    }
    match reference.xml10_content().as_ref() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_are_found_by_local_name_whatever_their_prefix() {
        let root = parse(
            br#"<?xml version="1.0"?><d:Document xmlns:d="urn:x"><d:A Ccy="EUR">1 &amp; 2</d:A><d:B/></d:Document>"#,
        )
        .unwrap();
        assert_eq!(root.name, "Document");
        assert_eq!(root.text_at(&["A"]).as_deref(), Some("1 & 2"));
        assert_eq!(root.child("A").unwrap().attribute("Ccy"), Some("EUR"));
        assert!(root.child("B").is_some());
    }

    #[test]
    fn broken_or_overgrown_documents_are_refused() {
        assert!(parse(b"<a><b>").is_none());
        assert!(parse(b"<a></b>").is_none());
        assert!(parse(b"\xff\xfe<a/>").is_none());
        let deep = format!("{}{}", "<a>".repeat(100), "</a>".repeat(100));
        assert!(parse(deep.as_bytes()).is_none());
    }
}
