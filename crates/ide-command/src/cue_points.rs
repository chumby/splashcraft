//! FLVPlayback cue points, as legacy 5.5 keeps, shows and publishes them: the `cuePoints` parameter
//! (type "Video Cue Points") holds `t,<ms>,n,<name>,t,<type>,d,<disabled>,p,<count>` and the
//! parameters' names and values per cue point, commas written `&#2C`; Properties ▸ CUE POINTS shows
//! times as `HH:MM:SS:FF` at 30 frames a second; the cue points file is `<FLVCoreCuePoints>`; a
//! video's own (embedded) cue points come from its `onMetaData`; both AS2 and AS3 publish the same
//! flat array.

/// A cue point's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Event,
    Navigation,
    ActionScript,
}

impl Kind {
    fn code(self) -> u8 {
        match self {
            Kind::Event => 0,
            Kind::Navigation => 1,
            Kind::ActionScript => 2,
        }
    }

    fn from_code(c: &str) -> Kind {
        match c {
            "0" => Kind::Event,
            "1" => Kind::Navigation,
            _ => Kind::ActionScript,
        }
    }

    /// As the Type column shows it.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Event => "Event",
            Kind::Navigation => "Navigation",
            Kind::ActionScript => "ActionScript",
        }
    }

    /// As a cue points file and `onMetaData` name it.
    pub fn file_name(self) -> &'static str {
        match self {
            Kind::Event => "event",
            Kind::Navigation => "navigation",
            Kind::ActionScript => "actionscript",
        }
    }

    fn from_file_name(s: &str) -> Option<Kind> {
        match s.trim().to_ascii_lowercase().as_str() {
            "event" => Some(Kind::Event),
            "navigation" => Some(Kind::Navigation),
            "actionscript" => Some(Kind::ActionScript),
            _ => None,
        }
    }
}

/// One cue point.
#[derive(Debug, Clone, PartialEq)]
pub struct CuePoint {
    /// Milliseconds.
    pub time: u32,
    pub name: String,
    pub kind: Kind,
    /// An embedded cue point turned off (Properties' Disable).
    pub disabled: bool,
    pub params: Vec<(String, String)>,
}

impl CuePoint {
    /// Embedded in the video (event or navigation): only Disable/Enable applies.
    pub fn embedded(&self) -> bool {
        self.kind != Kind::ActionScript
    }

    /// The Type column: Disabled for a disabled one.
    pub fn type_label(&self) -> &'static str {
        if self.disabled {
            "Disabled"
        } else {
            self.kind.label()
        }
    }
}

fn unescape(s: &str) -> String {
    s.replace("&#2C", ",")
}

fn escape(s: &str) -> String {
    s.replace(',', "&#2C")
}

/// The cue points of a `cuePoints` parameter value (empty: none).
pub fn parse(value: &str) -> Vec<CuePoint> {
    let f: Vec<&str> = if value.is_empty() {
        Vec::new()
    } else {
        value.split(',').collect()
    };
    let mut out = Vec::new();
    let mut i = 0;
    let get = |i: usize| f.get(i).copied().unwrap_or("");
    while i + 9 < f.len() && get(i) == "t" {
        let mut c = CuePoint {
            time: get(i + 1).parse().unwrap_or(0),
            name: unescape(get(i + 3)),
            kind: Kind::from_code(get(i + 5)),
            disabled: get(i + 7) == "1",
            params: Vec::new(),
        };
        let n: usize = get(i + 9).parse().unwrap_or(0);
        i += 10;
        for _ in 0..n {
            c.params.push((unescape(get(i)), unescape(get(i + 1))));
            i += 2;
        }
        out.push(c);
    }
    out
}

/// The `cuePoints` parameter value of `cues`.
pub fn write(cues: &[CuePoint]) -> String {
    let mut f: Vec<String> = Vec::new();
    for c in cues {
        f.push("t".into());
        f.push(c.time.to_string());
        f.push("n".into());
        f.push(escape(&c.name));
        f.push("t".into());
        f.push(c.kind.code().to_string());
        f.push("d".into());
        f.push(if c.disabled { "1" } else { "0" }.into());
        f.push("p".into());
        f.push(c.params.len().to_string());
        for (k, v) in &c.params {
            f.push(escape(k));
            f.push(escape(v));
        }
    }
    f.join(",")
}

/// `cues` sorted by time as the list keeps them (stable: equal times keep their order).
pub fn sort(cues: &mut [CuePoint]) {
    cues.sort_by_key(|c| c.time);
}

/// Adds `c` where the list keeps it: before the others at its time (legacy 5.5 lists the newest
/// first among equal times); its index.
pub fn insert(cues: &mut Vec<CuePoint>, c: CuePoint) -> usize {
    let at = cues
        .iter()
        .position(|x| x.time >= c.time)
        .unwrap_or(cues.len());
    cues.insert(at, c);
    at
}

/// The name of a new ActionScript cue point: "Cue Point N", N one more than `count` (the
/// instance's count so far) and than any such name in the list.
pub fn new_name(cues: &[CuePoint], count: u32) -> String {
    let top = cues
        .iter()
        .filter_map(|c| c.name.strip_prefix("Cue Point ")?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("Cue Point {}", top.max(count) + 1)
}

/// Frames a second of the CUE POINTS times.
const FPS: u64 = 30;

/// A time as the CUE POINTS list shows it: `HH:MM:SS:FF`, FF at 30 a second.
pub fn time_label(ms: u32) -> String {
    let ms = ms as u64;
    let s = ms / 1000;
    let f = ((ms % 1000) * FPS + 500) / 1000;
    let f = f.min(FPS - 1);
    format!("{:02}:{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60, f)
}

/// A time as the AS2 Cue Points dialog and the parameter row show it: `HH:MM:SS.mmm`.
pub fn time_label_ms(ms: u32) -> String {
    let s = ms / 1000;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        s / 3600,
        s / 60 % 60,
        s % 60,
        ms % 1000
    )
}

/// A typed time: fields split at `:` or `.`, counted from the right as frames (30 a second),
/// seconds, minutes and hours, and normalised (`70` is 2 s 10 frames); milliseconds,
/// truncated. `None` for text that isn't such fields.
pub fn parse_time(text: &str) -> Option<u32> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let fields: Vec<&str> = t.split([':', '.']).collect();
    if fields.len() > 4 {
        return None;
    }
    let mut frames: u64 = 0;
    let unit = [1, FPS, FPS * 60, FPS * 3600];
    for (k, f) in fields.iter().rev().enumerate() {
        let v: u64 = if f.is_empty() {
            0
        } else if f.bytes().all(|b| b.is_ascii_digit()) {
            f.parse().ok()?
        } else {
            return None;
        };
        frames = frames.checked_add(v.checked_mul(unit[k])?)?;
    }
    u32::try_from(frames * 1000 / FPS).ok()
}

/// A time typed into the AS2 Cue Points dialog: seconds (with a fraction), minutes and hours
/// counted from the right at `:` (`1.5` is 1.5 s, `90` 90 s, `1:2.25` 62.25 s); text that isn't
/// such a time is 0, as legacy 5.5 takes it.
pub fn parse_dialog_time(text: &str) -> u32 {
    let fields: Vec<&str> = text.trim().split(':').collect();
    if fields.len() > 3 {
        return 0;
    }
    let mut secs = 0.0;
    for (k, f) in fields.iter().rev().enumerate() {
        let f = f.trim();
        let ok = !f.is_empty()
            && f.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && (k == 0 || !f.contains('.'));
        let Some(v) = ok.then(|| f.parse::<f64>().ok()).flatten() else {
            return 0;
        };
        secs += v * [1.0, 60.0, 3600.0][k];
    }
    let ms = (secs * 1000.0).round();
    if ms.is_finite() && ms <= f64::from(u32::MAX) {
        ms as u32
    } else {
        0
    }
}

/// Adds `c` after the others at its time, as the AS2 Cue Points dialog lists a new one; its index.
pub fn insert_after(cues: &mut Vec<CuePoint>, c: CuePoint) -> usize {
    let at = cues
        .iter()
        .position(|x| x.time > c.time)
        .unwrap_or(cues.len());
    cues.insert(at, c);
    at
}

/// The parameter row's text: `[{name,HH:MM:SS.mmm,Type},…]`, "None" for none (the start as legacy
/// 5.5 shows it, `[{Cue Point 1,00:0…`; the rest not seen).
pub fn summary(cues: &[CuePoint]) -> String {
    if cues.is_empty() {
        return "None".into();
    }
    let items: Vec<String> = cues
        .iter()
        .map(|c| {
            format!(
                "{{{},{},{}}}",
                c.name,
                time_label_ms(c.time),
                c.type_label()
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// The published value: the flat array both versions set, numbers as numbers.
pub fn source(value: &str) -> String {
    let mut items: Vec<String> = Vec::new();
    let s = |v: &str| {
        let mut o = String::from("\"");
        for c in v.chars() {
            match c {
                '"' => o.push_str("\\\""),
                '\\' => o.push_str("\\\\"),
                '\n' => o.push_str("\\n"),
                '\r' => o.push_str("\\r"),
                '\t' => o.push_str("\\t"),
                c => o.push(c),
            }
        }
        o.push('"');
        o
    };
    for c in parse(value) {
        items.push(s("t"));
        items.push(c.time.to_string());
        items.push(s("n"));
        items.push(s(&c.name));
        items.push(s("t"));
        items.push(c.kind.code().to_string());
        items.push(s("d"));
        items.push(if c.disabled { "1" } else { "0" }.into());
        items.push(s("p"));
        items.push(c.params.len().to_string());
        for (k, v) in &c.params {
            items.push(s(k));
            items.push(s(v));
        }
    }
    format!("[{}]", items.join(", "))
}

fn xml_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Export Cue Points: the cue points file as legacy 5.5 writes it.
pub fn export_xml(cues: &[CuePoint]) -> String {
    let mut o = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<FLVCoreCuePoints>\n",
    );
    for c in cues {
        o.push_str("\n  <CuePoint>\n");
        o.push_str(&format!("    <Time>{}</Time>\n", c.time));
        o.push_str(&format!("    <Type>{}</Type>\n", c.kind.file_name()));
        o.push_str(&format!("    <Name>{}</Name>\n", xml_text(&c.name)));
        if !c.params.is_empty() {
            o.push_str("    <Parameters>\n");
            for (k, v) in &c.params {
                o.push_str("      <Parameter>\n");
                o.push_str(&format!("        <Name>{}</Name>\n", xml_text(k)));
                o.push_str(&format!("        <Value>{}</Value>\n", xml_text(v)));
                o.push_str("      </Parameter>\n");
            }
            o.push_str("    </Parameters>\n");
        }
        o.push_str("  </CuePoint>\n");
    }
    o.push_str("\n</FLVCoreCuePoints>\n");
    o
}

/// A cue points file's cue points (every type); `None` when it isn't one.
pub fn read_xml(bytes: &[u8]) -> Option<Vec<CuePoint>> {
    let x = ide_xfl::xml::parse(bytes).ok()?;
    if x.name != "FLVCoreCuePoints" {
        return None;
    }
    let child = |e: &ide_xfl::xml::Element, n: &str| {
        e.children.iter().find_map(|c| match c {
            ide_xfl::xml::Node::Element(c) if c.name == n => Some(c.text()),
            _ => None,
        })
    };
    let mut out = Vec::new();
    for n in &x.children {
        let ide_xfl::xml::Node::Element(c) = n else {
            continue;
        };
        if c.name != "CuePoint" {
            continue;
        }
        let Some(kind) = child(c, "Type").and_then(|t| Kind::from_file_name(&t)) else {
            continue;
        };
        let mut params = Vec::new();
        for p in &c.children {
            if let ide_xfl::xml::Node::Element(p) = p
                && p.name == "Parameters"
            {
                for q in &p.children {
                    if let ide_xfl::xml::Node::Element(q) = q
                        && q.name == "Parameter"
                    {
                        params.push((
                            child(q, "Name").unwrap_or_default(),
                            child(q, "Value").unwrap_or_default(),
                        ));
                    }
                }
            }
        }
        out.push(CuePoint {
            time: child(c, "Time")
                .and_then(|t| t.trim().parse::<f64>().ok())
                .filter(|t| t.is_finite() && *t >= 0.0)
                .map_or(0, |t| t as u32),
            name: child(c, "Name").unwrap_or_default(),
            kind,
            disabled: false,
            params,
        });
    }
    Some(out)
}

/// Import ActionScript Cue Points: `cues` with the file's ActionScript cue points added (the others
/// in the file ignored, as legacy 5.5 ignores them) and how many were added.
pub fn import(cues: &[CuePoint], file: &[CuePoint]) -> (Vec<CuePoint>, usize) {
    let mut out = cues.to_vec();
    let mut n = 0;
    for c in file.iter().filter(|c| c.kind == Kind::ActionScript) {
        insert(&mut out, c.clone());
        n += 1;
    }
    (out, n)
}

/// The cue points embedded in an FLV (its `onMetaData` `cuePoints`), sorted by time; `None`
/// when it has no metadata with such a list.
pub fn embedded(flv: &[u8]) -> Option<Vec<CuePoint>> {
    let meta = metadata(flv)?;
    let list = meta.get("cuePoints")?;
    let mut out: Vec<CuePoint> = list
        .items()
        .iter()
        .filter_map(|c| {
            let kind = match c.get("type") {
                Some(Value::Str(t)) => Kind::from_file_name(t)?,
                _ => Kind::Event,
            };
            let time = match c.get("time") {
                Some(Value::Num(t)) if t.is_finite() && *t >= 0.0 => (t * 1000.0).round() as u32,
                _ => 0,
            };
            let name = match c.get("name") {
                Some(Value::Str(n)) => n.clone(),
                _ => String::new(),
            };
            let params = c
                .get("parameters")
                .map(|p| {
                    p.fields()
                        .iter()
                        .map(|(k, v)| (k.clone(), v.text()))
                        .collect()
                })
                .unwrap_or_default();
            Some(CuePoint {
                time,
                name,
                kind,
                disabled: false,
                params,
            })
        })
        .collect();
    sort(&mut out);
    Some(out)
}

/// An FLV's `onMetaData` object, from the first few tags.
fn metadata(flv: &[u8]) -> Option<Value> {
    if flv.len() < 13 || &flv[..3] != b"FLV" {
        return None;
    }
    let mut off = u32::from_be_bytes(flv[5..9].try_into().ok()?) as usize + 4;
    // The metadata comes first, at most a few tags in.
    for _ in 0..8 {
        let head = flv.get(off..off + 11)?;
        let size = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
        let body = flv.get(off + 11..off + 11 + size)?;
        if head[0] & 0x1f == 18 {
            let mut r = Amf { b: body, at: 0 };
            if let Some(Value::Str(n)) = r.value()
                && n == "onMetaData"
            {
                return r.value();
            }
        }
        off += 11 + size + 4;
    }
    None
}

/// An FLV's width and height from its `onMetaData`, what the Content Path dialog's "Match source
/// dimensions" sizes the component to; `None` without them (an FLV without metadata leaves the
/// instance as it is).
pub fn dimensions(flv: &[u8]) -> Option<(f64, f64)> {
    let meta = metadata(flv)?;
    match (meta.get("width")?, meta.get("height")?) {
        (Value::Num(w), Value::Num(h)) if *w > 0.0 && *h > 0.0 => Some((*w, *h)),
        _ => None,
    }
}

/// An AMF0 value (what `onMetaData` holds).
#[derive(Debug, Clone)]
enum Value {
    Num(f64),
    Bool(bool),
    Str(String),
    Obj(Vec<(String, Value)>),
    List(Vec<Value>),
    Null,
}

impl Value {
    fn get(&self, k: &str) -> Option<&Value> {
        match self {
            Value::Obj(f) => f.iter().find(|(n, _)| n == k).map(|(_, v)| v),
            _ => None,
        }
    }

    fn fields(&self) -> &[(String, Value)] {
        match self {
            Value::Obj(f) => f,
            _ => &[],
        }
    }

    fn items(&self) -> Vec<Value> {
        match self {
            Value::List(l) => l.clone(),
            Value::Obj(f) => f.iter().map(|(_, v)| v.clone()).collect(),
            _ => Vec::new(),
        }
    }

    fn text(&self) -> String {
        match self {
            Value::Num(n) => format!("{n}"),
            Value::Bool(b) => b.to_string(),
            Value::Str(s) => s.clone(),
            _ => String::new(),
        }
    }
}

struct Amf<'a> {
    b: &'a [u8],
    at: usize,
}

impl Amf<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.at..self.at + n)?;
        self.at += n;
        Some(s)
    }

    fn u16(&mut self) -> Option<usize> {
        let s = self.take(2)?;
        Some(u16::from_be_bytes([s[0], s[1]]) as usize)
    }

    fn u32(&mut self) -> Option<usize> {
        let s = self.take(4)?;
        Some(u32::from_be_bytes(s.try_into().ok()?) as usize)
    }

    fn string(&mut self, len: usize) -> Option<String> {
        Some(String::from_utf8_lossy(self.take(len)?).into_owned())
    }

    fn fields(&mut self) -> Option<Vec<(String, Value)>> {
        let mut out = Vec::new();
        loop {
            let n = self.u16()?;
            if n == 0 && self.b.get(self.at) == Some(&9) {
                self.at += 1;
                return Some(out);
            }
            let k = self.string(n)?;
            let v = self.value()?;
            out.push((k, v));
        }
    }

    fn value(&mut self) -> Option<Value> {
        let t = *self.take(1)?.first()?;
        Some(match t {
            0 => Value::Num(f64::from_be_bytes(self.take(8)?.try_into().ok()?)),
            1 => Value::Bool(self.take(1)?[0] != 0),
            2 => {
                let n = self.u16()?;
                Value::Str(self.string(n)?)
            }
            12 => {
                let n = self.u32()?;
                Value::Str(self.string(n)?)
            }
            3 => Value::Obj(self.fields()?),
            8 => {
                self.u32()?;
                Value::Obj(self.fields()?)
            }
            10 => {
                let n = self.u32()?;
                let mut l = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    l.push(self.value()?);
                }
                Value::List(l)
            }
            11 => {
                self.take(10)?;
                Value::Null
            }
            5 | 6 => Value::Null,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_round_trip_and_times() {
        // c3 and c5 of the probe.
        for v in [
            "t,3500,n,Cue Point 2,t,2,d,0,p,0,t,3723133,n,go&#2C now,t,2,d,0,p,1,who,a&#2Cb c",
            "t,0,n,Cue Point 3,t,2,d,0,p,0,t,1000,n,emb1,t,0,d,1,p,1,k,v,t,2500,n,nav1,t,1,d,0,p,0",
        ] {
            assert_eq!(write(&parse(v)), v);
        }
        let c = parse("t,3723133,n,go&#2C now,t,2,d,0,p,1,who,a&#2Cb c");
        assert_eq!(c[0].name, "go, now");
        assert_eq!(c[0].params, [("who".to_owned(), "a,b c".to_owned())]);
        assert!(parse("").is_empty());
        // Typed times as legacy 5.5 takes them.
        for (t, ms, label) in [
            ("1.5", 1166, "00:00:01:05"),
            ("2:15", 2500, "00:00:02:15"),
            ("70", 2333, "00:00:02:10"),
            ("1:75", 3500, "00:00:03:15"),
            ("1:2:3:4", 3723133, "01:02:03:04"),
        ] {
            assert_eq!(parse_time(t), Some(ms), "{t}");
            assert_eq!(time_label(ms), label, "{t}");
        }
        assert_eq!(parse_time("x"), None);
        assert_eq!(time_label_ms(2500), "00:00:02.500");
    }

    #[test]
    fn published_array() {
        assert_eq!(
            source("t,2500,n,Cue Point 1,t,2,d,0,p,0"),
            r#"["t", 2500, "n", "Cue Point 1", "t", 2, "d", 0, "p", 0]"#
        );
    }

    #[test]
    fn names_and_order() {
        let mut l = parse("t,0,n,Cue Point 1,t,2,d,0,p,0");
        let n = new_name(&l, 1);
        assert_eq!(n, "Cue Point 2");
        let at = insert(
            &mut l,
            CuePoint {
                time: 0,
                name: n,
                kind: Kind::ActionScript,
                disabled: false,
                params: vec![],
            },
        );
        assert_eq!(at, 0);
        assert_eq!(new_name(&[], 2), "Cue Point 3");
    }
}

#[cfg(test)]
mod dialog_tests {
    use super::*;

    /// The times typed, and the value legacy 5.5 saved.
    #[test]
    fn dialog_times_and_value_as_legacy() {
        assert_eq!(parse_dialog_time("1.5"), 1500);
        assert_eq!(parse_dialog_time("3"), 3000);
        assert_eq!(parse_dialog_time("90"), 90000);
        assert_eq!(parse_dialog_time("1:2.25"), 62250);
        assert_eq!(parse_dialog_time("abc"), 0);
        assert_eq!(parse_dialog_time("00:00:01.500"), 1500);
        assert_eq!(time_label_ms(62250), "00:01:02.250");
        let saved = "t,1500,n,b,t,2,d,0,p,2,Name_0,Value_0,Name_1,Value_1,t,3000,n,New Cue Point,t,2,d,0,p,0";
        let cues = parse(saved);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].params[1], ("Name_1".into(), "Value_1".into()));
        assert_eq!(write(&cues), saved);
        let mut v = cues;
        let new = CuePoint {
            time: 1500,
            name: "New Cue Point".into(),
            kind: Kind::ActionScript,
            disabled: false,
            params: Vec::new(),
        };
        assert_eq!(insert_after(&mut v, new), 1);
    }
}
