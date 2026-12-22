//! ABC reader. Bounds-checked: malformed input gives a [`ReadError`], never a panic.
//!
//! Variable-length integers are read the way ASC's `BytecodeBuffer.readU32` reads them (up to
//! five bytes; the fifth contributes bits 28 and up, with overflow discarded).

use crate::model::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    /// Byte offset in the input where the problem was found.
    pub offset: usize,
    pub message: String,
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at offset {}", self.message, self.offset)
    }
}

impl std::error::Error for ReadError {}

pub type Result<T> = std::result::Result<T, ReadError>;

/// A cursor over ABC bytes.
#[derive(Clone, Debug)]
pub struct Cursor<'a> {
    pub data: &'a [u8],
    pub pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Cursor<'a> {
        Cursor { data, pos: 0 }
    }

    pub fn err<T>(&self, message: impl Into<String>) -> Result<T> {
        Err(ReadError { offset: self.pos, message: message.into() })
    }

    pub fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }

    pub fn u8(&mut self) -> Result<u8> {
        match self.data.get(self.pos) {
            Some(&b) => {
                self.pos += 1;
                Ok(b)
            }
            None => self.err("unexpected end of data"),
        }
    }

    pub fn u16(&mut self) -> Result<u16> {
        let lo = self.u8()? as u16;
        let hi = self.u8()? as u16;
        Ok(lo | hi << 8)
    }

    /// ASC's `readU32`: a variable-length integer of up to five bytes.
    pub fn u30(&mut self) -> Result<u32> {
        let mut result = self.u8()? as u32;
        if result & 0x80 == 0 {
            return Ok(result);
        }
        result = result & 0x7f | (self.u8()? as u32) << 7;
        if result & 0x4000 == 0 {
            return Ok(result);
        }
        result = result & 0x3fff | (self.u8()? as u32) << 14;
        if result & 0x20_0000 == 0 {
            return Ok(result);
        }
        result = result & 0x1f_ffff | (self.u8()? as u32) << 21;
        if result & 0x1000_0000 == 0 {
            return Ok(result);
        }
        Ok(result & 0x0fff_ffff | (self.u8()? as u32).wrapping_shl(28))
    }

    pub fn s24(&mut self) -> Result<i32> {
        let a = self.u8()? as i32;
        let b = self.u8()? as i32;
        let c = self.u8()? as i8 as i32;
        Ok(a | b << 8 | c << 16)
    }

    pub fn f64(&mut self) -> Result<f64> {
        let b = self.bytes(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(f64::from_bits(u64::from_le_bytes(a)))
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        match self.pos.checked_add(n) {
            Some(end) if end <= self.data.len() => {
                let s = &self.data[self.pos..end];
                self.pos = end;
                Ok(s)
            }
            _ => self.err("unexpected end of data"),
        }
    }

    /// A count of items each at least `min_size` bytes long; rejects counts the remaining input
    /// cannot hold, so a corrupt count cannot cause a huge allocation.
    fn count(&mut self, min_size: usize) -> Result<usize> {
        let n = self.u30()? as usize;
        let left = self.data.len().saturating_sub(self.pos);
        if n.saturating_mul(min_size) > left {
            return self.err(format!("count {n} exceeds the remaining data"));
        }
        Ok(n)
    }

    /// A constant pool count: the stored value is entries + 1, or 0 when empty.
    fn pool_count(&mut self, min_size: usize, bit: u8, one_flags: &mut u8) -> Result<usize> {
        let n = self.count(0)?;
        if n == 1 {
            *one_flags |= 1 << bit;
        }
        let entries = n.saturating_sub(1);
        let left = self.data.len().saturating_sub(self.pos);
        if entries.saturating_mul(min_size) > left {
            return self.err(format!("count {n} exceeds the remaining data"));
        }
        Ok(entries)
    }
}

/// Read a whole ABC file.
pub fn read(data: &[u8]) -> Result<AbcFile> {
    let mut c = Cursor::new(data);
    let minor = c.u16()?;
    let major = c.u16()?;
    let cpool = read_cpool(&mut c, minor >= MINOR_WITH_DECIMAL)?;

    let n = c.count(4)?;
    let mut methods = Vec::with_capacity(n);
    for _ in 0..n {
        methods.push(read_method(&mut c)?);
    }

    let n = c.count(2)?;
    let mut metadata = Vec::with_capacity(n);
    for _ in 0..n {
        let name = c.u30()?;
        let k = c.count(2)?;
        let keys: Vec<u32> = (0..k).map(|_| c.u30()).collect::<Result<_>>()?;
        let mut items = Vec::with_capacity(k);
        for key in keys {
            items.push((key, c.u30()?));
        }
        metadata.push(Metadata { name, items });
    }

    let n = c.count(5)?;
    let mut instances = Vec::with_capacity(n);
    for _ in 0..n {
        let name = c.u30()?;
        let super_name = c.u30()?;
        let flags = c.u8()?;
        let protected_ns = if flags & class_flag::PROTECTED_NS != 0 { c.u30()? } else { 0 };
        let k = c.count(1)?;
        let interfaces = (0..k).map(|_| c.u30()).collect::<Result<_>>()?;
        let iinit = c.u30()?;
        let traits = read_traits(&mut c)?;
        instances.push(Instance { name, super_name, flags, protected_ns, interfaces, iinit, traits });
    }
    let mut classes = Vec::with_capacity(n);
    for _ in 0..n {
        let cinit = c.u30()?;
        let traits = read_traits(&mut c)?;
        classes.push(Class { cinit, traits });
    }

    let n = c.count(2)?;
    let mut scripts = Vec::with_capacity(n);
    for _ in 0..n {
        let init = c.u30()?;
        let traits = read_traits(&mut c)?;
        scripts.push(Script { init, traits });
    }

    let n = c.count(8)?;
    let mut bodies = Vec::with_capacity(n);
    for _ in 0..n {
        let method = c.u30()?;
        let max_stack = c.u30()?;
        let local_count = c.u30()?;
        let init_scope_depth = c.u30()?;
        let max_scope_depth = c.u30()?;
        let len = c.u30()? as usize;
        let code = c.bytes(len)?.to_vec();
        let k = c.count(4)?;
        let mut exceptions = Vec::with_capacity(k);
        for _ in 0..k {
            let from = c.u30()?;
            let to = c.u30()?;
            let target = c.u30()?;
            let exc_type = c.u30()?;
            let var_name = if minor != 15 { c.u30()? } else { 0 };
            exceptions.push(Exception { from, to, target, exc_type, var_name });
        }
        let traits = read_traits(&mut c)?;
        bodies.push(MethodBody { method, max_stack, local_count, init_scope_depth, max_scope_depth, code, exceptions, traits });
    }

    if !c.at_end() {
        return c.err(format!("{} bytes of trailing data", data.len() - c.pos));
    }
    Ok(AbcFile { minor, major, cpool, methods, metadata, instances, classes, scripts, bodies })
}

fn read_cpool(c: &mut Cursor, has_decimal: bool) -> Result<ConstantPool> {
    let mut p = ConstantPool::default();
    let mut ones = 0u8;

    let n = c.pool_count(1, 0, &mut ones)?;
    p.ints = (0..n).map(|_| c.u30().map(|v| v as i32)).collect::<Result<_>>()?;
    let n = c.pool_count(1, 1, &mut ones)?;
    p.uints = (0..n).map(|_| c.u30()).collect::<Result<_>>()?;
    let n = c.pool_count(8, 2, &mut ones)?;
    p.doubles = (0..n).map(|_| c.f64()).collect::<Result<_>>()?;
    if has_decimal {
        let n = c.pool_count(16, 3, &mut ones)?;
        for _ in 0..n {
            let mut a = [0u8; 16];
            a.copy_from_slice(c.bytes(16)?);
            p.decimals.push(a);
        }
    }
    let n = c.pool_count(1, 4, &mut ones)?;
    p.strings.reserve(n);
    for _ in 0..n {
        let len = c.u30()? as usize;
        p.strings.push(c.bytes(len)?.to_vec());
    }
    let n = c.pool_count(2, 5, &mut ones)?;
    for _ in 0..n {
        let k = c.u8()?;
        if !kind::is_namespace(k) {
            return c.err(format!("invalid namespace kind {k}"));
        }
        p.namespaces.push(Namespace { kind: k, name: c.u30()? });
    }
    let n = c.pool_count(1, 6, &mut ones)?;
    for _ in 0..n {
        let k = c.count(1)?;
        p.ns_sets.push((0..k).map(|_| c.u30()).collect::<Result<_>>()?);
    }
    let n = c.pool_count(1, 7, &mut ones)?;
    p.multinames.reserve(n);
    for _ in 0..n {
        let k = c.u8()?;
        let m = match k {
            kind::QNAME | kind::QNAME_A => {
                let ns = c.u30()?;
                Multiname::QName { attr: k == kind::QNAME_A, ns, name: c.u30()? }
            }
            kind::RTQNAME | kind::RTQNAME_A => Multiname::RTQName { attr: k == kind::RTQNAME_A, name: c.u30()? },
            kind::RTQNAME_L | kind::RTQNAME_LA => Multiname::RTQNameL { attr: k == kind::RTQNAME_LA },
            kind::MULTINAME | kind::MULTINAME_A => {
                let name = c.u30()?;
                Multiname::Multiname { attr: k == kind::MULTINAME_A, name, ns_set: c.u30()? }
            }
            kind::MULTINAME_L | kind::MULTINAME_LA => Multiname::MultinameL { attr: k == kind::MULTINAME_LA, ns_set: c.u30()? },
            kind::TYPE_NAME => {
                let base = c.u30()?;
                let k = c.count(1)?;
                Multiname::TypeName { base, params: (0..k).map(|_| c.u30()).collect::<Result<_>>()? }
            }
            _ => return c.err(format!("Invalid constant type: {k}")),
        };
        p.multinames.push(m);
    }
    p.count_one_when_empty = ones;
    Ok(p)
}

fn read_method(c: &mut Cursor) -> Result<MethodInfo> {
    let n = c.count(1)?;
    let return_type = c.u30()?;
    let params = (0..n).map(|_| c.u30()).collect::<Result<_>>()?;
    let name = c.u30()?;
    let flags = c.u8()?;
    let mut optional = Vec::new();
    if flags & method_flag::HAS_OPTIONAL != 0 {
        let k = c.count(2)?;
        for _ in 0..k {
            let v = c.u30()?;
            optional.push((v, c.u8()?));
        }
    }
    let mut param_names = Vec::new();
    if flags & method_flag::HAS_PARAM_NAMES != 0 {
        for _ in 0..n {
            param_names.push(c.u30()?);
        }
    }
    Ok(MethodInfo { params, return_type, name, flags, optional, param_names })
}

fn read_traits(c: &mut Cursor) -> Result<Vec<Trait>> {
    let n = c.count(3)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let name = c.u30()?;
        let k = c.u8()?;
        let data = match k & 0x0f {
            trait_kind::SLOT | trait_kind::CONST => {
                let slot_id = c.u30()?;
                let type_name = c.u30()?;
                let value_index = c.u30()?;
                let value_kind = if value_index != 0 { c.u8()? } else { 0 };
                TraitData::Slot { slot_id, type_name, value_index, value_kind }
            }
            trait_kind::METHOD | trait_kind::GETTER | trait_kind::SETTER => {
                let disp_id = c.u30()?;
                TraitData::Method { disp_id, method: c.u30()? }
            }
            trait_kind::CLASS => {
                let slot_id = c.u30()?;
                TraitData::Class { slot_id, class: c.u30()? }
            }
            trait_kind::FUNCTION => {
                let slot_id = c.u30()?;
                TraitData::Function { slot_id, method: c.u30()? }
            }
            t => return c.err(format!("Invalid trait type: {t}")),
        };
        let mut metadata = Vec::new();
        if k & trait_kind::FLAG_METADATA != 0 {
            let m = c.count(1)?;
            for _ in 0..m {
                metadata.push(c.u30()?);
            }
        }
        out.push(Trait { name, kind: k, data, metadata });
    }
    Ok(out)
}
