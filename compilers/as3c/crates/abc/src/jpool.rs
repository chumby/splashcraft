//! The constant pool as ASC's `macromedia.abc.ConstantPool` getters see it: strings decoded
//! to Java (UTF-16) strings, names built into ASC's `QName` and `MultiName` values, and the same
//! failures (index out of range, wrong kind) where Java would throw. Used by the dumps that are
//! compared against ASC.

use crate::java;
use crate::model::*;

/// A Java string (UTF-16), or Java `null`.
pub type JStr = Option<Vec<u16>>;

/// Java's string concatenation of a possibly null string.
pub fn jcat(s: &JStr) -> String {
    match s {
        Some(u) => java::utf16_to_string(u),
        None => "null".into(),
    }
}

/// A thrown Java exception, as `Throwable.toString()` would print it (approximately for
/// exceptions other than `DecoderException`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JErr(pub String);

pub type JResult<T> = Result<T, JErr>;

fn decoder_err<T>(msg: String) -> JResult<T> {
    Err(JErr(format!("macromedia.abc.DecoderException: {msg}")))
}

fn index_err<T>(index: i64, len: usize) -> JResult<T> {
    Err(JErr(format!("java.lang.ArrayIndexOutOfBoundsException: Index {index} out of bounds for length {len}")))
}

fn npe<T>() -> JResult<T> {
    Err(JErr("java.lang.NullPointerException".into()))
}

/// ASC's `QName`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JQName {
    pub ns: JStr,
    pub local: JStr,
}

impl std::fmt::Display for JQName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.ns {
            Some(n) if !n.is_empty() => write!(f, "{}:{}", java::utf16_to_string(n), jcat(&self.local)),
            _ => f.write_str(&jcat(&self.local)),
        }
    }
}

/// ASC's `MultiName`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JMultiName {
    pub local: JStr,
    pub namespaces: Option<Vec<JStr>>,
}

impl std::fmt::Display for JMultiName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("{")?;
        if let Some(ns) = &self.namespaces {
            for (i, n) in ns.iter().enumerate() {
                if i > 0 {
                    f.write_str(",")?;
                }
                f.write_str(&jcat(n))?;
            }
        }
        write!(f, "}}::{}", jcat(&self.local))
    }
}

/// What `getGeneralMultiname` returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JGeneral {
    QName(JQName),
    MultiName(JMultiName),
    /// A Java `String`: the RTQname's name, or the marker strings for RTQnameL(A).
    Str(JStr),
    /// An `ArrayList<String>` (MultinameL).
    List(Vec<JStr>),
}

/// A value from `ConstantPool.get(index, kind)`.
#[derive(Clone, Debug, PartialEq)]
pub enum JValue {
    Str(JStr),
    Int(i32),
    Long(i64),
    Double(f64),
    Decimal([u8; 16]),
    QName(JQName),
    MultiName(JMultiName),
    Bool(bool),
    /// `ConstantPool.NULL`, a plain `java.lang.Object`.
    Null,
    General(JGeneral),
    /// A `String[]` (namespace sets).
    StrArray(Vec<JStr>),
}

impl JValue {
    /// `String.valueOf(value)`. Identity hash codes are printed as `#`.
    pub fn to_java_string(&self) -> String {
        match self {
            JValue::Str(s) | JValue::General(JGeneral::Str(s)) => jcat(s),
            JValue::Int(i) => i.to_string(),
            JValue::Long(l) => l.to_string(),
            JValue::Double(d) => java::double_to_string(*d),
            JValue::Decimal(_) => "macromedia.asc.util.Decimal128".into(),
            JValue::QName(q) | JValue::General(JGeneral::QName(q)) => q.to_string(),
            JValue::MultiName(m) | JValue::General(JGeneral::MultiName(m)) => m.to_string(),
            JValue::Bool(b) => b.to_string(),
            JValue::Null => "java.lang.Object@#".into(),
            JValue::General(JGeneral::List(l)) => {
                let items: Vec<String> = l.iter().map(jcat).collect();
                format!("[{}]", items.join(", "))
            }
            JValue::StrArray(_) => "[Ljava.lang.String;@#".into(),
        }
    }
}

/// The Java view of one ABC file's constant pool.
#[derive(Clone, Copy, Debug)]
pub struct JPool<'a> {
    pub p: &'a ConstantPool,
}

impl<'a> JPool<'a> {
    pub fn new(p: &'a ConstantPool) -> JPool<'a> {
        JPool { p }
    }

    /// Length of the Java `positions` array for pool `bit` with `entries` entries.
    fn positions_len(&self, entries: usize, bit: u8) -> usize {
        if entries > 0 {
            entries + 1
        } else if self.p.count_one_when_empty & (1 << bit) != 0 {
            1
        } else {
            0
        }
    }

    fn check(&self, index: u32, entries: usize, bit: u8) -> JResult<usize> {
        let i = index as i32 as i64;
        let len = self.positions_len(entries, bit);
        if i < 0 || i as usize >= len {
            return index_err(i, len);
        }
        Ok(i as usize - 1)
    }

    pub fn get_int(&self, index: u32) -> JResult<i32> {
        if index == 0 {
            return Ok(0);
        }
        let i = self.check(index, self.p.ints.len(), 0)?;
        Ok(self.p.ints[i])
    }

    /// `getLong`: the value goes through a Java `int`, so values of 2^31 and up come out
    /// negative.
    pub fn get_long(&self, index: u32) -> JResult<i64> {
        if index == 0 {
            return Ok(0);
        }
        let i = self.check(index, self.p.uints.len(), 1)?;
        Ok(self.p.uints[i] as i32 as i64)
    }

    pub fn get_double(&self, index: u32) -> JResult<f64> {
        if index == 0 {
            return Ok(0.0);
        }
        let i = self.check(index, self.p.doubles.len(), 2)?;
        Ok(self.p.doubles[i])
    }

    pub fn get_decimal(&self, index: u32) -> JResult<[u8; 16]> {
        if index == 0 {
            return Ok([0; 16]);
        }
        let i = self.check(index, self.p.decimals.len(), 3)?;
        Ok(self.p.decimals[i])
    }

    pub fn get_string(&self, index: u32) -> JResult<JStr> {
        if index == 0 {
            return Ok(None);
        }
        let i = self.check(index, self.p.strings.len(), 4)?;
        Ok(Some(java::decode_utf8(&self.p.strings[i])))
    }

    pub fn get_namespace_name(&self, index: u32) -> JResult<JStr> {
        if index == 0 {
            return Ok(None);
        }
        let i = self.check(index, self.p.namespaces.len(), 5)?;
        let ns = self.p.namespaces[i];
        if !kind::is_namespace(ns.kind) {
            return decoder_err(format!(
                "abc Decoder Error: constant pool index '{}' is not a Namespace type. The actual type is '{}'",
                index as i32, ns.kind
            ));
        }
        self.get_string(ns.name)
    }

    /// `getNamespaceKind`: -1 for index 0.
    pub fn get_namespace_kind(&self, index: u32) -> JResult<i32> {
        if index == 0 {
            return Ok(-1);
        }
        let i = self.check(index, self.p.namespaces.len(), 5)?;
        Ok(self.p.namespaces[i].kind as i32)
    }

    pub fn get_namespace_set(&self, index: u32) -> JResult<Option<Vec<JStr>>> {
        if index == 0 {
            return Ok(None);
        }
        let i = self.check(index, self.p.ns_sets.len(), 6)?;
        let set = &self.p.ns_sets[i];
        let mut out = Vec::with_capacity(set.len());
        for &n in set {
            out.push(self.get_namespace_name(n)?);
        }
        Ok(Some(out))
    }

    fn mn(&self, index: u32) -> JResult<&'a Multiname> {
        let i = self.check(index, self.p.multinames.len(), 7)?;
        Ok(&self.p.multinames[i])
    }

    fn not_qname<T>(&self, index: u32, k: u8) -> JResult<T> {
        decoder_err(format!("abc Decoder Error: constant pool index '{}' is not a QName type. The actual type is '{}'", index as i32, k))
    }

    pub fn get_qname(&self, index: u32) -> JResult<Option<JQName>> {
        self.get_qname_at(index, 0)
    }

    /// `depth` counts nested TypeName lookups. A chain longer than the pool must loop; Java
    /// recurses until its stack overflows.
    fn get_qname_at(&self, index: u32, depth: usize) -> JResult<Option<JQName>> {
        if index == 0 {
            return Ok(None);
        }
        if depth > self.p.multinames.len() {
            return Err(JErr("java.lang.StackOverflowError".into()));
        }
        let m = self.mn(index)?;
        match m {
            Multiname::QName { ns, name, .. } => {
                let ns = self.get_namespace_name(*ns)?;
                let local = self.get_string(*name)?;
                Ok(Some(JQName { ns, local }))
            }
            Multiname::TypeName { base, params } => {
                let mut s = String::from(".<");
                let b = self.get_qname_at(*base, depth + 1)?;
                for (i, &p) in params.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    match self.get_qname_at(p, depth + 1)? {
                        Some(q) => s.push_str(&q.to_string()),
                        None => s.push_str("null"),
                    }
                }
                s.push('>');
                let Some(b) = b else { return npe() };
                let mut local: Vec<u16> = match &b.local {
                    Some(l) => l.clone(),
                    None => "null".encode_utf16().collect(),
                };
                local.extend(s.encode_utf16());
                Ok(Some(JQName { ns: b.ns, local: Some(local) }))
            }
            other => self.not_qname(index, other.kind()),
        }
    }

    pub fn get_multi_name(&self, index: u32) -> JResult<Option<JMultiName>> {
        if index == 0 {
            return Ok(None);
        }
        match self.mn(index)? {
            Multiname::Multiname { name, ns_set, .. } => {
                let local = self.get_string(*name)?;
                let namespaces = self.get_namespace_set(*ns_set)?;
                Ok(Some(JMultiName { local, namespaces }))
            }
            other => decoder_err(format!(
                "abc Decoder Error: constant constantPool index '{}' is not a MultiName type. The actual type is '{}'",
                index as i32,
                other.kind()
            )),
        }
    }

    pub fn get_general_multiname(&self, index: u32) -> JResult<Option<JGeneral>> {
        if index == 0 {
            return Ok(None);
        }
        let m = self.mn(index)?;
        match m {
            Multiname::QName { .. } => Ok(self.get_qname(index)?.map(JGeneral::QName)),
            Multiname::Multiname { .. } => Ok(self.get_multi_name(index)?.map(JGeneral::MultiName)),
            Multiname::RTQNameL { attr } => {
                let s = if *attr { "CONSTANT_RTQnameLA" } else { "CONSTANT_RTQnameL" };
                Ok(Some(JGeneral::Str(Some(s.encode_utf16().collect()))))
            }
            Multiname::MultinameL { ns_set, .. } => match self.get_namespace_set(*ns_set)? {
                Some(v) => Ok(Some(JGeneral::List(v))),
                None => npe(),
            },
            Multiname::RTQName { name, .. } => Ok(Some(JGeneral::Str(self.get_string(*name)?))),
            Multiname::TypeName { .. } => self.not_qname(index, kind::TYPE_NAME),
        }
    }

    /// `ConstantPool.get(index, kind)`.
    pub fn get(&self, index: u32, k: u8) -> JResult<Option<JValue>> {
        if index == 0 {
            return Ok(None);
        }
        Ok(Some(match k {
            kind::UTF8 => JValue::Str(self.get_string(index)?),
            kind::INT => JValue::Int(self.get_int(index)?),
            kind::UINT => JValue::Long(self.get_long(index)?),
            kind::DOUBLE => JValue::Double(self.get_double(index)?),
            kind::DECIMAL => JValue::Decimal(self.get_decimal(index)?),
            kind::QNAME | kind::QNAME_A => match self.get_qname(index)? {
                Some(q) => JValue::QName(q),
                None => return Ok(None),
            },
            k if kind::is_namespace(k) => match self.get_namespace_name(index)? {
                Some(s) => JValue::Str(Some(s)),
                None => return Ok(None),
            },
            kind::MULTINAME | kind::MULTINAME_A => match self.get_multi_name(index)? {
                Some(m) => JValue::MultiName(m),
                None => return Ok(None),
            },
            kind::FALSE => JValue::Bool(false),
            kind::TRUE => JValue::Bool(true),
            kind::NULL => JValue::Null,
            kind::RTQNAME | kind::RTQNAME_A => match self.get_general_multiname(index)? {
                Some(JGeneral::Str(None)) | None => return Ok(None),
                Some(g) => JValue::General(g),
            },
            kind::RTQNAME_L => JValue::Str(Some("CONSTANT_RTQnameL".encode_utf16().collect())),
            kind::RTQNAME_LA => JValue::Str(Some("CONSTANT_RTQnameLA".encode_utf16().collect())),
            kind::MULTINAME_L | kind::MULTINAME_LA => {
                let i = self.get_int(index)?;
                match self.get_namespace_set(i as u32)? {
                    Some(v) => JValue::StrArray(v),
                    None => return Ok(None),
                }
            }
            kind::NAMESPACE_SET => match self.get_namespace_set(index)? {
                Some(v) => JValue::StrArray(v),
                None => return Ok(None),
            },
            _ => return decoder_err(format!("Error: Unhandled constant type - {k}")),
        }))
    }
}
