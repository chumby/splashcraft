//! The iteration order of `java.util.HashMap`, which Flex's compiler code leaks into its output
//! (the attributes of generated `[Embed]` classes, the order of generated sources). Legacy 5.5 on
//! the Mac runs its compiler on Java 5 (a 32-bit app; Leopard's only 32-bit JVM is 1.5.0_30);
//! the same compiler on a current JVM has another HashMap. Both are modelled.

/// Which JVM's `HashMap` to imitate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JavaMaps {
    /// Java 5: supplemental hash `h += ~(h << 9) ...`, new entries at the head of a bucket, resize
    /// reverses buckets, iteration from the last bucket down (legacy 5.5).
    Java5,
    /// The current JVM (Java 8's HashMap, with JDK 19's `putAll` sizing): `h ^ (h >>> 16)`,
    /// entries appended, resize keeps order, iteration upwards, `putAll` into an empty map
    /// pre-sizes the table to `ceil(n / 0.75)`.
    Java8,
}

/// `String.hashCode()` over UTF-16 units.
pub fn string_hash(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
}

/// A `HashMap` reduced to what decides its iteration order: keys (by hash and identity)
/// in buckets. `K` is the caller's key; equal keys must have equal hashes.
#[derive(Clone, Debug)]
pub struct JMap<K: PartialEq + Clone> {
    jv: JavaMaps,
    table: Vec<Vec<(i32, K)>>,
    size: usize,
    threshold: usize,
}

impl<K: PartialEq + Clone> JMap<K> {
    /// `new HashMap()`.
    pub fn new(jv: JavaMaps) -> JMap<K> {
        match jv {
            // Java 5 allocates the default table (16, threshold 12) in the constructor.
            JavaMaps::Java5 => JMap { jv, table: vec![Vec::new(); 16], size: 0, threshold: 12 },
            // Java 8 allocates lazily; the first put makes a 16-entry table.
            JavaMaps::Java8 => JMap { jv, table: Vec::new(), size: 0, threshold: 0 },
        }
    }

    /// `new HashMap(capacity)`.
    pub fn with_capacity(jv: JavaMaps, capacity: usize) -> JMap<K> {
        let cap = capacity.max(1).next_power_of_two();
        match jv {
            JavaMaps::Java5 => JMap { jv, table: vec![Vec::new(); cap], size: 0, threshold: cap * 3 / 4 },
            // Java 8 keeps the requested size in `threshold` until the first put.
            JavaMaps::Java8 => JMap { jv, table: Vec::new(), size: 0, threshold: cap },
        }
    }

    fn spread(&self, h: i32) -> i32 {
        match self.jv {
            JavaMaps::Java5 => {
                let mut h = h;
                h = h.wrapping_add(!(h << 9));
                h ^= ((h as u32) >> 14) as i32;
                h = h.wrapping_add(h << 4);
                h ^= ((h as u32) >> 10) as i32;
                h
            }
            JavaMaps::Java8 => h ^ ((h as u32) >> 16) as i32,
        }
    }

    fn index(&self, spread: i32) -> usize {
        (spread as u32 as usize) & (self.table.len() - 1)
    }

    fn find(&self, spread: i32, key: &K) -> Option<(usize, usize)> {
        if self.table.is_empty() {
            return None;
        }
        let b = self.index(spread);
        self.table[b].iter().position(|(h, k)| *h == spread && k == key).map(|i| (b, i))
    }

    /// `put(key, value)`: a new key takes its place; an existing key keeps it.
    pub fn put(&mut self, hash: i32, key: K) {
        let spread = self.spread(hash);
        if self.find(spread, &key).is_some() {
            return;
        }
        match self.jv {
            JavaMaps::Java5 => {
                let b = self.index(spread);
                self.table[b].insert(0, (spread, key));
                let old = self.size;
                self.size += 1;
                if old >= self.threshold {
                    self.resize(self.table.len() * 2);
                }
            }
            JavaMaps::Java8 => {
                if self.table.is_empty() {
                    let cap = if self.threshold > 0 { self.threshold } else { 16 };
                    self.table = vec![Vec::new(); cap];
                    self.threshold = cap * 3 / 4;
                }
                let b = self.index(spread);
                self.table[b].push((spread, key));
                self.size += 1;
                if self.size > self.threshold {
                    self.resize(self.table.len() * 2);
                }
            }
        }
    }

    fn resize(&mut self, cap: usize) {
        let old = std::mem::take(&mut self.table);
        self.table = vec![Vec::new(); cap];
        self.threshold = cap * 3 / 4;
        match self.jv {
            // `transfer`: walks each old bucket from its head, pushing onto the new heads.
            JavaMaps::Java5 => {
                for bucket in old {
                    for (h, k) in bucket {
                        let b = self.index(h);
                        self.table[b].insert(0, (h, k));
                    }
                }
            }
            // The lo/hi split keeps the relative order.
            JavaMaps::Java8 => {
                for bucket in old {
                    for (h, k) in bucket {
                        let b = self.index(h);
                        self.table[b].push((h, k));
                    }
                }
            }
        }
    }

    /// `putAll(other)` (into this map, iterating `other`).
    pub fn put_all(&mut self, other: &JMap<K>, hash: impl Fn(&K) -> i32) {
        let n = other.size;
        if n == 0 {
            return;
        }
        match self.jv {
            JavaMaps::Java5 => {
                // Grows the table up front when the incoming count exceeds the threshold.
                if n > self.threshold {
                    let target = (n as f32 / 0.75 + 1.0) as usize;
                    let mut cap = self.table.len();
                    while cap < target {
                        cap <<= 1;
                    }
                    if cap > self.table.len() {
                        self.resize(cap);
                    }
                }
            }
            JavaMaps::Java8 => {
                // JDK 19+ `putMapEntries`: `Math.ceil(s / loadFactor)` (older JDKs add 1).
                if self.table.is_empty() {
                    let t = (n as f64 / 0.75).ceil() as usize;
                    if t > self.threshold {
                        self.threshold = t.next_power_of_two();
                    }
                } else if n > self.threshold {
                    self.resize(self.table.len() * 2);
                }
            }
        }
        for k in other.keys() {
            self.put(hash(&k), k);
        }
    }

    /// The keys in iteration order.
    pub fn keys(&self) -> Vec<K> {
        let mut out = Vec::with_capacity(self.size);
        match self.jv {
            JavaMaps::Java5 => {
                for bucket in self.table.iter().rev() {
                    out.extend(bucket.iter().map(|(_, k)| k.clone()));
                }
            }
            JavaMaps::Java8 => {
                for bucket in &self.table {
                    out.extend(bucket.iter().map(|(_, k)| k.clone()));
                }
            }
        }
        out
    }

    pub fn len(&self) -> usize {
        self.size
    }

    pub fn is_empty(&self) -> bool {
        self.size == 0
    }
}

/// A `HashMap<String, String>` in insertion order of puts, iterated as Java would.
#[derive(Clone, Debug)]
pub struct JStringMap {
    order: JMap<String>,
    values: Vec<(String, String)>,
}

impl JStringMap {
    pub fn new(jv: JavaMaps) -> JStringMap {
        JStringMap { order: JMap::new(jv), values: Vec::new() }
    }

    pub fn put(&mut self, k: &str, v: &str) {
        self.order.put(string_hash(k), k.to_string());
        match self.values.iter_mut().find(|(key, _)| key == k) {
            Some(e) => e.1 = v.to_string(),
            None => self.values.push((k.to_string(), v.to_string())),
        }
    }

    pub fn get(&self, k: &str) -> Option<&str> {
        self.values.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }

    pub fn contains_key(&self, k: &str) -> bool {
        self.get(k).is_some()
    }

    /// Entries in Java iteration order.
    pub fn entries(&self) -> Vec<(String, String)> {
        self.order.keys().into_iter().map(|k| (k.clone(), self.get(&k).unwrap_or("").to_string())).collect()
    }

    /// Entries in the order they were first put.
    pub fn insertion_order(&self) -> &[(String, String)] {
        &self.values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_all_presizes_like_the_jvm() {
        // java.util.HashMap on legacy 5.5's JVM: class2params iterates 6.1, and putAll into a fresh
        // map (8 buckets for 6 entries) gives 5, 4, 3, 2, 1, 6.
        let mut a: JMap<String> = JMap::new(JavaMaps::Java8);
        for i in 1..=6 {
            let k = format!("Test_TestFont{i}");
            a.put(string_hash(&k), k);
        }
        let n = |v: Vec<String>| v.iter().map(|k| k[13..].to_string()).collect::<Vec<_>>().join("");
        assert_eq!(n(a.keys()), "654321");
        let mut b: JMap<String> = JMap::new(JavaMaps::Java8);
        b.put_all(&a, |k| string_hash(k));
        assert_eq!(n(b.keys()), "543216");
    }

    #[test]
    fn java8_embed_attribute_order() {
        // On a current JVM, the generated class's [Embed] lists its attributes as
        // _file, exportSymbol, _resolvedSource, source, _column, _line.
        let mut m = JStringMap::new(JavaMaps::Java8);
        for k in ["source", "_file", "_line", "_column", "exportSymbol", "_resolvedSource"] {
            m.put(k, "");
        }
        let keys: Vec<String> = m.entries().into_iter().map(|e| e.0).collect();
        assert_eq!(keys, ["_file", "exportSymbol", "_resolvedSource", "source", "_column", "_line"]);
    }
}
