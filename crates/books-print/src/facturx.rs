//! Factur-X's finishing step. Typst sets the PDF/A-3b and attaches the invoice's data as
//! `factur-x.xml`; Factur-X also asks the file's XMP metadata to say so, through properties
//! of its own that an extension schema declares, and Typst's metadata cannot carry those.
//!
//! So the file is finished here: its metadata is written again with Factur-X's schema and
//! properties added to what Typst wrote, and appended to the file as an incremental update
//! that gives the metadata's object a new version. Nothing Typst wrote is changed, the new
//! metadata is uncompressed, as PDF/A asks, and the file's identifiers stay as they were. The
//! same file finished twice gives the same bytes.

use books_app::PrintFailure;

/// Factur-X's namespace for its properties.
const NAMESPACE: &str = "urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#";

/// The declaration of Factur-X's four properties, as a PDF/A extension schema.
const SCHEMA: &str = concat!(
    "<rdf:li rdf:parseType=\"Resource\">",
    "<pdfaSchema:schema>Factur-X PDFA Extension Schema</pdfaSchema:schema>",
    "<pdfaSchema:namespaceURI>urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#",
    "</pdfaSchema:namespaceURI>",
    "<pdfaSchema:prefix>fx</pdfaSchema:prefix>",
    "<pdfaSchema:property><rdf:Seq>",
    "<rdf:li rdf:parseType=\"Resource\">",
    "<pdfaProperty:name>DocumentFileName</pdfaProperty:name>",
    "<pdfaProperty:valueType>Text</pdfaProperty:valueType>",
    "<pdfaProperty:category>external</pdfaProperty:category>",
    "<pdfaProperty:description>The name of the attached file that holds the invoice as data",
    "</pdfaProperty:description>",
    "</rdf:li>",
    "<rdf:li rdf:parseType=\"Resource\">",
    "<pdfaProperty:name>DocumentType</pdfaProperty:name>",
    "<pdfaProperty:valueType>Text</pdfaProperty:valueType>",
    "<pdfaProperty:category>external</pdfaProperty:category>",
    "<pdfaProperty:description>What kind of document the data is, in capitals",
    "</pdfaProperty:description>",
    "</rdf:li>",
    "<rdf:li rdf:parseType=\"Resource\">",
    "<pdfaProperty:name>Version</pdfaProperty:name>",
    "<pdfaProperty:valueType>Text</pdfaProperty:valueType>",
    "<pdfaProperty:category>external</pdfaProperty:category>",
    "<pdfaProperty:description>The version of Factur-X the data follows",
    "</pdfaProperty:description>",
    "</rdf:li>",
    "<rdf:li rdf:parseType=\"Resource\">",
    "<pdfaProperty:name>ConformanceLevel</pdfaProperty:name>",
    "<pdfaProperty:valueType>Text</pdfaProperty:valueType>",
    "<pdfaProperty:category>external</pdfaProperty:category>",
    "<pdfaProperty:description>The level of Factur-X the data meets</pdfaProperty:description>",
    "</rdf:li>",
    "</rdf:Seq></pdfaSchema:property>",
    "</rdf:li>",
);

/// Where Typst's metadata lists the extension schemas it declares.
const SCHEMAS_END: &str = "</rdf:Bag></pdfaExtension:schemas>";

/// The name the data is attached under.
pub(crate) const FILE_NAME: &str = "factur-x.xml";

/// The PDF/A-3b `pdf`, with `factur-x.xml` attached, finished as a Factur-X at the EN 16931
/// level.
pub(crate) fn finish(pdf: &[u8]) -> Result<Vec<u8>, PrintFailure> {
    let broken = |what: &str| PrintFailure::new(format!("the PDF could not be finished: {what}"));

    // Where the last cross-reference table is, and the trailer after it.
    let startxref = rfind(pdf, b"startxref").ok_or_else(|| broken("no startxref"))?;
    let previous: usize = number_after(&pdf[startxref + b"startxref".len()..])
        .ok_or_else(|| broken("no cross-reference offset"))?;
    let trailer_at = rfind(&pdf[..startxref], b"trailer").ok_or_else(|| broken("no trailer"))?;
    let trailer = &pdf[trailer_at + b"trailer".len()..startxref];
    let open = find(trailer, b"<<").ok_or_else(|| broken("no trailer dictionary"))?;
    let close = rfind(trailer, b">>").ok_or_else(|| broken("no trailer dictionary"))?;
    let entries = std::str::from_utf8(&trailer[open + 2..close])
        .map_err(|_| broken("a trailer that is not text"))?;
    if entries.contains("/Prev") || entries.contains("/Encrypt") {
        return Err(broken("the file was already updated, or is encrypted"));
    }

    // The catalog, and the metadata it names.
    let root = reference_after(entries, "/Root").ok_or_else(|| broken("no catalog"))?;
    let catalog = object(pdf, previous, root).ok_or_else(|| broken("the catalog is missing"))?;
    let catalog = std::str::from_utf8(catalog).map_err(|_| broken("a catalog that is not text"))?;
    let metadata = reference_after(catalog, "/Metadata")
        .ok_or_else(|| broken("the catalog names no metadata"))?;
    let stream =
        object(pdf, previous, metadata).ok_or_else(|| broken("the metadata is missing"))?;
    let xmp = stream_data(stream).ok_or_else(|| broken("the metadata's stream"))?;
    let xmp = std::str::from_utf8(xmp).map_err(|_| broken("metadata that is not UTF-8"))?;
    let xmp = with_factur_x(xmp).ok_or_else(|| broken("metadata of a shape not expected"))?;

    // The update: the metadata's new version, its place, and a trailer pointing back.
    let mut file = pdf.to_vec();
    if !file.ends_with(b"\n") {
        file.push(b'\n');
    }
    let at = file.len();
    file.extend_from_slice(
        format!(
            "{metadata} 0 obj\n<</Length {}/Type/Metadata/Subtype/XML>>\nstream\n",
            xmp.len()
        )
        .as_bytes(),
    );
    file.extend_from_slice(xmp.as_bytes());
    file.extend_from_slice(b"\nendstream\nendobj\n");
    let xref = file.len();
    file.extend_from_slice(
        format!(
            "xref\n{metadata} 1\n{at:010} 00000 n\r\ntrailer\n<<{entries}/Prev {previous}>>\nstartxref\n{xref}\n%%EOF\n"
        )
        .as_bytes(),
    );
    Ok(file)
}

/// Typst's metadata with Factur-X's schema added to the schemas it declares, and Factur-X's
/// properties after its own: none if it is not shaped as expected.
fn with_factur_x(xmp: &str) -> Option<String> {
    let properties = format!(
        "<rdf:Description rdf:about=\"\" xmlns:fx=\"{NAMESPACE}\">\
         <fx:DocumentType>INVOICE</fx:DocumentType>\
         <fx:DocumentFileName>{FILE_NAME}</fx:DocumentFileName>\
         <fx:Version>1.0</fx:Version>\
         <fx:ConformanceLevel>EN 16931</fx:ConformanceLevel>\
         </rdf:Description>"
    );
    let rdf_end = xmp.rfind("</rdf:RDF>")?;
    let mut finished = String::with_capacity(xmp.len() + SCHEMA.len() + properties.len() + 512);
    match xmp[..rdf_end].rfind(SCHEMAS_END) {
        // Typst declares schemas already: Factur-X's joins them.
        Some(schemas) => {
            finished.push_str(&xmp[..schemas]);
            finished.push_str(SCHEMA);
            finished.push_str(&xmp[schemas..rdf_end]);
        }
        // It declares none: a description of its own declares Factur-X's.
        None => {
            finished.push_str(&xmp[..rdf_end]);
            finished.push_str(
                "<rdf:Description rdf:about=\"\" \
                 xmlns:pdfaExtension=\"http://www.aiim.org/pdfa/ns/extension/\" \
                 xmlns:pdfaSchema=\"http://www.aiim.org/pdfa/ns/schema#\" \
                 xmlns:pdfaProperty=\"http://www.aiim.org/pdfa/ns/property#\">\
                 <pdfaExtension:schemas><rdf:Bag>",
            );
            finished.push_str(SCHEMA);
            finished.push_str(SCHEMAS_END);
            finished.push_str("</rdf:Description>");
        }
    }
    finished.push_str(&properties);
    finished.push_str(&xmp[rdf_end..]);
    Some(finished)
}

/// The body of object `number`, from just after `obj` to just before `endobj`, found where
/// the cross-reference table at `xref` says it is.
fn object(pdf: &[u8], xref: usize, number: u32) -> Option<&[u8]> {
    let at = offset_of(pdf, xref, number)?;
    let head = format!("{number} 0 obj");
    if !pdf.get(at..)?.starts_with(head.as_bytes()) {
        return None;
    }
    let start = at + head.len();
    let end = find(&pdf[start..], b"endobj")? + start;
    Some(&pdf[start..end])
}

/// Where object `number` is, as a classic cross-reference table at `xref` says: subsections
/// of a first number and a count, each entry twenty bytes.
fn offset_of(pdf: &[u8], xref: usize, number: u32) -> Option<usize> {
    let table = pdf.get(xref..)?;
    let mut at = b"xref".len();
    if !table.starts_with(b"xref") {
        return None;
    }
    loop {
        while table.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        if table.get(at..)?.starts_with(b"trailer") {
            return None;
        }
        let line_end = at + find(&table[at..], b"\n")?;
        let header = std::str::from_utf8(&table[at..line_end]).ok()?;
        let mut parts = header.split_whitespace();
        let first: u32 = parts.next()?.parse().ok()?;
        let count: u32 = parts.next()?.parse().ok()?;
        at = line_end + 1;
        if (first..first.checked_add(count)?).contains(&number) {
            let entry = at + 20 * usize::try_from(number - first).ok()?;
            let entry = table.get(entry..entry + 18)?;
            if entry[17] != b'n' {
                return None;
            }
            return std::str::from_utf8(&entry[..10]).ok()?.parse().ok();
        }
        at += 20 * usize::try_from(count).ok()?;
    }
}

/// A stream object's data, by its length.
fn stream_data(body: &[u8]) -> Option<&[u8]> {
    let dictionary_end = find(body, b"stream")?;
    let dictionary = std::str::from_utf8(&body[..dictionary_end]).ok()?;
    let length_at = dictionary.find("/Length")? + "/Length".len();
    let length: usize = number_after(&dictionary.as_bytes()[length_at..])?;
    let mut start = dictionary_end + b"stream".len();
    if body.get(start) == Some(&b'\r') {
        start += 1;
    }
    if body.get(start) != Some(&b'\n') {
        return None;
    }
    start += 1;
    body.get(start..start + length)
}

/// The object number of a reference such as `/Root 92 0 R` after `key`.
fn reference_after(text: &str, key: &str) -> Option<u32> {
    let at = text.find(key)? + key.len();
    let rest = text[at..].trim_start();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let after = rest[digits.len()..].trim_start();
    after
        .starts_with("0 R")
        .then(|| digits.parse().ok())
        .flatten()
}

/// The whole number at the start of `bytes`, after any white space.
fn number_after<T: std::str::FromStr>(bytes: &[u8]) -> Option<T> {
    let text = std::str::from_utf8(bytes.get(..bytes.len().min(32))?).ok()?;
    let digits: String = text
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small made-up PDF of the shape Typst writes: a catalog naming its metadata, and a
    /// trailer with the file's identifiers.
    fn made_up() -> Vec<u8> {
        let xmp = "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\
            <x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
            <rdf:Description rdf:about=\"\"><pdfaid:part>3</pdfaid:part></rdf:Description>\
            </rdf:RDF></x:xmpmeta><?xpacket end=\"r\"?>";
        let mut pdf = b"%PDF-1.7\n%\x80\x80\x80\x80\n\n".to_vec();
        let one = pdf.len();
        pdf.extend_from_slice(
            format!(
                "1 0 obj\n<</Length {}/Type/Metadata/Subtype/XML>>\nstream\n{xmp}\nendstream\nendobj\n\n",
                xmp.len()
            )
            .as_bytes(),
        );
        let two = pdf.len();
        pdf.extend_from_slice(b"2 0 obj\n<</Type/Catalog/Metadata 1 0 R>>\nendobj\n\n");
        let xref = pdf.len();
        pdf.extend_from_slice(
            format!(
                "xref\n0 3\n0000000000 65535 f\r\n{one:010} 00000 n\r\n{two:010} 00000 n\r\ntrailer\n<</Size 3/Root 2 0 R/ID[(a)(b)]>>\nstartxref\n{xref}\n%%EOF"
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn the_metadata_gains_factur_x_in_an_update_that_points_back() {
        let pdf = made_up();
        let finished = finish(&pdf).unwrap();
        assert!(
            finished.starts_with(&pdf),
            "what Typst wrote is kept as it was"
        );
        let update = std::str::from_utf8(&finished[pdf.len()..]).unwrap();
        assert!(update.contains("<fx:ConformanceLevel>EN 16931</fx:ConformanceLevel>"));
        assert!(update.contains("<pdfaSchema:prefix>fx</pdfaSchema:prefix>"));
        assert!(update.contains("<pdfaid:part>3</pdfaid:part>"));
        let old_xref = rfind(&pdf, b"\nxref\n").unwrap() + 1;
        assert!(update.contains(&format!("/Root 2 0 R/ID[(a)(b)]/Prev {old_xref}>>")));

        // The new table points at the new object, and startxref at the new table.
        let startxref = rfind(&finished, b"startxref\n").unwrap() + b"startxref\n".len();
        let xref: usize = number_after(&finished[startxref..]).unwrap();
        assert!(finished[xref..].starts_with(b"xref\n1 1\n"));
        let entry = &finished[xref + b"xref\n1 1\n".len()..];
        let at: usize = number_after(&entry[..10]).unwrap();
        assert!(finished[at..].starts_with(b"1 0 obj\n"));
        assert_eq!(&entry[10..20], b" 00000 n\r\n");
        assert!(finished.ends_with(b"%%EOF\n"));

        // The new metadata is exactly as long as its object says.
        let body = object(&finished, xref, 1).unwrap();
        let data = stream_data(body).unwrap();
        assert!(
            std::str::from_utf8(data)
                .unwrap()
                .ends_with("<?xpacket end=\"r\"?>")
        );
        assert_eq!(finish(&pdf).unwrap(), finished, "the same file twice");
    }

    #[test]
    fn a_file_finished_already_is_refused() {
        let finished = finish(&made_up()).unwrap();
        assert!(finish(&finished).is_err());
        assert!(finish(b"not a pdf").is_err());
    }
}
