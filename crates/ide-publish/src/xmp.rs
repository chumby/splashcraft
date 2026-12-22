//! The SWF's XMP metadata (Metadata tag, FileAttributes' HasMetadata), as legacy 5.5 makes it from
//! the document's own XMP packet (`META-INF/metadata.xml`). Surveyed over legacy 5.5 SWFs beside
//! their FLAs:
//!
//! - The packet's `rdf:RDF` alone (no `<?xpacket?>` or `x:xmpmeta`), written compactly: every
//!   tag followed by one space, text elements on one line (`<a>text</a> `), then a NUL.
//! - The document's `rdf:Description`s in their order. `dc:format` becomes
//!   `application/x-shockwave-flash` (a document without one gets a `dc` block of its own
//!   at the end). In `xmpMM`, `History` is dropped (with its `stEvt`
//!   namespace) and `stRef` declared. The SWF gets a new `InstanceID`, `DocumentID` is that
//!   same value as a `xmp.did`, `OriginalDocumentID` stays, and `DerivedFrom` names the
//!   document's instance, document and original document.
//! - The new ID is legacy 5.5's next GUID: the document's instance ID with its first 32 bits plus
//!   2²⁴. 387 of 400 SWFs follow that; the rest made other GUIDs in between. So a document
//!   published straight after saving gives legacy 5.5's bytes.
//! - CreateDate and the creator tool are the document's; MetadataDate and ModifyDate are the
//!   time of publishing (161 SWFs published after their document's save: 147 in the same
//!   second, 14 one second later, one 15 minutes later). Legacy 5.5 also renews the document's
//!   instance ID when it is reopened and changed, which SplashCraft doesn't track yet, so
//!   publishing a document changed since its save names the saved instance.

use ide_xfl::xml::{self, Element, Node};

const RDF: &str = "rdf:RDF";
const DESCRIPTION: &str = "rdf:Description";
const STREF: &str = "http://ns.adobe.com/xap/1.0/sType/ResourceRef#";

/// The SWF's metadata for document XMP `packet`, published at `now` (XMP's date form; `None`
/// keeps the document's dates); `None` when it has no `rdf:RDF` or no instance ID to derive
/// from.
pub fn swf_metadata(packet: &[u8], now: Option<&str>) -> Option<String> {
    let doc = xml::parse_document(packet).ok()?;
    let rdf = find(&doc.root, RDF)?;
    let mm = rdf
        .children_named(DESCRIPTION)
        .find_map(|d| d.child("xmpMM:InstanceID"))?;
    let doc_iid = mm.text().trim().to_owned();
    let hex = doc_iid.strip_prefix("xmp.iid:")?;
    let iid = next_guid(hex)?;
    let field = |name: &str| {
        rdf.children_named(DESCRIPTION)
            .find_map(|d| d.child(name))
            .map(|e| e.text().trim().to_owned())
    };
    let did = field("xmpMM:DocumentID").unwrap_or_default();
    let original = field("xmpMM:OriginalDocumentID").unwrap_or_else(|| did.clone());

    let mut out = String::new();
    open_tag(rdf, &mut out, |_| true, &[]);
    for d in rdf.children_named(DESCRIPTION) {
        let is_mm = d.children_named("xmpMM:InstanceID").next().is_some()
            || d.attrs.iter().any(|(k, _)| k == "xmlns:xmpMM");
        if is_mm {
            open_tag(
                d,
                &mut out,
                |k| k != "xmlns:stEvt",
                &[("xmlns:stRef", STREF)],
            );
        } else {
            open_tag(d, &mut out, |_| true, &[]);
        }
        for c in elements(d) {
            match c.name.as_str() {
                "dc:format" => {
                    out.push_str("<dc:format>application/x-shockwave-flash</dc:format> ")
                }
                "xmp:MetadataDate" | "xmp:ModifyDate" if now.is_some() => {
                    text_el(&c.name, now.unwrap_or_default(), &mut out);
                }
                "xmpMM:History" | "xmpMM:DerivedFrom" => {}
                "xmpMM:InstanceID" => {
                    text_el("xmpMM:InstanceID", &format!("xmp.iid:{iid}"), &mut out)
                }
                "xmpMM:DocumentID" => {
                    text_el("xmpMM:DocumentID", &format!("xmp.did:{iid}"), &mut out)
                }
                _ => compact(c, &mut out),
            }
        }
        if is_mm {
            out.push_str("<xmpMM:DerivedFrom rdf:parseType=\"Resource\"> ");
            text_el("stRef:instanceID", &doc_iid, &mut out);
            text_el("stRef:documentID", &did, &mut out);
            text_el("stRef:originalDocumentID", &original, &mut out);
            out.push_str("</xmpMM:DerivedFrom> ");
        }
        out.push_str("</rdf:Description> ");
    }
    // A document without a format gets one, in a block of its own at the end.
    if !rdf
        .children_named(DESCRIPTION)
        .any(|d| d.child("dc:format").is_some())
    {
        out.push_str(
            "<rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"> \
             <dc:format>application/x-shockwave-flash</dc:format> </rdf:Description> ",
        );
    }
    out.push_str("</rdf:RDF> ");
    Some(out)
}

pub use ide_model::xmp::next_guid;

fn find<'a>(e: &'a Element, name: &str) -> Option<&'a Element> {
    if e.name == name {
        return Some(e);
    }
    elements(e).find_map(|c| find(c, name))
}

fn elements(e: &Element) -> impl Iterator<Item = &Element> {
    e.children.iter().filter_map(|n| match n {
        Node::Element(c) => Some(c),
        _ => None,
    })
}

fn open_tag(e: &Element, out: &mut String, keep: impl Fn(&str) -> bool, extra: &[(&str, &str)]) {
    out.push('<');
    out.push_str(&e.name);
    let attrs = e.attrs.iter().map(|(k, v)| (k.as_str(), v.as_str()));
    for (k, v) in attrs.filter(|(k, _)| keep(k)).chain(extra.iter().copied()) {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        xml::escape_attr(v, out);
        out.push('"');
    }
    out.push_str("> ");
}

fn text_el(name: &str, text: &str, out: &mut String) {
    out.push('<');
    out.push_str(name);
    out.push('>');
    xml::escape_text(text, out);
    out.push_str("</");
    out.push_str(name);
    out.push_str("> ");
}

/// An element as legacy 5.5 writes it into the SWF: text on one line, nested elements each followed
/// by a space.
fn compact(e: &Element, out: &mut String) {
    if elements(e).next().is_none() {
        out.push('<');
        out.push_str(&e.name);
        for (k, v) in &e.attrs {
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            xml::escape_attr(v, out);
            out.push('"');
        }
        out.push('>');
        xml::escape_text(e.text().trim(), out);
        out.push_str("</");
        out.push_str(&e.name);
        out.push_str("> ");
        return;
    }
    open_tag(e, out, |_| true, &[]);
    for c in elements(e) {
        compact(c, out);
    }
    out.push_str("</");
    out.push_str(&e.name);
    out.push_str("> ");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_guid_adds_to_the_first_byte() {
        assert_eq!(
            next_guid("D593DC2FBF206811871F80F89157DFB2").as_deref(),
            Some("D693DC2FBF206811871F80F89157DFB2")
        );
        assert_eq!(
            next_guid("FF93DC2FBF206811871F80F89157DFB2").as_deref(),
            Some("0093DC2FBF206811871F80F89157DFB2")
        );
        assert_eq!(next_guid("xyz"), None);
    }
}
