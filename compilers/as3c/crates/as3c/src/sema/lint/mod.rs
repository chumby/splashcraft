//! Port of ASC's `LintEvaluator` (warnings mode, `-warnings` / `-coach`): migration and
//! "probably not what you meant" warnings. Runs after ConstantEvaluator when there are no
//! errors, walks the program twice (the first walk only records facts on slots), and logs the
//! warnings at the end, ordered by file and line.

use std::collections::HashMap;

use super::Sema;
use super::constant::ConstNodeData;
use super::cx::{Diag, SavedCtx};
use super::flow::FlowAnalyzer;
use super::world::*;
use as3c_syntax::ast::*;

mod defs;
mod expr;
pub mod tables;

use tables::*;

/// `WarningRecord`.
#[derive(Debug, Clone)]
struct Rec {
    origin: String,
    input_id: i32,
    line: i32,
    col: i32,
    code: i32,
    args: [String; 3],
}

/// `LintDataRecord`, kept per slot (ASC hangs it on `Slot.embeddedData`).
#[derive(Debug, Clone, Copy, Default)]
struct LintData {
    has_return_value: bool,
    is_registered_for_event: bool,
    has_been_declared: bool,
}

/// One `unsupported*Map` entry: base type (null when the type is not defined) → warning code,
/// in insertion order; a later entry for the same type replaces the earlier one.
type TypeCodes = Vec<(Option<ObjId>, i32)>;

const GLOBAL_THIS: i32 = super::flow::GLOBAL_THIS;
const INSTANCE_THIS: i32 = super::flow::INSTANCE_THIS;
const ERROR_THIS: i32 = super::flow::ERROR_THIS;

/// The `LintEvaluator.typeDescriptors` table: (type index, package, name).
const TYPE_DESCRIPTORS: &[(i32, &str, &str)] = &[
    (kVoidType, "", "null"),
    (kObjectType, "", "Object"),
    (kFunctionType, "", "Function"),
    (kStringType, "", "String"),
    (kNumberType, "", "Number"),
    (kBooleanType, "", "Boolean"),
    (kArrayType, "", "Array"),
    (kDateType, "", "Date"),
    (kMathType, "", "Math"),
    (kErrorType, "", "Error"),
    (kRegExpType, "", "RegExp"),
    (kDisplayObjectType, "flash.display", "DisplayObject"),
    (kMovieClipType, "flash.display", "MovieClip"),
    (kTextFieldType, "flash.text", "TextField"),
    (kTextFormatType, "flash.text", "TextFormat"),
    (kMicrophoneType, "flash.media", "Microphone"),
    (kSimpleButtonType, "flash.display", "SimpleButton"),
    (kVideoType, "flash.media", "Video"),
    (kStyleSheetType, "flash.text", "StyleSheet"),
    (kSelectionType, "flash.obsolete", "SelectionType"),
    (kColorType, "flash.obsolete", "Color"),
    (kStageType, "flash.display", "Stage"),
    (kMouseType, "flash.ui", "Mouse"),
    (kKeyboardType, "flash.ui", "Keyboard"),
    (kSoundType, "flash.media", "Sound"),
    (kSystemType, "flash.system", "System"),
    (kXMLType, "", "XML"),
    (kXMLSocketType, "flash.net", "XMLSocket"),
    (kXMLListType, "", "XMLList"),
    (kQNameType, "", "QName"),
    (kLoadVarsType, "flash.net", "LoadVars"),
    (kCameraType, "flash.media", "Camera"),
    (kContextMenuType, "flash.ui", "ContextMenu"),
    (kContextMenuItemType, "flash.ui", "ContextMenuItem"),
    (kMovieClipLoaderType, "flash.obsolete", "MovieClipLoader"),
    (kNetStreamType, "flash.net", "NetStream"),
    (kAccessibilityType, "flash.accessibility", "Accessibility"),
    (kActivityEventType, "flash.events", "ActivityEvent"),
    (kByteArrayType, "flash.util", "ByteArray"),
    (kColorTransformType, "flash.geom", "ColorTransform"),
    (kDisplayObjectContainerType, "flash.display", "DisplayObjectContainer"),
    (kCustomActionsType, "macromedia.util", "CustomActions"),
    (kDataEventType, "flash.events", "DataEvent"),
    (kExternalInterfaceType, "flash.external", "ExternalInterface"),
    (kErrorEventType, "flash.events", "ErrorEvent"),
    (kEventType, "flash.events", "Event"),
    (kFocusEventType, "flash.events", "FocusEvent"),
    (kGraphicsType, "flash.display", "Graphics"),
    (kBitmapFilterType, "flash.filters", "BitmapFilter"),
    (kInteractiveObjectType, "flash.display", "InteractiveObject"),
    (kKeyboardEventType, "flash.events", "KeyboardEvent"),
    (kLoaderType, "flash.display", "Loader"),
    (kLoaderInfoType, "flash.display", "LoaderInfo"),
    (kLocalConnectionType, "flash.net", "LocalConnection"),
    (kContextMenuEventType, "flash.events", "ContextMenuEvent"),
    (kProductManagerType, "macromedia.util", "ProductManager"),
    (kPointType, "flash.geom", "Point"),
    (kProxyType, "flash.util", "Proxy"),
    (kProfilerType, "flash.profiler", ""),
    (kProgressEventType, "flash.events", "ProgressEvent"),
    (kRectangleType, "flash.geom", "Rectangle"),
    (kSoundTransformType, "flash.media", "SoundTransform"),
    (kSocketType, "flash.net", "Socket"),
    (kSharedObjectType, "flash.net", "SharedObject"),
    (kSpriteType, "flash.display", "Sprite"),
    (kIMEType, "flash.system", "IME"),
    (kSWFLoaderInfoType, "flash.display", "SWFLoaderInfo"),
    (kTextSnapshotType, "flash.text", "TextSnapshot"),
    (kURLLoaderType, "flash.net", "URLLoader"),
    (kURLStreamType, "flash.net", "URLStream"),
    (kURLRequestType, "flash.net", "URLRequest"),
    (kXMLDocumentType, "flash.xml", "XMLDocument"),
    (kXMLNodeType, "flash.xml", "XMLNode"),
    (kNetConnectionType, "flash.net", "NetConnection"),
    (kSyncEventType, "flash.events", "SyncEvent"),
    (kBitmapDataType, "flash.display", "BitmapData"),
    (kXMLUIType, "macromedia.util", "XMLUI"),
    (kFileReferenceListType, "flash.net", "FileReferenceList"),
    (kFileReferenceType, "flash.net", "FileReference"),
];

/// `hackIgnoreIdentifierMap`.
const TO_IGNORE: &[&str] = &["_global", "rest", "NaN", "arguments", "undefined"];

/// What ASC's `Object.toString()` prints for an ObjectValue that is not a type (the hash part
/// is an identity hash and differs between runs).
pub const OBJECT_TO_STRING: &str = "macromedia.asc.semantics.ObjectValue@0";

type LV = Option<ObjId>;

#[derive(Debug)]
pub struct LintEvaluator<'f> {
    pub fa: &'f mut FlowAnalyzer,
    cnd: &'f HashMap<NodeId, ConstNodeData>,
    /// Warning codes turned off (ASC reads them from `EnabledWarnings.xml`; none by default).
    disabled: &'f [i32],
    first_pass: bool,
    doing_method: bool,
    doing_class: bool,
    in_with: bool,
    body_has_return: bool,
    body_has_super: bool,
    expected_return_type: Option<ObjId>,
    base_type_context: Vec<LV>,
    base_ref_context: Vec<Option<RefId>>,
    this_contexts: Vec<i32>,
    current_function_ref: Vec<Option<RefId>>,
    open_namespaces: Vec<Option<NssId>>,
    initialized: bool,
    types: Vec<LV>,
    undefined_literal: LV,
    unsupported_props: HashMap<&'static str, TypeCodes>,
    unsupported_methods: HashMap<&'static str, TypeCodes>,
    unsupported_events: HashMap<&'static str, TypeCodes>,
    lint_data: HashMap<SlotIdx, LintData>,
    /// `pWarnings` flattened (records in logging order; duplicates are dropped when recorded).
    records: Vec<Rec>,
    in_include: HashMap<NodeId, bool>,
    include_prev: HashMap<NodeId, SavedCtx>,
}

impl<'f> LintEvaluator<'f> {
    pub fn new(s: &mut Sema, fa: &'f mut FlowAnalyzer, cnd: &'f HashMap<NodeId, ConstNodeData>, disabled: &'f [i32]) -> LintEvaluator<'f> {
        let nt = s.cx.no_type();
        LintEvaluator {
            fa,
            cnd,
            disabled,
            first_pass: false,
            doing_method: false,
            doing_class: false,
            in_with: false,
            body_has_return: false,
            body_has_super: false,
            expected_return_type: Some(nt),
            base_type_context: Vec::new(),
            base_ref_context: Vec::new(),
            this_contexts: Vec::new(),
            current_function_ref: Vec::new(),
            open_namespaces: Vec::new(),
            initialized: false,
            types: vec![None; kNumDefaultTypes as usize],
            undefined_literal: None,
            unsupported_props: HashMap::new(),
            unsupported_methods: HashMap::new(),
            unsupported_events: HashMap::new(),
            lint_data: HashMap::new(),
            records: Vec::new(),
            in_include: HashMap::new(),
            include_prev: HashMap::new(),
        }
    }

    fn cd(&self, n: NodeId) -> Option<&ConstNodeData> {
        self.cnd.get(&n)
    }

    /// `node.pos()`.
    fn pos(&self, s: &Sema, n: NodeId) -> i32 {
        if matches!(s.ast.kind(n), Kind::EmptyStatement) { 0 } else { s.ast.pos(n) as i32 }
    }

    /// `node.getPosition()`.
    fn gpos(&self, s: &Sema, n: NodeId) -> i32 {
        s.ast.raw_pos(n) as i32
    }

    fn abort(&self, s: &mut Sema) -> LV {
        s.cx.abort = true;
        None
    }

    fn name_of(&self, s: &Sema, r: RefId) -> String {
        s.cx.str(s.cx.r(r).name)
    }

    /// `TypeValue.name.toString()`.
    fn type_string(&self, s: &mut Sema, t: ObjId) -> String {
        s.cx.type_name_string(t)
    }

    /// `getSimpleTypeName` / `type.name.name`.
    fn simple_name(&self, s: &Sema, t: ObjId) -> String {
        match s.cx.td(t).qname.as_ref() {
            Some(q) => s.cx.str(q.name),
            None => String::new(),
        }
    }

    fn is_tv(&self, s: &Sema, v: LV) -> bool {
        v.map(|o| s.cx.is_type(o)).unwrap_or(false)
    }

    fn as_tv(&self, s: &Sema, v: LV) -> LV {
        v.filter(|&o| s.cx.is_type(o))
    }

    /// `slot.getType().getTypeValue()`; `Err` where ASC dereferences a null type.
    fn slot_tv(&self, s: &Sema, slot: SlotIdx) -> Result<LV, ()> {
        match s.cx.s(slot).ty {
            Some(t) => Ok(s.cx.ti(t).ty),
            None => Err(()),
        }
    }

    fn includes(&self, s: &mut Sema, t: ObjId, other: LV) -> bool {
        s.cx.type_includes(t, other)
    }

    fn ty(&self, i: i32) -> LV {
        self.types[i as usize]
    }

    // ---------------------------------------------------------------- slot lint data

    fn data(&mut self, slot: SlotIdx) -> &mut LintData {
        self.lint_data.entry(slot).or_default()
    }

    fn slot_has_return_value(&self, slot: Option<SlotIdx>) -> bool {
        slot.and_then(|s| self.lint_data.get(&s)).map(|d| d.has_return_value).unwrap_or(false)
    }

    fn slot_registered_for_event(&self, slot: Option<SlotIdx>) -> bool {
        slot.and_then(|s| self.lint_data.get(&s)).map(|d| d.is_registered_for_event).unwrap_or(false)
    }

    fn slot_already_declared(&self, slot: SlotIdx) -> bool {
        self.lint_data.get(&slot).map(|d| d.has_been_declared).unwrap_or(false)
    }

    // ---------------------------------------------------------------- warnings

    fn warn(&mut self, s: &mut Sema, pos: i32, code: i32) {
        self.warn3(s, pos, code, "", "", "");
    }

    fn warn1(&mut self, s: &mut Sema, pos: i32, code: i32, a: &str) {
        self.warn3(s, pos, code, a, "", "");
    }

    fn warn2(&mut self, s: &mut Sema, pos: i32, code: i32, a: &str, b: &str) {
        self.warn3(s, pos, code, a, b, "");
    }

    /// `warning(pos, input, code, arg1, arg2, arg3)`.
    fn warn3(&mut self, s: &mut Sema, pos: i32, code: i32, a: &str, b: &str, c: &str) {
        let cur = s.cx.cur;
        let Some(ctx) = s.cx.ctxs.get_mut(cur) else { return };
        if self.first_pass || self.disabled.contains(&code) || ignorable_file(&ctx.origin) || pos == 0 {
            return;
        }
        let Some(input) = ctx.input.as_mut() else { return };
        let line = input.line(pos.max(0)) as i32;
        let mut col = input.col(pos.max(0)) as i32;
        if col > 300 {
            col = 1;
        }
        let rec = Rec { origin: ctx.origin.clone(), input_id: ctx.input_id, line, col, code, args: [a.to_string(), b.to_string(), c.to_string()] };
        if self.records.iter().any(|t| t.code == code && t.col == rec.col && t.line == rec.line && t.args == rec.args && t.input_id == rec.input_id) {
            return;
        }
        self.records.push(rec);
    }

    /// `logWarnings` with `useSimpleLogWarnings`: one warning per record, by origin (Java string
    /// order) and line. ASC keeps the records of a line in a HashSet, so their order within a
    /// line is arbitrary; here it is the order they were found in.
    pub fn log_warnings(&mut self, s: &mut Sema) {
        let mut recs = std::mem::take(&mut self.records);
        recs.sort_by(|x, y| x.origin.encode_utf16().cmp(y.origin.encode_utf16()).then(x.line.cmp(&y.line)));
        for r in recs {
            let template = message(r.code + 1).unwrap_or("null");
            let args: Vec<&str> = r.args.iter().map(|a| a.as_str()).collect();
            let msg = as3c_syntax::diag::format_message(template, &args);
            s.cx.diags.push(Diag {
                origin: r.origin,
                line: r.line,
                col: r.col,
                code: r.code as u32,
                message: msg,
                warning: true,
                owner: s.cx.ctxs.get(s.cx.cur).and_then(|c| c.owner),
            });
        }
    }

    // ---------------------------------------------------------------- initialize

    fn initialize(&mut self, s: &mut Sema) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        let empty = s.cx.intern("");
        let vt = s.cx.void_type();
        self.undefined_literal = Some(s.cx.new_obj_value(empty, Some(vt)));
        for &(code, ns, name) in TYPE_DESCRIPTORS {
            let nsym = s.cx.intern(ns);
            let q = s.cx.get_namespace(nsym, NS_PUBLIC);
            let nm = s.cx.intern(name);
            let r = s.cx.new_ref(None, nm, Some(q), K_GET);
            let slot = s.cx.ref_slot_kind(r, K_GET);
            let t = match slot {
                Some(sl) => s.cx.slot_object_value(sl).filter(|&o| s.cx.is_type(o)),
                None => None,
            };
            self.types[code as usize] = t;
        }
        self.types[kVoidType as usize] = Some(s.cx.null_type());
        for (table, map) in [
            (UNSUPPORTED_PROPERTIES, &mut self.unsupported_props),
            (UNSUPPORTED_METHODS, &mut self.unsupported_methods),
            (UNSUPPORTED_EVENTS, &mut self.unsupported_events),
        ] {
            for &(code, bt, name) in table {
                let t = self.types[bt];
                let sub = map.entry(name).or_default();
                match sub.iter_mut().find(|(k, _)| *k == t) {
                    Some(e) => e.1 = code,
                    None => sub.push((t, code)),
                }
            }
        }
        let nt = s.cx.null_type();
        self.base_type_context.push(Some(nt));
        self.base_ref_context.push(None);
    }

    /// `warningConstantsMap.get(code)` as a warning argument.
    fn const_msg(&self, code: i32) -> &'static str {
        message(code).unwrap_or("null")
    }

    /// `searchType` adjusted for a static member access (`Class` base → the class itself).
    fn static_search_type(&self, s: &mut Sema, search: LV) -> LV {
        if let Some(st) = search
            && self.type_string(s, st) == "Class"
        {
            let br = self.base_ref_context.last().copied().flatten();
            let sl = br.and_then(|r| s.cx.ref_slot_kind(r, K_GET));
            let t = sl.and_then(|x| s.cx.slot_object_value(x)).filter(|&o| s.cx.is_type(o));
            return t.or(search);
        }
        search
    }

    // ---------------------------------------------------------------- deprecation

    /// `checkDeprecatedSlot`.
    fn check_deprecated_slot(&mut self, s: &mut Sema, n: NodeId, r: RefId, slot: SlotIdx) {
        let Some(md) = s.cx.s(slot).metadata.clone() else { return };
        for m in md {
            if s.cx.str(m.id) != "Deprecated" {
                continue;
            }
            let (mut since, mut message, mut replacement) = (None, None, None);
            for (k, v) in &m.values {
                let v = s.cx.str(*v);
                match k.map(|k| s.cx.str(k)) {
                    Some(k) if k == "message" => message = Some(v),
                    Some(k) if k == "replacement" => replacement = Some(v),
                    Some(k) if k == "since" => since = Some(v),
                    Some(_) => {}
                    None => message = Some(v),
                }
            }
            let name = self.name_of(s, r);
            let pos = self.gpos(s, n);
            let has = |x: &Option<String>| x.as_ref().map(|x| !x.is_empty()).unwrap_or(false);
            if has(&message) {
                self.warn1(s, pos, kWarning_DeprecatedMessage, message.as_deref().unwrap());
            } else if has(&replacement) {
                if has(&since) {
                    self.warn3(s, pos, kWarning_DeprecatedSince, &name, since.as_deref().unwrap(), replacement.as_deref().unwrap());
                } else {
                    self.warn2(s, pos, kWarning_DeprecatedUseReplacement, &name, replacement.as_deref().unwrap());
                }
            } else if has(&since) {
                self.warn2(s, pos, kWarning_DeprecatedSinceNoReplacement, &name, since.as_deref().unwrap());
            } else {
                self.warn1(s, pos, kWarning_Deprecated, &name);
            }
        }
    }

    // ---------------------------------------------------------------- dispatch

    pub fn eval(&mut self, s: &mut Sema, n: NodeId) -> LV {
        if s.cx.abort {
            return None;
        }
        match s.ast.kind(n).clone() {
            Kind::Identifier { .. } => match s.nodes.r(n) {
                Some(r) => {
                    let t = s.cx.ref_type(r);
                    s.cx.ti(t).ty
                }
                None => Some(s.cx.no_type()),
            },
            Kind::QualifiedIdentifier { qualifier, .. } => {
                if let Some(q) = qualifier {
                    self.eval(s, q);
                }
                Some(s.cx.void_type())
            }
            Kind::QualifiedExpression { qualifier, expr, .. } => {
                if let Some(q) = qualifier {
                    self.eval(s, q);
                }
                self.eval(s, expr);
                Some(s.cx.void_type())
            }
            Kind::Selector(sel) => self.selector(s, n, sel),
            Kind::MemberExpression { .. } => self.member_expression(s, n),
            Kind::This => self.this_expression(s),
            Kind::LiteralBoolean(_) => Some(s.cx.boolean_type()),
            Kind::LiteralNumber(_) => self.cd(n).and_then(|d| d.number_type),
            Kind::LiteralString { .. } => Some(s.cx.string_type()),
            Kind::LiteralNull => Some(s.cx.null_type()),
            Kind::LiteralRegExp(_) => Some(s.cx.regexp_type()),
            Kind::LiteralXml { list, .. } => {
                self.eval(s, list);
                Some(s.cx.xml_type())
            }
            Kind::LiteralObject { fields } => {
                if let Some(f) = fields {
                    self.eval(s, f);
                }
                Some(s.cx.no_type())
            }
            Kind::LiteralField { name, value } => {
                self.eval(s, name);
                self.eval(s, value);
                match s.nodes.r(n) {
                    Some(r) => {
                        let t = s.cx.ref_type(r);
                        s.cx.ti(t).ty
                    }
                    None => None,
                }
            }
            Kind::LiteralArray { elements } => {
                if let Some(e) = elements {
                    self.eval(s, e);
                }
                Some(s.cx.array_type())
            }
            Kind::LiteralVector { vector_type, elements } => {
                self.eval(s, vector_type);
                if let Some(e) = elements {
                    self.eval(s, e);
                }
                Some(s.cx.vector_type())
            }
            Kind::Unary { op, expr } => self.unary(s, n, op, expr),
            Kind::Binary { .. } => self.binary(s, n),
            Kind::Conditional { cond, then, els } => self.conditional(s, cond, then, els),
            Kind::ArgumentList { .. } => self.argument_list(s, n),
            Kind::List { items } => {
                let mut result = None;
                for item in items {
                    result = self.eval(s, item);
                }
                result
            }
            Kind::StatementList { .. } => self.statement_list(s, n),
            Kind::EmptyStatement | Kind::Break { .. } | Kind::Null => None,
            Kind::ExpressionStatement { expr, .. } => self.eval(s, expr),
            Kind::Labeled { statement, .. } => {
                self.eval(s, statement);
                None
            }
            Kind::If { .. } => self.if_statement(s, n),
            Kind::Switch { expr, statements } => {
                self.eval(s, expr);
                if let Some(st) = statements {
                    self.eval(s, st);
                }
                None
            }
            Kind::CaseLabel { label } => {
                if let Some(l) = label {
                    self.eval(s, l);
                }
                None
            }
            Kind::Do { stmt, expr } => {
                self.eval(s, expr);
                if let Some(st) = stmt {
                    self.eval(s, st);
                }
                None
            }
            Kind::While { .. } => self.while_statement(s, n),
            Kind::For { .. } => self.for_statement(s, n),
            Kind::With { .. } => self.with_statement(s, n),
            Kind::Continue { id } => {
                if let Some(i) = id {
                    self.eval(s, i);
                }
                None
            }
            Kind::Return { expr, .. } => self.return_statement(s, expr),
            Kind::Throw { expr } => match expr {
                Some(e) => self.eval(s, e),
                None => None,
            },
            Kind::Try { tryblock, catchlist, .. } => {
                self.eval(s, tryblock);
                if let Some(c) = catchlist {
                    self.eval(s, c);
                }
                None
            }
            Kind::CatchClause { parameter, statements } => {
                if let Some(p) = parameter {
                    self.eval(s, p);
                }
                if let Some(st) = statements {
                    self.eval(s, st);
                }
                None
            }
            Kind::FinallyClause { .. } => None,
            Kind::Super { expr } => self.super_expression(s, expr),
            Kind::SuperStatement { call } => {
                self.body_has_super = true;
                let sel = match *s.ast.kind(call) {
                    Kind::MemberExpression { selector, .. } => selector,
                    _ => call,
                };
                let args = match s.ast.kind(sel) {
                    Kind::Selector(Selector { kind: SelKind::Call { args, .. }, .. }) => *args,
                    _ => None,
                };
                if let Some(a) = args {
                    self.eval(s, a);
                }
                None
            }
            Kind::DefaultXmlNamespace { expr } => {
                self.eval(s, expr);
                Some(s.cx.void_type())
            }
            Kind::Error { .. } => None,
            Kind::AttributeList { items } => {
                for i in items {
                    if !matches!(s.ast.kind(i), Kind::Null) {
                        self.eval(s, i);
                    }
                }
                Some(s.cx.st.undefined_value)
            }
            Kind::VariableDefinition { list, .. } => {
                let saved = s.cx.cur;
                if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
                    s.cx.cur = c;
                }
                let v = self.eval(s, list);
                s.cx.cur = saved;
                v
            }
            Kind::VariableBinding { .. } => self.variable_binding(s, n),
            Kind::TypedIdentifier { .. } => Some(s.cx.void_type()),
            Kind::TypeExpression { expr, .. } => self.eval(s, expr),
            Kind::FunctionDefinition { binary: true, .. } => Some(s.cx.void_type()),
            Kind::FunctionDefinition { .. } => self.with_node_cx(s, n, Self::function_definition),
            Kind::FunctionCommon(_) => self.with_node_cx(s, n, Self::function_common),
            Kind::FunctionSignature { .. } => self.function_signature(s, n),
            Kind::Parameter { .. } => self.parameter(s, n),
            Kind::ParameterList { items } => {
                for p in items {
                    self.eval(s, p);
                }
                None
            }
            Kind::ClassDefinition { binary: true, .. } => Some(s.cx.void_type()),
            Kind::ClassDefinition { is_interface: true, .. } => {
                if self.doing_method || self.doing_class {
                    return None;
                }
                let implobj = s.cx.scope();
                let is_inst = s.cx.o(implobj).builder.map(|b| s.cx.b(b).is_instance()).unwrap_or(false);
                if !is_inst { self.with_node_cx(s, n, Self::class_definition) } else { None }
            }
            Kind::ClassDefinition { .. } => self.with_node_cx(s, n, Self::class_definition),
            Kind::NamespaceDefinition { is_config: true, .. } => None,
            Kind::NamespaceDefinition { .. } => self.namespace_definition(s, n),
            Kind::PackageDefinition { .. } => {
                let pd = self.fa.pkgs.get_mut(&n);
                if let Some(pd) = pd {
                    if !pd.in_this_pkg {
                        pd.in_this_pkg = true;
                        let un = pd.used_namespaces;
                        self.open_namespaces.push(Some(un));
                    } else {
                        pd.in_this_pkg = false;
                        self.open_namespaces.pop();
                    }
                }
                None
            }
            Kind::PackageName { .. } | Kind::PackageIdentifiers { .. } => Some(s.cx.void_type()),
            Kind::ImportDirective { .. } | Kind::UseDirective { .. } | Kind::MetaData { .. } | Kind::EmptyElement => None,
            Kind::IncludeDirective { .. } => self.include_directive(s, n),
            Kind::DocComment { .. } | Kind::Import { .. } | Kind::Pragma { .. } | Kind::UsePragma { .. } => Some(s.cx.void_type()),
            Kind::RestExpression { .. } => None,
            Kind::Program { .. } => self.with_node_cx(s, n, Self::program),
            Kind::BinaryProgram { .. } => Some(s.cx.void_type()),
            Kind::LoadRegister { ty, .. } => Some(self.synth_type(s, ty)),
            Kind::StoreRegister { expr, ty, .. } => {
                self.eval(s, expr);
                Some(self.synth_type(s, ty))
            }
            Kind::Register => Some(s.cx.no_type()),
            Kind::HasNext { .. } => Some(s.cx.no_type()),
            Kind::Coerce { expr, expected, .. } => self.coerce(s, n, expr, expected),
            Kind::FunctionName { .. } => None,
        }
    }

    /// Run `f` with the node's own context (`Context cx = node.cx`).
    fn with_node_cx(&mut self, s: &mut Sema, n: NodeId, f: fn(&mut Self, &mut Sema, NodeId) -> LV) -> LV {
        let saved = s.cx.cur;
        if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
            s.cx.cur = c;
        }
        let r = f(self, s, n);
        s.cx.cur = saved;
        r
    }

    /// The type of a synthetic register node (`node.type`, never null for the ones this parser
    /// makes).
    fn synth_type(&self, s: &mut Sema, t: SynthType) -> ObjId {
        match t {
            SynthType::Any => s.cx.no_type(),
            SynthType::Int => s.cx.int_type(),
        }
    }

    fn include_directive(&mut self, s: &mut Sema, n: NodeId) -> LV {
        let inside = self.in_include.get(&n).copied().unwrap_or(false);
        if !inside {
            self.in_include.insert(n, true);
            let saved = s.cx.save_context();
            self.include_prev.insert(n, saved);
            if let Some(c) = s.nodes.get(n).and_then(|d| d.cx) {
                s.cx.switch_to_context(c);
            }
        } else {
            self.in_include.insert(n, false);
            if let Some(p) = self.include_prev.remove(&n) {
                s.cx.switch_to_saved(p);
            }
        }
        None
    }
}

/// `ignorableFile`.
fn ignorable_file(origin: &str) -> bool {
    let sep = std::path::MAIN_SEPARATOR;
    origin.ends_with(&format!("{sep}playerglobal.as")) || origin.ends_with(&format!("{sep}Global.as"))
}

/// Java `String.trim()`.
fn java_trim(s: &[u16]) -> &[u16] {
    let mut a = 0;
    let mut b = s.len();
    while a < b && s[a] <= b' ' as u16 {
        a += 1;
    }
    while b > a && s[b - 1] <= b' ' as u16 {
        b -= 1;
    }
    &s[a..b]
}
