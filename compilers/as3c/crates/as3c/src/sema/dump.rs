//! Text dumps of the object model, in the format of a Java harness around ASC's (not in this
//! repository), to compare the two.

use std::fmt::Write;

use super::builder::BuilderKind;
use super::cx::Cx;
use super::nodes::Nodes;
use super::world::*;
use as3c_syntax::NodeId;
use as3c_syntax::ast::{Ast, Kind};

fn bool_s(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}

impl Cx {
    fn d_ns(&self, o: Option<ObjId>) -> String {
        match o {
            None => "null".into(),
            Some(o) => format!("'{}'/{}", self.str(self.o(o).name), self.o(o).ns_kind()),
        }
    }

    fn d_type_name(&mut self, t: ObjId) -> String {
        match self.td(t).qname.clone() {
            Some(q) => self.qname_string(&q),
            None => "null".into(),
        }
    }

    fn d_ti(&mut self, t: Option<TiId>) -> String {
        match t {
            None => "-".into(),
            Some(t) => {
                let n = match self.ti(t).ty {
                    Some(tv) => self.d_type_name(tv),
                    None => "null".into(),
                };
                format!("{}{}", n, if self.ti(t).is_nullable { "" } else { "!" })
            }
        }
    }

    fn d_val(&mut self, v: Option<Value>) -> String {
        match v {
            None => "-".into(),
            Some(Value::Ref(r)) => format!("ref:{}", self.str(self.r(r).name)),
            Some(Value::Obj(o)) => {
                if self.is_type(o) {
                    format!("type:{}", self.d_type_name(o))
                } else if self.o(o).is_namespace_value() {
                    format!("ns:{}", self.d_ns(Some(o)))
                } else {
                    let v = if self.o(o).has_value() { format!("'{}'", self.str(self.o(o).value)) } else { "-".into() };
                    let t = self.o(o).ty;
                    format!("obj:{}:{}", v, self.d_ti(t))
                }
            }
        }
    }

    fn builder_class(&self, b: Option<BuiId>) -> &'static str {
        match b.map(|b| &self.b(b).kind) {
            None => "-",
            Some(BuilderKind::Global { .. }) => "GlobalBuilder",
            Some(BuilderKind::Package) => "PackageBuilder",
            Some(BuilderKind::Class { .. }) => "ClassBuilder",
            Some(BuilderKind::Instance { .. }) => "InstanceBuilder",
            Some(BuilderKind::Activation) => "ActivationBuilder",
            Some(BuilderKind::Catch { .. }) => "CatchBuilder",
            Some(BuilderKind::Function) => "FunctionBuilder",
            Some(BuilderKind::With) => "WithBuilder",
            Some(BuilderKind::Import) => "ImportBuilder",
            Some(BuilderKind::Configuration) => "ConfigurationBuilder",
        }
    }

    /// One object: builder, names table, slots.
    pub fn dump_obj(&mut self, out: &mut String, label: &str, o: Option<ObjId>) {
        let _ = writeln!(out, "OBJ {label}");
        let Some(o) = o else { return };
        let b = self.o(o).builder;
        let (dynamic, fin) = b.map(|b| (self.b(b).is_dynamic, self.b(b).is_final)).unwrap_or((false, false));
        let t = self.o(o).ty;
        let tis = self.d_ti(t);
        let _ = writeln!(
            out,
            " builder={} var_count={} dyn={} final={} type={} proto={}",
            self.builder_class(b),
            self.o(o).var_count,
            bool_s(dynamic),
            bool_s(fin),
            tis,
            bool_s(self.o(o).proto.is_some())
        );
        if let Some(names) = self.o(o).names.clone() {
            for e in &names.entries {
                let _ = writeln!(out, " N {} {} {} {}", self.str(e.name), self.d_ns(Some(e.ns)), e.ty, e.slot);
            }
        }
        for si in self.o(o).slots.clone() {
            let s = self.s(si).clone();
            let mut l = format!(" S {} {}", s.id, if s.is_variable() { "var" } else { "method" });
            let _ = write!(l, " type={}", self.d_ti(s.ty));
            l.push_str(" types=");
            for t in s.types.clone().unwrap_or_default() {
                let _ = write!(l, "{},", self.d_ti(Some(t)));
            }
            l.push_str(if s.is_const() { " const" } else { "" });
            l.push_str(if s.is_final() { " final" } else { "" });
            l.push_str(if s.is_override() { " override" } else { "" });
            l.push_str(if s.is_imported() { " imported" } else { "" });
            l.push_str(if s.is_getter() { " getter" } else { "" });
            let _ = write!(l, " cs={} dk={} mid={} vi={}", s.call_sequence(), s.dispatch_kind(), s.method_id(), s.var_index());
            let _ = write!(l, " mn={}", self.str(s.method_name()));
            l.push_str(" ds=");
            if let Some(ds) = s.decl_styles() {
                for d in ds {
                    let _ = write!(l, "{d},");
                }
            }
            let _ = write!(l, " ic={} ik={}", s.implies(K_EMPTY), s.implies(K_NEW));
            let _ = write!(l, " v={}", self.d_val(s.raw_value()));
            let _ = write!(l, " md={}", s.metadata.as_ref().map(|m| m.len()).unwrap_or(0));
            let _ = writeln!(out, "{l}");
        }
    }

    /// A class from AbcParser and its nested classes.
    pub fn dump_class(&mut self, out: &mut String, ast: &Ast, nodes: &Nodes, c: NodeId) {
        let cd = nodes.class_ref(c).cloned().unwrap_or_default();
        let cframe = cd.cframe.unwrap();
        let n = self.d_type_name(cframe);
        let base = match self.td(cframe).baseclass {
            Some(b) => self.d_type_name(b),
            None => "-".into(),
        };
        let baseref = match cd.baseref {
            Some(r) => self.str(self.r(r).name),
            None => "-".into(),
        };
        let ifaces = match ast.kind(c) {
            Kind::ClassDefinition { interfaces: Some(l), .. } => ast.list_items(*l).len(),
            _ => 0,
        };
        let _ = writeln!(out, "CLASS {} base={} baseref={} iface={} ifaces={}", n, base, baseref, bool_s(self.is_interface(cframe)), ifaces);
        self.dump_obj(out, &format!("cframe {n}"), Some(cframe));
        self.dump_obj(out, &format!("iframe {n}"), cd.iframe);
    }
}
