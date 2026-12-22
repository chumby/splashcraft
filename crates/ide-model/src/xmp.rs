//! The document's XMP packet (`META-INF/metadata.xml`) as legacy 5.5 keeps it when saving (a first
//! save, Save As, a plain Save, a reopened document saved as another file;
//! and a reopened document saved in place):
//!
//! - **First save** of a document without one: a new packet. CreateDate is when the
//!   document was made (File ▸ New), MetadataDate and ModifyDate the save; InstanceID,
//!   DocumentID and OriginalDocumentID are one new ID; History has one `created` event
//!   (that ID, the creation time, the program).
//! - **Saving again in the same session** (Save, Save As) leaves it as it is.
//! - **A reopened document saved as another file**: a new InstanceID (legacy 5.5's next GUID)
//!   and a `created` event for it, dated with CreateDate; MetadataDate and ModifyDate the
//!   save. DocumentID and OriginalDocumentID stay.
//! - **A reopened document saved in place**: only MetadataDate and ModifyDate change.
//!
//! The packet's layout is legacy 5.5's: three-space indents, namespaces on their own lines, 2,048
//! bytes of padding (20 lines of 100 spaces, then 27) before `<?xpacket end="w"?>`.
//! Existing packets are edited in place, so their padding and anything else in them stay.
//! SplashCraft names itself as the creator tool and leaves out the `x:xmptk` toolkit tag.

/// Where the packet lives in the package.
pub const PATH: &str = "META-INF/metadata.xml";

/// The program named in new packets and history events.
pub const TOOL: &str = "SplashCraft";

/// How a save changes the packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Save {
    /// Saved before in this session: leave it.
    Again,
    /// A document opened from a file, saved back to it: new dates.
    InPlace,
    /// A document opened from a file, saved as another one: new dates and a new instance.
    AsAnother,
}

/// Legacy 5.5's next GUID after `hex` (32 hex digits): the first 32 bits plus 2²⁴ (it hands them
/// out in that order; 387 of 400 probe SWFs follow it).
pub fn next_guid(hex: &str) -> Option<String> {
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let head = u32::from_str_radix(&hex[..8], 16)
        .ok()?
        .wrapping_add(1 << 24);
    Some(format!("{head:08X}{}", hex[8..].to_ascii_uppercase()))
}

/// A new ID (32 upper-case hex digits) mixed from `seed` (the time, the document) and the
/// process's random hash keys.
pub fn fresh_guid(seed: &str) -> String {
    use std::hash::{BuildHasher, Hasher};
    let keys = std::collections::hash_map::RandomState::new();
    let mut out = String::with_capacity(32);
    for salt in [0u8, 1] {
        let mut h = keys.build_hasher();
        h.write(seed.as_bytes());
        h.write_u8(salt);
        out.push_str(&format!("{:016X}", h.finish()));
    }
    out
}

/// The text of the first `<name>…</name>` in `packet`.
pub fn field<'a>(packet: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let i = packet.find(&open)? + open.len();
    let j = packet[i..].find(&format!("</{name}>"))? + i;
    Some(&packet[i..j])
}

/// The packet's instance ID, without `xmp.iid:`.
pub fn instance_id(packet: &str) -> Option<&str> {
    field(packet, "xmpMM:InstanceID")?.strip_prefix("xmp.iid:")
}

fn set_field(packet: &mut String, name: &str, value: &str) -> bool {
    let open = format!("<{name}>");
    let Some(i) = packet.find(&open).map(|i| i + open.len()) else {
        return false;
    };
    let Some(j) = packet[i..].find(&format!("</{name}>")).map(|j| j + i) else {
        return false;
    };
    packet.replace_range(i..j, value);
    true
}

fn event(iid: &str, when: &str, tool: &str) -> String {
    format!(
        "               <rdf:li rdf:parseType=\"Resource\">\n\
         \x20                 <stEvt:action>created</stEvt:action>\n\
         \x20                 <stEvt:instanceID>xmp.iid:{iid}</stEvt:instanceID>\n\
         \x20                 <stEvt:when>{when}</stEvt:when>\n\
         \x20                 <stEvt:softwareAgent>{tool}</stEvt:softwareAgent>\n\
         \x20              </rdf:li>\n"
    )
}

/// Legacy 5.5's padding: 2,048 bytes, then the packet's end.
fn padding() -> String {
    let mut s = String::with_capacity(2100);
    for _ in 0..20 {
        s.push_str(&" ".repeat(100));
        s.push('\n');
    }
    s.push_str(&" ".repeat(27));
    s.push_str("\n<?xpacket end=\"w\"?>");
    s
}

/// A new document's packet: made at `created`, saved at `now`, its ID `id`.
pub fn new_packet(created: &str, now: &str, id: &str, tool: &str) -> String {
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
\x20  <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
\x20     <rdf:Description rdf:about=\"\"\n\
\x20           xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\">\n\
\x20        <xmp:CreatorTool>{tool}</xmp:CreatorTool>\n\
\x20        <xmp:CreateDate>{created}</xmp:CreateDate>\n\
\x20        <xmp:MetadataDate>{now}</xmp:MetadataDate>\n\
\x20        <xmp:ModifyDate>{now}</xmp:ModifyDate>\n\
\x20     </rdf:Description>\n\
\x20     <rdf:Description rdf:about=\"\"\n\
\x20           xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
\x20        <dc:format>application/vnd.adobe.fla</dc:format>\n\
\x20     </rdf:Description>\n\
\x20     <rdf:Description rdf:about=\"\"\n\
\x20           xmlns:xmpMM=\"http://ns.adobe.com/xap/1.0/mm/\"\n\
\x20           xmlns:stEvt=\"http://ns.adobe.com/xap/1.0/sType/ResourceEvent#\">\n\
\x20        <xmpMM:InstanceID>xmp.iid:{id}</xmpMM:InstanceID>\n\
\x20        <xmpMM:DocumentID>xmp.did:{id}</xmpMM:DocumentID>\n\
\x20        <xmpMM:OriginalDocumentID>xmp.did:{id}</xmpMM:OriginalDocumentID>\n\
\x20        <xmpMM:History>\n\
\x20           <rdf:Seq>\n\
{event}\
\x20           </rdf:Seq>\n\
\x20        </xmpMM:History>\n\
\x20     </rdf:Description>\n\
\x20  </rdf:RDF>\n\
</x:xmpmeta>\n{pad}",
        event = event(id, created, tool),
        pad = padding(),
    )
}

/// `packet` after a save of kind `save` at `now`; `None` when it can't be read as text
/// (then it is kept as it was).
pub fn saved(packet: &[u8], save: Save, now: &str, tool: &str) -> Option<Vec<u8>> {
    let mut p = String::from_utf8(packet.to_vec()).ok()?;
    if save == Save::Again {
        return Some(p.into_bytes());
    }
    set_field(&mut p, "xmp:MetadataDate", now);
    set_field(&mut p, "xmp:ModifyDate", now);
    if save == Save::AsAnother {
        let iid = instance_id(&p)
            .and_then(next_guid)
            .unwrap_or_else(|| fresh_guid(now));
        let when = field(&p, "xmp:CreateDate").unwrap_or(now).to_owned();
        if set_field(&mut p, "xmpMM:InstanceID", &format!("xmp.iid:{iid}")) {
            let ev = event(&iid, &when, tool);
            if let Some(i) = p.find("            </rdf:Seq>\n         </xmpMM:History>") {
                p.insert_str(i, &ev);
            } else if let Some(i) = p.find("</xmpMM:OriginalDocumentID>") {
                // No history yet: one after the IDs.
                let at = i + "</xmpMM:OriginalDocumentID>\n".len();
                if at <= p.len() {
                    p.insert_str(
                        at,
                        &format!(
                            "         <xmpMM:History>\n            <rdf:Seq>\n{ev}            \
                             </rdf:Seq>\n         </xmpMM:History>\n"
                        ),
                    );
                }
                if !p.contains("xmlns:stEvt=") {
                    p = p.replacen(
                        "xmlns:xmpMM=\"http://ns.adobe.com/xap/1.0/mm/\"",
                        "xmlns:xmpMM=\"http://ns.adobe.com/xap/1.0/mm/\"\n            \
                         xmlns:stEvt=\"http://ns.adobe.com/xap/1.0/sType/ResourceEvent#\"",
                        1,
                    );
                }
            }
        }
    }
    Some(p.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guids() {
        assert_eq!(
            next_guid("992C122B85246811871F80F89157DFB2").as_deref(),
            Some("9A2C122B85246811871F80F89157DFB2")
        );
        let a = fresh_guid("2026-11-17T10:00:00-08:00 a.fla");
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(a, fresh_guid("2026-11-17T10:00:00-08:00 b.fla"));
    }

    #[test]
    fn padding_is_legacys() {
        let p = new_packet("c", "n", "ID", TOOL);
        let tail = &p[p.find("</x:xmpmeta>").unwrap() + 12..];
        assert_eq!(tail.len(), 2068);
        assert!(tail.ends_with("\n<?xpacket end=\"w\"?>"));
    }
}
