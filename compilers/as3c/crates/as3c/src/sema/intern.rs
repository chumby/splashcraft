//! Interned strings. ASC interns every name (`String.intern()`) and compares names by identity,
//! which is the same as comparing contents. Strings are UTF-16, like Java's, because string
//! constants can hold unpaired surrogates.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Sym(pub u32);

impl Sym {
    /// The empty string, interned first.
    pub const EMPTY: Sym = Sym(0);
}

#[derive(Debug)]
pub struct Interner {
    map: HashMap<Vec<u16>, Sym>,
    strs: Vec<Vec<u16>>,
}

impl Default for Interner {
    fn default() -> Interner {
        let mut i = Interner { map: HashMap::new(), strs: Vec::new() };
        i.intern16(&[]);
        i
    }
}

impl Interner {
    pub fn intern16(&mut self, s: &[u16]) -> Sym {
        if let Some(&s) = self.map.get(s) {
            return s;
        }
        let sym = Sym(self.strs.len() as u32);
        self.strs.push(s.to_vec());
        self.map.insert(s.to_vec(), sym);
        sym
    }

    pub fn intern(&mut self, s: &str) -> Sym {
        let v: Vec<u16> = s.encode_utf16().collect();
        self.intern16(&v)
    }

    pub fn get(&self, s: Sym) -> &[u16] {
        &self.strs[s.0 as usize]
    }

    pub fn string(&self, s: Sym) -> String {
        String::from_utf16_lossy(self.get(s))
    }

    /// Java `String.compareTo`.
    pub fn compare(&self, a: Sym, b: Sym) -> std::cmp::Ordering {
        self.get(a).cmp(self.get(b))
    }

    pub fn concat(&mut self, parts: &[Sym]) -> Sym {
        let mut v = Vec::new();
        for p in parts {
            v.extend_from_slice(self.get(*p));
        }
        self.intern16(&v)
    }

    /// Java `String.hashCode`.
    pub fn java_hash(&self, s: Sym) -> i32 {
        let mut h: i32 = 0;
        for &c in self.get(s) {
            h = h.wrapping_mul(31).wrapping_add(c as i32);
        }
        h
    }
}
