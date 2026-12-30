//! The classes converted modules extend and use, compiled from their ActionScript.

use crate::{Error, Result};
use playerglobal::build::ScriptOut;
use std::sync::{Arc, OnceLock};

pub(crate) const PACKAGE: &str = "splashcraft.wasm";
/// What every converted module extends.
pub(crate) const BASE: &str = "WasmModule";
/// What those that import functions of [`WASI`] extend, itself a [`BASE`].
pub(crate) const WASI_BASE: &str = "WasiModule";
/// The system interface C libraries use, as a module's imports name it.
pub(crate) const WASI: &str = "wasi_snapshot_preview1";

/// The functions of [`WASI`] that the class `Wasi` has.
pub(crate) const WASI_FUNCTIONS: &str = "args_get args_sizes_get environ_get environ_sizes_get \
    clock_res_get clock_time_get fd_advise fd_allocate fd_close fd_datasync fd_fdstat_get \
    fd_fdstat_set_flags fd_fdstat_set_rights fd_filestat_get fd_filestat_set_size \
    fd_filestat_set_times fd_pread fd_prestat_get fd_prestat_dir_name fd_pwrite fd_read \
    fd_readdir fd_renumber fd_seek fd_sync fd_tell fd_write path_create_directory \
    path_filestat_get path_filestat_set_times path_link path_open path_readlink \
    path_remove_directory path_rename path_symlink path_unlink_file poll_oneoff proc_exit \
    proc_raise random_get sched_yield sock_accept sock_recv sock_send sock_shutdown";

struct Class {
    name: &'static str,
    source: &'static str,
    /// The classes of these it needs, `i` for the one it extends.
    needs: &'static [(&'static str, char)],
}

const CLASSES: [Class; 4] = [
    Class {
        name: BASE,
        source: include_str!("../runtime/splashcraft/wasm/WasmModule.as"),
        needs: &[],
    },
    Class {
        name: "WasiExit",
        source: include_str!("../runtime/splashcraft/wasm/WasiExit.as"),
        needs: &[],
    },
    Class {
        name: "Wasi",
        source: include_str!("../runtime/splashcraft/wasm/Wasi.as"),
        needs: &[(BASE, 'e'), ("WasiExit", 'e')],
    },
    Class {
        name: WASI_BASE,
        source: include_str!("../runtime/splashcraft/wasm/WasiModule.as"),
        needs: &[(BASE, 'i'), ("Wasi", 'e')],
    },
];

/// Their scripts, for a SWC: only [`BASE`], or all with `wasi`.
pub(crate) fn scripts(wasi: bool) -> Result<Vec<ScriptOut>> {
    static ABC: OnceLock<std::result::Result<Vec<Vec<u8>>, String>> = OnceLock::new();
    let abc = ABC.get_or_init(|| CLASSES.iter().map(compile).collect());
    let abc = abc.as_ref().map_err(|e| Error(e.clone()))?;
    let n = if wasi { CLASSES.len() } else { 1 };
    let def = |n: &str| format!("{PACKAGE}:{n}");
    Ok((CLASSES.iter().zip(abc).take(n))
        .map(|(c, abc)| ScriptOut {
            name: format!("{}/{}", PACKAGE.replace('.', "/"), c.name),
            defs: vec![def(c.name)],
            deps: c.needs.iter().map(|&(n, k)| (def(n), k)).collect(),
            abc: abc.clone(),
        })
        .collect())
}

/// A class's ABC block.
fn compile(class: &Class) -> std::result::Result<Vec<u8>, String> {
    let mut fs = as3c::MemoryFs::new();
    let global = playerglobal::swc(playerglobal::Target::Fp10_2);
    fs.insert("/pg.swc", global.to_vec());
    for c in &CLASSES {
        let path = format!("/src/splashcraft/wasm/{}.as", c.name);
        fs.insert(&path, c.source.as_bytes().to_vec());
    }
    let request = as3c::Request {
        target: as3c::Target::Fp10_2,
        global_swc: "/pg.swc".into(),
        source_paths: vec!["/src".into()],
        warnings: false,
        roots: vec![format!("{PACKAGE}.{}", class.name)],
        merge_abc: false,
        ..Default::default()
    };
    let reply = as3c::compile(&request, Arc::new(fs));
    if let Some(d) = (reply.diagnostics.iter()).find(|d| d.severity == as3c::Severity::Error) {
        return Err(format!(
            "{}:{}:{}: {} {}",
            d.unit_id, d.line, d.column, d.code, d.message
        ));
    }
    let end = format!("/{}", class.name);
    let names: Vec<_> = reply.abc_blocks.iter().map(|b| b.name.clone()).collect();
    (reply.abc_blocks.into_iter())
        .find(|b| b.name.replace('.', "/").ends_with(&end))
        .map(|b| b.bytes)
        .ok_or_else(|| format!("{}.as: not among the ABC blocks {names:?}", class.name))
}
