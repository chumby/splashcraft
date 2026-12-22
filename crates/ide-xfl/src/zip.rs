//! A tolerant ZIP reader. Legacy 5.5 writes some archives whose central directory has a wrong
//! stated size or offset (PLAN §2), so the reader trusts entries over totals and falls back to
//! scanning local headers.

use crate::packed::{self, Packed};
use crate::{Error, Shared};

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub data: Vec<u8>,
    /// Its checksum and deflated bytes as the archive has them, if it is whole and they are
    /// smaller.
    pub packed: Option<(u32, Vec<u8>)>,
}

#[derive(Debug, Default)]
pub struct Archive {
    pub entries: Vec<Entry>,
    /// Every entry name in archive order, directories (`LIBRARY/`) included.
    pub order: Vec<String>,
    pub warnings: Vec<String>,
    /// An entry was left out, or isn't what its checksum says.
    pub damaged: bool,
}

impl Archive {
    /// `name`'s `data`, or what was wrong with it; `crc` its stated checksum, `raw` the bytes
    /// it was deflated to.
    fn add(&mut self, name: String, data: Result<Vec<u8>, String>, crc: u32, raw: Option<&[u8]>) {
        match data {
            Ok(data) => {
                let whole = crc32(&data) == crc;
                let packed = raw
                    .filter(|r| whole && r.len() < data.len() && !name.ends_with(".xml"))
                    .map(|r| (crc, r.to_vec()));
                if !whole {
                    self.damaged = true;
                    self.warnings
                        .push(format!("{name}: damaged, what is left of it is kept"));
                }
                self.entries.push(Entry { name, data, packed });
            }
            Err(e) => {
                self.damaged = true;
                self.warnings.push(format!("{name}: {e}"));
            }
        }
    }
}

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const EOCD: u32 = 0x0605_4b50;

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub fn read(bytes: &[u8]) -> Result<Archive, Error> {
    if !crate::is_zip(bytes) {
        return Err(Error::NotZip);
    }
    match read_central(bytes) {
        Ok(a) if !a.entries.is_empty() => Ok(a),
        Ok(_) | Err(_) => {
            let mut a = read_local_scan(bytes)?;
            a.warnings
                .insert(0, "the end of the file, with its list of contents".into());
            a.damaged = true;
            Ok(a)
        }
    }
}

fn find_eocd(b: &[u8]) -> Option<usize> {
    let min = b.len().saturating_sub(22 + 0xffff);
    (min..=b.len().saturating_sub(22))
        .rev()
        .find(|&i| u32_at(b, i) == Some(EOCD))
}

fn decode_name(raw: &[u8], utf8: bool) -> String {
    if utf8 {
        String::from_utf8_lossy(raw).into_owned()
    } else {
        // CP437 for non-UTF-8 names; ASCII is the common case.
        raw.iter()
            .map(|&c| if c < 0x80 { c as char } else { cp437(c) })
            .collect()
    }
}

fn cp437(c: u8) -> char {
    const HI: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";
    HI.chars().nth(usize::from(c - 0x80)).unwrap_or('?')
}

fn read_central(b: &[u8]) -> Result<Archive, Error> {
    let eocd = find_eocd(b).ok_or_else(|| Error::Zip("no end of central directory".into()))?;
    let count = u16_at(b, eocd + 10).unwrap_or(0) as usize;
    let cd_size = u32_at(b, eocd + 12).unwrap_or(0) as usize;
    let cd_off = u32_at(b, eocd + 16).unwrap_or(0) as usize;
    let mut archive = Archive::default();
    let mut p = cd_off;
    if u32_at(b, p) != Some(CENTRAL) {
        // Stated offset is wrong: try "EOCD minus stated size".
        p = eocd
            .checked_sub(cd_size)
            .filter(|&q| u32_at(b, q) == Some(CENTRAL))
            .ok_or_else(|| {
                Error::Zip(format!("central directory not at stated offset {cd_off}"))
            })?;
        archive.warnings.push(format!(
            "central directory offset {cd_off} wrong; found at {p}"
        ));
    }
    let mut seen = 0;
    while u32_at(b, p) == Some(CENTRAL) {
        let flags = u16_at(b, p + 8).unwrap_or(0);
        let method = u16_at(b, p + 10).unwrap_or(0);
        let csize = u32_at(b, p + 20).unwrap_or(0) as usize;
        let usize_ = u32_at(b, p + 24).unwrap_or(0) as usize;
        let nlen = u16_at(b, p + 28).unwrap_or(0) as usize;
        let xlen = u16_at(b, p + 30).unwrap_or(0) as usize;
        let clen = u16_at(b, p + 32).unwrap_or(0) as usize;
        let local = u32_at(b, p + 42).unwrap_or(0) as usize;
        let name = decode_name(
            b.get(p + 46..p + 46 + nlen).unwrap_or(&[]),
            flags & 0x800 != 0,
        );
        let p_crc = p + 16;
        p += 46 + nlen + xlen + clen;
        seen += 1;
        archive.order.push(name.clone());
        if name.ends_with('/') {
            continue;
        }
        if u32_at(b, local) != Some(LOCAL) {
            archive.add(name, Err("not where the file says".into()), 0, None);
            continue;
        }
        let lnlen = u16_at(b, local + 26).unwrap_or(0) as usize;
        let lxlen = u16_at(b, local + 28).unwrap_or(0) as usize;
        let start = local + 30 + lnlen + lxlen;
        let raw = b.get(start..start + csize);
        let data = match raw {
            Some(raw) => decompress(method, raw, usize_),
            None => Err("truncated".into()),
        };
        let crc = u32_at(b, p_crc).unwrap_or(0);
        archive.add(name, data, crc, raw.filter(|_| method == 8));
    }
    if seen != count {
        archive.warnings.push(format!(
            "central directory lists {count} entries, found {seen}"
        ));
    }
    Ok(archive)
}

/// Where the next local header is, from `at` on.
fn next_local(b: &[u8], at: usize) -> Option<usize> {
    let sig = LOCAL.to_le_bytes();
    let rest = b.get(at..)?;
    rest.windows(4).position(|w| w == sig).map(|i| at + i)
}

/// Reads entry after entry from the start, for a file whose list of contents is gone or
/// wrong. After a damaged entry it goes on at the next header found.
fn read_local_scan(b: &[u8]) -> Result<Archive, Error> {
    let mut archive = Archive::default();
    let mut p = 0;
    loop {
        match u32_at(b, p) {
            Some(LOCAL) => {}
            Some(CENTRAL | EOCD) | None => break,
            Some(_) => match next_local(b, p) {
                Some(q) => p = q,
                None => break,
            },
        }
        let flags = u16_at(b, p + 6).unwrap_or(0);
        let method = u16_at(b, p + 8).unwrap_or(0);
        let mut crc = u32_at(b, p + 14).unwrap_or(0);
        let csize = u32_at(b, p + 18).unwrap_or(0) as usize;
        let usize_ = u32_at(b, p + 22).unwrap_or(0) as usize;
        let nlen = u16_at(b, p + 26).unwrap_or(0) as usize;
        let xlen = u16_at(b, p + 28).unwrap_or(0) as usize;
        let start = p + 30 + nlen + xlen;
        let Some(raw_name) = b.get(p + 30..p + 30 + nlen) else {
            // Cut off within the header.
            archive.damaged = true;
            break;
        };
        let name = decode_name(raw_name, flags & 0x800 != 0);
        let data = if flags & 0x8 != 0 && method == 8 {
            // Sizes follow in a data descriptor: inflate to find where the stream ends.
            match inflate_stream(b.get(start..).unwrap_or(&[])) {
                Ok((out, used)) => {
                    p = start + used;
                    if u32_at(b, p) == Some(0x0807_4b50) {
                        p += 4;
                    }
                    crc = u32_at(b, p).unwrap_or(0);
                    p += 12;
                    Ok(out)
                }
                Err(e) => {
                    p = next_local(b, start).unwrap_or(b.len());
                    Err(e)
                }
            }
        } else {
            match b.get(start..start + csize) {
                Some(raw) => {
                    p = start + csize;
                    decompress(method, raw, usize_)
                }
                None => {
                    p = next_local(b, start).unwrap_or(b.len());
                    Err("truncated".into())
                }
            }
        };
        archive.order.push(name.clone());
        if !name.ends_with('/') {
            archive.add(name, data, crc, None);
        }
    }
    if archive.entries.is_empty() {
        return Err(Error::Zip("no entries".into()));
    }
    Ok(archive)
}

fn decompress(method: u16, raw: &[u8], size_hint: usize) -> Result<Vec<u8>, String> {
    match method {
        0 => Ok(raw.to_vec()),
        8 => {
            let mut out = miniz_oxide::inflate::decompress_to_vec(raw)
                .map_err(|e| format!("inflate: {e:?}"))?;
            out.shrink_to_fit();
            let _ = size_hint;
            Ok(out)
        }
        m => Err(format!("unsupported compression method {m}")),
    }
}

fn inflate_stream(raw: &[u8]) -> Result<(Vec<u8>, usize), String> {
    use miniz_oxide::inflate::TINFLStatus;
    use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};
    let mut state = DecompressorOxide::new();
    let mut out = vec![0u8; 1 << 16];
    let mut in_pos = 0;
    let mut out_pos = 0;
    loop {
        let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
        let (status, used_in, used_out) =
            decompress(&mut state, &raw[in_pos..], &mut out, out_pos, flags);
        in_pos += used_in;
        out_pos += used_out;
        match status {
            TINFLStatus::Done => {
                out.truncate(out_pos);
                return Ok((out, in_pos));
            }
            TINFLStatus::HasMoreOutput => out.resize(out.len() * 2, 0),
            s => return Err(format!("inflate: {s:?}")),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Writing

/// CRC-32 (IEEE), as ZIP entries and `DOMBitmapItem` `externalFileCRC32` use it.
pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *e = c;
        }
        t
    });
    !data.iter().fold(!0u32, |c, &b| {
        t[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8)
    })
}

/// A DOS date and time for entry headers. Library code has no clock (PLAN §3a), so the
/// caller passes one; [`DosTime::default`] is 1980-01-01 00:00.
#[derive(Debug, Clone, Copy)]
pub struct DosTime {
    pub date: u16,
    pub time: u16,
}

impl Default for DosTime {
    fn default() -> Self {
        Self {
            date: (1 << 5) | 1,
            time: 0,
        }
    }
}

impl DosTime {
    pub fn new(year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16) -> Self {
        Self {
            date: (year.saturating_sub(1980) << 9) | (month << 5) | day,
            time: (hour << 11) | (minute << 5) | (second / 2),
        }
    }
}

/// Writes an archive the way legacy 5.5 lays out an FLA: entries in `order` (directories as empty
/// stored entries), then any files not named in `order`. `mimetype`, the `.xfl` marker and empty
/// files are stored; everything else is deflated.
pub fn write<B: AsRef<[u8]>>(
    order: &[String],
    files: &std::collections::BTreeMap<String, B>,
    time: DosTime,
) -> Vec<u8> {
    let names = names(order, files);
    let data: Vec<&[u8]> = (names.iter())
        .filter(|n| !stored(n))
        .filter_map(|n| files.get(*n).map(AsRef::as_ref))
        .collect();
    let packed = packed::pack(&data).into_iter().map(std::sync::Arc::new);
    archive(&names, files, packed.collect(), time)
}

/// [`write()`], a document's: files written before, or read from a package, and unchanged
/// since aren't compressed again.
pub fn write_shared(
    order: &[String],
    files: &std::collections::BTreeMap<String, Shared<Vec<u8>>>,
    time: DosTime,
) -> Vec<u8> {
    let names = names(order, files);
    let data: Vec<&Shared<Vec<u8>>> = (names.iter())
        .filter(|n| !stored(n))
        .filter_map(|n| files.get(*n))
        .collect();
    archive(&names, files, packed::pack_shared(&data), time)
}

/// Whether an entry is written as it is.
fn stored(name: &str) -> bool {
    name.ends_with('/') || name == "mimetype" || name.ends_with(".xfl")
}

/// What the archive has, in its order.
fn names<'a, B>(
    order: &'a [String],
    files: &'a std::collections::BTreeMap<String, B>,
) -> Vec<&'a str> {
    let mut names: Vec<&str> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // mimetype must be first for the package to be recognised.
    if files.contains_key("mimetype") {
        names.push("mimetype");
        seen.insert("mimetype");
    }
    for n in order {
        if (n.ends_with('/') || files.contains_key(n.as_str())) && seen.insert(n.as_str()) {
            names.push(n);
        }
    }
    for n in files.keys() {
        if seen.insert(n.as_str()) {
            names.push(n);
        }
    }
    names
}

/// The archive: `packed` has those of `names` that aren't [`stored`], in order.
fn archive<B: AsRef<[u8]>>(
    names: &[&str],
    files: &std::collections::BTreeMap<String, B>,
    packed: Vec<std::sync::Arc<Packed>>,
    time: DosTime,
) -> Vec<u8> {
    let mut packed = packed.into_iter();
    let mut out = Vec::new();
    let mut central = Vec::new();
    let mut count: u16 = 0;
    for &name in names {
        let data: &[u8] = if name.ends_with('/') {
            &[]
        } else {
            files.get(name).map_or(&[], AsRef::as_ref)
        };
        let p = (!stored(name)).then(|| packed.next()).flatten();
        let (method, body): (u16, &[u8]) = match p.as_ref().and_then(|p| p.deflated.as_ref()) {
            Some(d) => (8, d),
            None => (0, data),
        };
        let crc = p.as_ref().map_or_else(|| crc32(data), |p| p.crc);
        let utf8 = !name.is_ascii();
        let flags: u16 = if utf8 { 0x800 } else { 0 };
        let offset = out.len() as u32;
        let header = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend_from_slice(&sig.to_le_bytes());
            if central {
                h.extend_from_slice(&20u16.to_le_bytes()); // made by
            }
            h.extend_from_slice(&20u16.to_le_bytes()); // needed to extract
            h.extend_from_slice(&flags.to_le_bytes());
            h.extend_from_slice(&method.to_le_bytes());
            h.extend_from_slice(&time.time.to_le_bytes());
            h.extend_from_slice(&time.date.to_le_bytes());
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&(body.len() as u32).to_le_bytes());
            h.extend_from_slice(&(data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes()); // extra
            if central {
                h.extend_from_slice(&0u16.to_le_bytes()); // comment
                h.extend_from_slice(&0u16.to_le_bytes()); // disk
                h.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
                let ext: u32 = if name.ends_with('/') { 0x10 } else { 0 };
                h.extend_from_slice(&ext.to_le_bytes());
                h.extend_from_slice(&offset.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend(header(LOCAL, false));
        out.extend_from_slice(body);
        central.extend(header(CENTRAL, true));
        count += 1;
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend(central);
    out.extend_from_slice(&EOCD.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn write_then_read() {
        let mut files = std::collections::BTreeMap::new();
        files.insert("mimetype".to_owned(), b"application/vnd.adobe.xfl".to_vec());
        files.insert(
            "DOMDocument.xml".to_owned(),
            "<DOMDocument/>".repeat(50).into_bytes(),
        );
        files.insert(
            "LIBRARY/Sym bol.xml".to_owned(),
            b"<DOMSymbolItem/>".to_vec(),
        );
        let order = vec![
            "mimetype".into(),
            "LIBRARY/".into(),
            "DOMDocument.xml".into(),
        ];
        let bytes = write(&order, &files, DosTime::default());
        let a = read(&bytes).unwrap();
        assert!(a.warnings.is_empty(), "{:?}", a.warnings);
        assert_eq!(
            a.order,
            vec![
                "mimetype",
                "LIBRARY/",
                "DOMDocument.xml",
                "LIBRARY/Sym bol.xml"
            ]
        );
        for e in a.entries {
            assert_eq!(files[&e.name], e.data);
        }
        // mimetype is stored at offset 0, readable without inflating.
        assert_eq!(&bytes[30..38], b"mimetype");
    }
}
