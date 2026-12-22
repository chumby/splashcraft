//! Text fields.

use crate::*;

impl Server {
    pub(crate) fn tool_text(&mut self, args: &Value) -> ToolResult {
        use ide_command::text as T;
        let fonts = self.fonts.clone();
        let measure = move |t: &ide_model::Text| match &fonts {
            Some(f) => {
                let (width, height) =
                    ide_render::text::measure(t, f, ide_render::text::Platform::Windows);
                T::Measure { width, height }
            }
            None => {
                let cs = T::chars(t);
                T::Measure {
                    width: cs.len() as f64 * 6.0,
                    height: 12.0,
                }
            }
        };
        let st = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_owned);
        let num = |k: &str| args.get(k).and_then(Value::as_f64);
        let flag = |k: &str| args.get(k).and_then(Value::as_bool);
        let set = |a: &mut ide_model::element::TextAttrs| {
            if let Some(v) = st("face") {
                a.face = Some(v);
            }
            if let Some(v) = num("size") {
                a.size = Some(v);
            }
            if let Some(v) = st("color") {
                a.fill_color = Some(v.to_uppercase());
            }
            if let Some(v) = st("alignment") {
                a.alignment = Some(v);
            }
            if let Some(v) = num("letter_spacing") {
                a.letter_spacing = Some(v);
            }
            if let Some(v) = num("line_spacing") {
                a.line_spacing = Some(v);
            }
            if let Some(v) = num("indent") {
                a.indent = Some(v);
            }
            if let Some(v) = num("left_margin") {
                a.left_margin = Some(v);
            }
            if let Some(v) = num("right_margin") {
                a.right_margin = Some(v);
            }
            if let Some(v) = flag("auto_kern") {
                a.auto_kern = Some(v);
            }
        };
        let set_field = |f: &mut T::Field| {
            if let Some(k) = st("kind") {
                f.kind = match k.as_str() {
                    "dynamic" => T::Kind::Dynamic,
                    "input" => T::Kind::Input,
                    _ => T::Kind::Static,
                };
            }
            if let Some(v) = st("name") {
                f.name = (!v.is_empty()).then_some(v);
            }
            if let Some(v) = st("line_type") {
                f.line_type = v;
            }
            if let Some(v) = flag("selectable") {
                f.selectable = v;
            }
            if let Some(v) = flag("html") {
                f.html = v;
            }
            if let Some(v) = flag("scrollable") {
                f.scrollable = v;
            }
            if let Some(v) = flag("border") {
                f.border = v;
            }
            if let Some(v) = st("render_mode") {
                f.render_mode = (!v.is_empty()).then_some(v);
            }
            if let Some(v) = args.get("max_chars").and_then(Value::as_u64) {
                f.max_chars = (v > 0).then_some(v as u32);
            }
        };
        let doc = self.doc()?;
        let op = st("op").unwrap_or_default();
        let (label, cmd) = if op == "new" {
            let mut attrs = ide_model::element::TextAttrs {
                face: Some("Times New Roman".into()),
                size: Some(12.0),
                fill_color: Some("#000000".into()),
                ..Default::default()
            };
            set(&mut attrs);
            let mut field = T::Field::default();
            set_field(&mut field);
            let at = (num("x").unwrap_or(0.0), num("y").unwrap_or(0.0));
            let text = st("text").unwrap_or_default();
            let (c, _) = T::new_text(
                doc,
                &frame_path(args)?,
                T::Place {
                    at,
                    width: num("width"),
                },
                &field,
                &attrs,
                &text,
                &measure,
            )
            .map_err(|e| e.to_string())?;
            ("New Text", c)
        } else {
            let path = element_path(args)?;
            let Some(ide_model::PageElement::Text(t)) = ide_command::element(doc, &path) else {
                return Err("not a text field".into());
            };
            let n = T::chars(t).len();
            let from = args
                .get("from")
                .and_then(Value::as_u64)
                .map_or(0, |v| v as usize);
            let to = args
                .get("to")
                .and_then(Value::as_u64)
                .map_or(n, |v| v as usize);
            let mut t = match op.as_str() {
                "edit" => T::replace(t, from, to, &st("text").unwrap_or_default()),
                "attrs" => T::set_attrs(t, from, to, &set),
                "field" => {
                    let mut f = T::Field::of(t);
                    set_field(&mut f);
                    let mut t = t.clone();
                    f.apply(&mut t);
                    t
                }
                o => return Err(format!("unknown op {o:?}")),
            };
            let m = measure(&t);
            T::fit(&mut t, m);
            (
                "Text",
                ide_command::Command::Replace {
                    path,
                    element: Box::new(ide_model::PageElement::Text(t)),
                },
            )
        };
        self.edit(label, cmd)?;
        Ok(text("done".to_owned()))
    }
}
