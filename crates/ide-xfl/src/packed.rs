//! Files compressed for a package: on all the computer's cores, and only once. A document's
//! media goes into the file again at each save and for each Auto-Recovery copy, and compressing
//! it was nearly all the time that took (9 s for 90 MB).
//!
//! What a [`Shared`] file compressed to is kept as long as a document has that file. It is
//! known by its place in memory, which no other can have meanwhile: a weak reference is kept
//! with it, and a file changed while one exists moves ([`Shared`]'s `DerefMut`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use miniz_oxide::deflate::core::{
    CompressorOxide, TDEFLFlush, TDEFLStatus, compress_to_output, create_comp_flags_from_zip_params,
};

use crate::Shared;
use crate::zip::crc32;

const LEVEL: u8 = 6;
/// Larger files are compressed in pieces of this size, one after the other in one stream.
const PIECE: usize = 1 << 20;
/// What smaller files compress to isn't kept.
const KEPT: usize = 16 << 10;
/// With less than this to do, no threads are started.
const ALONE: usize = 256 << 10;

/// A file as a package has it.
#[derive(Debug)]
pub(crate) struct Packed {
    pub crc: u32,
    /// Deflated; `None` when that is no smaller.
    pub deflated: Option<Vec<u8>>,
}

struct Kept {
    of: Weak<Vec<u8>>,
    packed: Arc<Packed>,
}

fn kept() -> MutexGuard<'static, HashMap<usize, Kept>> {
    static MAP: std::sync::LazyLock<Mutex<HashMap<usize, Kept>>> =
        std::sync::LazyLock::new(Mutex::default);
    let mut map = MAP.lock().unwrap_or_else(PoisonError::into_inner);
    // Files no document has any more go.
    map.retain(|_, k| k.of.strong_count() > 0);
    map
}

fn place(file: &Shared<Vec<u8>>) -> usize {
    Arc::as_ptr(file.arc()) as usize
}

/// Keeps what `file` is in the package it was read from.
pub(crate) fn keep(file: &Shared<Vec<u8>>, packed: Packed) {
    if file.len() >= KEPT {
        let k = Kept {
            of: Arc::downgrade(file.arc()),
            packed: Arc::new(packed),
        };
        kept().insert(place(file), k);
    }
}

/// `files` compressed, in order; those compressed before aren't again.
pub(crate) fn pack_shared(files: &[&Shared<Vec<u8>>]) -> Vec<Arc<Packed>> {
    let mut out: Vec<Option<Arc<Packed>>> = {
        let map = kept();
        (files.iter())
            .map(|f| map.get(&place(f)).map(|k| k.packed.clone()))
            .collect()
    };
    let missing: Vec<usize> = (0..files.len()).filter(|&i| out[i].is_none()).collect();
    let data: Vec<&[u8]> = missing.iter().map(|&i| files[i].as_slice()).collect();
    let packed: Vec<Arc<Packed>> = pack(&data).into_iter().map(Arc::new).collect();
    let mut map = kept();
    for (i, p) in missing.into_iter().zip(packed) {
        if files[i].len() >= KEPT {
            let k = Kept {
                of: Arc::downgrade(files[i].arc()),
                packed: p.clone(),
            };
            map.insert(place(files[i]), k);
        }
        out[i] = Some(p);
    }
    out.into_iter().flatten().collect()
}

/// `files` compressed, in order.
pub(crate) fn pack(files: &[&[u8]]) -> Vec<Packed> {
    enum Job<'a> {
        Crc(&'a [u8]),
        /// A piece, and whether it is its file's last.
        Deflate(&'a [u8], bool),
    }
    enum Done {
        Crc(u32),
        Deflate(Vec<u8>),
    }
    let mut jobs = Vec::new();
    for f in files {
        jobs.push(Job::Crc(f));
        let n = f.len().div_ceil(PIECE).max(1);
        let pieces = (0..n).map(|i| &f[i * PIECE..f.len().min((i + 1) * PIECE)]);
        jobs.extend(pieces.enumerate().map(|(i, p)| Job::Deflate(p, i + 1 == n)));
    }
    let run = |j: &Job<'_>| match j {
        Job::Crc(f) => Done::Crc(crc32(f)),
        Job::Deflate(p, last) => Done::Deflate(deflate(p, *last)),
    };
    let size: usize = files.iter().map(|f| f.len()).sum();
    let mut done = in_parallel(&jobs, size < ALONE, run).into_iter().peekable();
    files
        .iter()
        .map(|f| {
            let Some(Done::Crc(crc)) = done.next() else {
                unreachable!("each file starts with its checksum");
            };
            let mut all = Vec::new();
            while let Some(Done::Deflate(_)) = done.peek() {
                if let Some(Done::Deflate(p)) = done.next() {
                    if all.is_empty() {
                        all = p;
                    } else {
                        all.extend(p);
                    }
                }
            }
            Packed {
                crc,
                deflated: (all.len() < f.len()).then_some(all),
            }
        })
        .collect()
}

/// A piece of a deflate stream; all but the last end on a byte, for the next to go on at.
fn deflate(data: &[u8], last: bool) -> Vec<u8> {
    if last {
        return miniz_oxide::deflate::compress_to_vec(data, LEVEL);
    }
    let mut c = CompressorOxide::new(create_comp_flags_from_zip_params(i32::from(LEVEL), 0, 0));
    let mut out = Vec::with_capacity(data.len() / 2);
    let (status, used) = compress_to_output(&mut c, data, TDEFLFlush::Sync, |b| {
        out.extend_from_slice(b);
        true
    });
    debug_assert!(status == TDEFLStatus::Okay && used == data.len());
    out
}

#[cfg(target_arch = "wasm32")]
fn in_parallel<T, R>(jobs: &[T], _alone: bool, run: impl Fn(&T) -> R) -> Vec<R> {
    jobs.iter().map(run).collect()
}

/// Does `jobs` on as many threads as the computer has cores (`alone`: on this one).
#[cfg(not(target_arch = "wasm32"))]
fn in_parallel<T: Sync, R: Send>(jobs: &[T], alone: bool, run: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = cores.min(jobs.len());
    if alone || threads < 2 {
        return jobs.iter().map(run).collect();
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(j) = jobs.get(i) else { return done };
            done.push((i, run(j)));
        }
    };
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        // (Threads the system refuses to start are done without: this one works too.)
        let others: Vec<_> = (1..threads)
            .map_while(|_| std::thread::Builder::new().spawn_scoped(s, work).ok())
            .collect();
        let mut out = work();
        for t in others {
            match t.join() {
                Ok(d) => out.extend(d),
                Err(e) => std::panic::resume_unwind(e),
            }
        }
        out
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bytes that compress, but not to nothing.
    fn data(n: usize, seed: u32) -> Vec<u8> {
        let mut x = seed;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 28) as u8
            })
            .collect()
    }

    #[test]
    fn large_files_in_pieces() {
        for n in [0, 1, PIECE - 1, PIECE, PIECE + 1, 3 * PIECE, 3 * PIECE + 5] {
            let d = data(n, 7);
            let p = &pack(&[&d, b"abc"])[0];
            assert_eq!(p.crc, crc32(&d));
            let back =
                (p.deflated.as_ref()).map(|z| miniz_oxide::inflate::decompress_to_vec(z).unwrap());
            assert_eq!(back.unwrap_or_else(|| d.clone()), d, "{n}");
            assert_eq!(p.deflated.is_some(), n > 1);
        }
    }

    /// A file changed is compressed again, also when no other document has it.
    #[test]
    fn kept_until_changed() {
        let mut f: Shared<Vec<u8>> = data(KEPT, 3).into();
        let first = pack_shared(&[&f])[0].clone();
        assert!(Arc::ptr_eq(&first, &pack_shared(&[&f.clone()])[0]));
        f[5] ^= 1;
        let second = pack_shared(&[&f])[0].clone();
        assert_eq!(second.crc, crc32(&f));
        assert_ne!(first.crc, second.crc);
    }
}
