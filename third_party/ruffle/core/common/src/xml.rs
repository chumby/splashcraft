use quick_xml::escape::EscapeError as XmlEscapeError;
use quick_xml::events::Event;
use regress::Regex;
use std::borrow::Cow;
use std::str::Utf8Error;
use std::sync::LazyLock;

// Matches XML entities like &amp; or &#39; or &#x1F600;
// We exclude both ';' and '&' from the middle to avoid matching across multiple
// ampersands - e.g. in "& &thing;" we want to match only "&thing;", not "& &thing;"
static AVM1_ENTITY_REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&[^;&]*;").unwrap());

// AVM2's E4X parser does not decode entities preceded by a bare '&',
// e.g. "&&amp;" is preserved as-is rather than decoded to "&&".
// We achieve this by only excluding ';' from the middle, so "&&amp;" is
// matched as a single entity, which fails to decode and is preserved.
static AVM2_ENTITY_REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&[^;]*;").unwrap());

/// AVM1 XML unescaping. Decodes entities individually, even when
/// preceded by a bare '&' (e.g. "&&amp;" becomes "&&").
pub fn avm1_unescape(input: &[u8]) -> Result<String, Utf8Error> {
    custom_unescape(input, &AVM1_ENTITY_REGEX)
}

/// AVM2 E4X XML unescaping. Does not decode entities preceded by a
/// bare '&' (e.g. "&&amp;" is preserved as "&&amp;").
pub fn avm2_unescape(input: &[u8]) -> Result<String, Utf8Error> {
    custom_unescape(input, &AVM2_ENTITY_REGEX)
}

/// Handles flash-specific XML unescaping behavior.
/// We accept all XML entities, and also accept standalone '&' without
/// a corresponding ';'
fn custom_unescape(input: &[u8], entity_regex: &Regex) -> Result<String, Utf8Error> {
    let input = std::str::from_utf8(input)?;

    let mut result = String::new();
    let mut last_end = 0;

    // Find all entities, and try to unescape them.
    // Our regular expression will skip over '&' without a matching ';',
    // which will preserve them as-is in the output
    for cap in entity_regex.find_iter(input) {
        let start = cap.start();
        let end = cap.end();

        result.push_str(&input[last_end..start]);

        let entity = &input[start..end];
        // Unfortunately, we need to call this on each entity individually,
        // since it bails out if *any* entities in the string lack a terminating ';'
        match quick_xml::escape::unescape(entity) {
            Ok(decoded) => result.push_str(&decoded),
            // Unknown or malformed entities are preserved as-is.
            // The AVM2 regex can match strings like "&&amp;" which contain
            // multiple '&' characters, causing unescape to report UnterminatedEntity
            // for the first '&' before it reaches the ';'.
            Err(
                XmlEscapeError::InvalidCharRef(_)
                | XmlEscapeError::UnrecognizedEntity(_, _)
                | XmlEscapeError::UnterminatedEntity(_)
                | XmlEscapeError::TooManyNestedEntities,
            ) => result.push_str(entity),
        }

        last_end = end;
    }

    result.push_str(&input[last_end..]);

    Ok(result)
}

/// SplashCraft: what [`TextRuns::next`] reads.
#[derive(Debug)]
pub enum XmlPiece<'i> {
    /// All the text up to the next markup as it is written, entities and all.
    Text(Cow<'i, [u8]>),
    /// Anything else; never `Event::Text` or `Event::GeneralRef`.
    Event(Event<'i>),
}

/// SplashCraft: puts the text between two tags together. `quick-xml` gives it in pieces, each
/// entity as one of its own, but Flash's rules for entities are about the whole run.
///
/// The reader needs `allow_dangling_amp`, as a `&` that begins no entity is just text.
#[derive(Debug, Default)]
pub struct TextRuns<'i> {
    /// What came after the last text.
    pending: Option<quick_xml::Result<Event<'i>>>,
}

impl<'i> TextRuns<'i> {
    /// The next piece; `read` is the reader's `read_event`.
    pub fn next(
        &mut self,
        mut read: impl FnMut() -> quick_xml::Result<Event<'i>>,
    ) -> quick_xml::Result<XmlPiece<'i>> {
        let mut text: Option<Cow<'i, [u8]>> = None;
        loop {
            match self.pending.take().unwrap_or_else(&mut read) {
                Ok(Event::Text(t)) => match &mut text {
                    Some(text) => text.to_mut().extend_from_slice(&t),
                    None => text = Some(t.into_inner()),
                },
                Ok(Event::GeneralRef(r)) => {
                    let text = text.get_or_insert_default().to_mut();
                    text.push(b'&');
                    text.extend_from_slice(&r);
                    text.push(b';');
                }
                other => {
                    let Some(text) = text else {
                        return other.map(XmlPiece::Event);
                    };
                    self.pending = Some(other);
                    return Ok(XmlPiece::Text(text));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TextRuns, XmlPiece};
    use quick_xml::{Reader, events::Event};

    #[test]
    fn text_comes_in_one_piece() {
        let mut reader = Reader::from_str("a &amp; b&#39;<c/>&& &x<d>&lt;</d>&");
        reader.config_mut().allow_dangling_amp = true;
        let mut runs = TextRuns::default();
        let mut got = Vec::new();
        loop {
            match runs.next(|| reader.read_event()).unwrap() {
                XmlPiece::Text(t) => got.push(String::from_utf8(t.into_owned()).unwrap()),
                XmlPiece::Event(Event::Eof) => break,
                XmlPiece::Event(_) => got.push("|".into()),
            }
        }
        assert_eq!(got, ["a &amp; b&#39;", "|", "&& &x", "|", "&lt;", "|", "&"]);
    }
}
