//! A small tree of an XML document's elements by their local names, for readers that look
//! around a document rather than stream through it. Statements are small enough for that.

use quick_xml::Reader;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesRef, BytesStart, Event};

#[derive(Debug, Default)]
pub(super) struct Element {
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
    pub fn text_at(&self, path: &[&str]) -> Option<&str> {
        let text = self.at(path)?.text.trim();
        (!text.is_empty()).then_some(text)
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Every element of this name below this one, outermost first, in document order.
    pub fn find_all<'a>(&'a self, name: &str, found: &mut Vec<&'a Element>) {
        for child in &self.children {
            if child.name == name {
                found.push(child);
            } else {
                child.find_all(name, found);
            }
        }
    }
}

/// The document's elements under a root of no name, or why it cannot be read.
pub(super) fn parse(text: &str) -> Result<Element, String> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut open: Vec<Element> = vec![Element::default()];
    loop {
        let event = reader.read_event().map_err(|error| {
            format!(
                "the XML could not be read near byte {}: {error}",
                reader.buffer_position()
            )
        })?;
        match event {
            Event::Start(start) => open.push(element(&start)),
            Event::End(_) => {
                if open.len() > 1
                    && let Some(done) = open.pop()
                    && let Some(parent) = open.last_mut()
                {
                    parent.children.push(done);
                }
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
    if open.len() != 1 {
        return Err("the document ends part way through".to_owned());
    }
    Ok(open.pop().unwrap_or_default())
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
fn resolve(reference: &BytesRef<'_>) -> Result<char, String> {
    if reference.is_char_ref() {
        return reference.resolve_char_ref().ok().flatten().ok_or_else(|| {
            "the XML holds a character reference that stands for nothing".to_owned()
        });
    }
    match reference.xml10_content().as_ref() {
        "amp" => Ok('&'),
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "quot" => Ok('"'),
        "apos" => Ok('\''),
        other => Err(format!(
            "the XML refers to an entity `{other}` that it does not define"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_are_found_by_local_name_whatever_their_prefix() {
        let root = parse(
            r#"<?xml version="1.0"?><d:Document xmlns:d="urn:x"><d:A Ccy="EUR">1 &amp; 2</d:A><d:B/></d:Document>"#,
        )
        .unwrap();
        let document = root.child("Document").unwrap();
        assert_eq!(document.text_at(&["A"]), Some("1 & 2"));
        assert_eq!(document.child("A").unwrap().attribute("Ccy"), Some("EUR"));
        assert!(document.child("B").is_some());
    }

    #[test]
    fn a_document_cut_short_is_refused() {
        assert!(parse("<a><b>").is_err());
        assert!(parse("<a></b>").is_err());
    }
}
