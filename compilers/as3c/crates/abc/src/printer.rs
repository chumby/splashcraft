//! A port of ASC's `macromedia.abc.Printer` (run without `-c`/`-m`/`-l`), for comparing with
//! it. The Printer walks the scripts only, through `DefaultVisitor`, and never decodes method
//! bodies, so `-b` changes nothing and is not modelled.
//!
//! Java identity hash codes (`java.lang.Object@1b6d3586`) are printed as `@#`; compare with the
//! hashes normalized. Where the Printer would throw, the output stops at the same line and the
//! exception is returned.

use crate::jpool::{JErr, JPool, JResult, jcat};
use crate::model::*;

/// Printer output, and the exception that stopped it, if any.
pub fn print(abc: &AbcFile) -> (String, Option<String>) {
    let mut p = P { abc, jp: JPool::new(&abc.cpool), out: String::new() };
    let mut err = None;
    for s in &abc.scripts {
        p.out.push_str("<abc>\n");
        if let Err(JErr(e)) = p.traits(&s.traits) {
            err = Some(e);
            break;
        }
        p.out.push_str("</abc>\n");
    }
    (p.out, err)
}

struct P<'a> {
    abc: &'a AbcFile,
    jp: JPool<'a>,
    out: String,
}

fn opt_qname(q: &Option<crate::jpool::JQName>) -> String {
    match q {
        Some(q) => q.to_string(),
        None => "null".into(),
    }
}

impl P<'_> {
    fn line(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn traits(&mut self, ts: &[Trait]) -> JResult<()> {
        for t in ts {
            let md: &[u32] = if t.kind & trait_kind::FLAG_METADATA != 0 { &t.metadata } else { &[] };
            match t.data {
                TraitData::Slot { slot_id: _, type_name, value_index, value_kind } => {
                    let name = self.jp.get_qname(t.name)?;
                    let ty = self.jp.get_qname(type_name)?;
                    let value = self.jp.get(value_index, value_kind)?;
                    let tag = if t.tag() == trait_kind::SLOT { "var" } else { "const" };
                    let mut s = format!("<{tag} name='{}'", opt_qname(&name));
                    if let Some(ty) = &ty {
                        s.push_str(&format!(" type='{ty}'"));
                    }
                    s.push('>');
                    self.line(&s);
                    if let Some(v) = value {
                        self.line(&format!("<value>{}</value>", v.to_java_string()));
                    }
                    self.metadata(md)?;
                    self.line(&format!("</{tag}>"));
                }
                TraitData::Method { disp_id, method } => {
                    let name = self.jp.get_qname(t.name)?;
                    let tag = match t.tag() {
                        trait_kind::GETTER => "getter",
                        trait_kind::SETTER => "setter",
                        _ => "method",
                    };
                    self.line(&format!("<{tag} name='{}' dispID='{}' attr='{}'>", opt_qname(&name), disp_id as i32, t.kind >> 4));
                    self.method_info(method)?;
                    self.metadata(md)?;
                    self.line(&format!("</{tag}>"));
                }
                TraitData::Class { slot_id, class } => {
                    let name = self.jp.get_qname(t.name)?;
                    self.line(&format!("<class name='{}' slot='{}'>", opt_qname(&name), slot_id as i32));
                    self.class(class)?;
                    self.metadata(md)?;
                    self.line("</class>");
                }
                TraitData::Function { slot_id: _, method } => {
                    let name = self.jp.get_qname(t.name)?;
                    self.line(&format!("<function name='{}'>", opt_qname(&name)));
                    self.method_info(method)?;
                    self.metadata(md)?;
                    self.line("</function>");
                }
            }
        }
        Ok(())
    }

    fn index_err<T>(&self, index: u32, len: usize) -> JResult<T> {
        Err(JErr(format!("java.lang.ArrayIndexOutOfBoundsException: Index {} out of bounds for length {len}", index as i32)))
    }

    fn metadata(&mut self, md: &[u32]) -> JResult<()> {
        for &i in md {
            let Some(m) = self.abc.metadata.get(i as usize) else {
                return self.index_err(i, self.abc.metadata.len());
            };
            // DefaultVisitor.metadataInfo resolves every string before calling metadata().
            self.jp.get_string(m.name)?;
            for &(k, _) in &m.items {
                self.jp.get_string(k)?;
            }
            for &(_, v) in &m.items {
                self.jp.get_string(v)?;
            }
            self.line("<metadata/>");
        }
        Ok(())
    }

    fn method_info(&mut self, index: u32) -> JResult<()> {
        let Some(m) = self.abc.methods.get(index as usize) else {
            return self.index_err(index, self.abc.methods.len());
        };
        let ret = self.jp.get_qname(m.return_type)?;
        let native = self.jp.get_string(m.name)?;
        let mut params = Vec::new();
        for &p in &m.params {
            params.push(self.jp.get_qname(p)?);
        }
        if m.flags & method_flag::HAS_OPTIONAL != 0 {
            for &(v, k) in &m.optional {
                self.jp.get(v, k)?;
            }
        }
        let mut names = Vec::new();
        if m.flags & method_flag::HAS_PARAM_NAMES != 0 {
            for &n in &m.param_names {
                names.push(self.jp.get_string(n)?);
            }
        }
        let mut s = format!("<info name='{}' paramTypes='", jcat(&native));
        for p in &params {
            s.push_str(&opt_qname(p));
            s.push(' ');
        }
        s.push('\'');
        if let Some(r) = &ret {
            s.push_str(&format!(" returnType='{r}'"));
        }
        s.push_str(" paramNames='");
        for n in &names {
            s.push_str(&jcat(n));
            s.push(' ');
        }
        s.push_str("'/>");
        self.line(&s);
        Ok(())
    }

    fn class(&mut self, index: u32) -> JResult<()> {
        let (Some(inst), Some(cls)) = (self.abc.instances.get(index as usize), self.abc.classes.get(index as usize)) else {
            return self.index_err(index, self.abc.classes.len());
        };
        let name = self.jp.get_qname(inst.name)?;
        let sup = self.jp.get_qname(inst.super_name)?;
        for &i in &inst.interfaces {
            self.jp.get_multi_name(i)?;
        }
        let mut s = format!("<info type='{}'", opt_qname(&name));
        if let Some(sup) = &sup {
            s.push_str(&format!(" superType='{sup}'"));
        }
        s.push_str("/>");
        self.line(&s);
        self.line("<iinit>");
        self.method_info(inst.iinit)?;
        self.line("</iinit>");
        self.traits(&inst.traits)?;
        // startClass resolves the name again (classInfo prints nothing).
        self.jp.get_qname(inst.name)?;
        self.line("<cinit>");
        self.method_info(cls.cinit)?;
        self.line("</cinit>");
        self.traits(&cls.traits)
    }
}
