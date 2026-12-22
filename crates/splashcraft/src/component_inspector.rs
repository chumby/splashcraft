//! Window ▸ Component Inspector's Bindings and Schema tabs, as legacy 5.5 has them (its screenshots
//! `ci*.png`): the selected component instance's bindings to other components' fields or constants,
//! with their direction and formatter, and its schema (the fields others can bind to, with data
//! type, validation, kind, formatter, encoder, default and storage type). The documents' forms and
//! the published code are `ide_command::databinding`'s.

use crate::modal::{DialogButton as _, ShowModal as _};
use ide_command::databinding::{
    self as db, Binding, Component, DATA_TYPES, Def, Direction, ENCODERS, End, FORMATTERS, Field,
    Filter, KINDS, Location, SceneComponent,
};

use crate::session::Session;

/// The tab shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Parameters,
    Bindings,
    Schema,
}

/// What a settings dialog edits.
#[derive(Debug, Clone, PartialEq)]
enum OptionsOf {
    /// A binding's formatter (its index in the scene's list).
    Binding(usize),
    /// A field's validation (the data type's settings); fields by their path.
    Validation(Vec<usize>),
    /// A field's formatter.
    Formatter(Vec<usize>),
    /// A field's encoder.
    Encoder(Vec<usize>),
}

#[derive(Debug, Clone)]
enum Dialog {
    /// Add Binding: the field chosen (its path in the schema), and a path expression.
    AddBinding {
        field: Option<Vec<usize>>,
        use_path: bool,
        path: String,
    },
    /// Bound To for binding `binding` (`None`: the binding being added).
    BoundTo {
        binding: Option<usize>,
        component: Option<String>,
        /// The field chosen, by its path in that component's schema.
        field: Option<Vec<usize>>,
        use_path: bool,
        path: String,
        use_constant: bool,
        constant: String,
    },
    /// A formatter's, encoder's or data type's settings.
    Options {
        of: OptionsOf,
        title: String,
        def: &'static Def,
        values: Vec<(String, String)>,
    },
}

/// The Component Inspector's state.
#[derive(Debug, Default)]
pub struct State {
    pub tab: Tab,
    /// The binding selected (its index in the scene's list), with the instance it was
    /// selected for.
    binding: Option<(String, usize)>,
    /// That binding as last seen: its index, how many there were, and the binding.
    seen: Option<(usize, usize, Binding)>,
    /// The schema field selected (its path: top-level index, then nested ones), with the
    /// instance it was selected for.
    field: Option<(String, Vec<usize>)>,
    /// Schema fields whose nested fields are hidden (instance, path).
    collapsed: Vec<(String, Vec<usize>)>,
    /// A binding added but not yet bound to anything (legacy 5.5 lists it with "bound to" empty; it
    /// is saved once Bound To chooses the other end).
    pending: Option<(String, Binding)>,
    dialog: Option<Dialog>,
    /// The schema's fields as last seen, with their instance.
    seen_fields: Option<(String, Vec<Field>)>,
}

/// What the inspector asks for.
pub enum Change {
    /// The selected instance's schema, as one History step named so.
    Schema(Component, &'static str),
    /// The current scene's bindings, as one History step named so.
    Bindings(Vec<Binding>, &'static str),
    /// Import XML Schema on top-level field `i`: the sample file is to be chosen.
    ImportSchema(usize),
    /// Help on Component: SplashCraft Help at its components section.
    Help,
}

const EMPTY: &str = "<empty>";

impl State {
    /// The selected binding found again in the scene's `list` after bindings came or went
    /// (Undo, a script): the same one, or the one changed in its place, else none.
    fn follow(&mut self, list: &[Binding]) {
        if let (Some((_, i)), Some((at, n, b))) = (&mut self.binding, &self.seen)
            && at == i
            && list.get(*i) != Some(b)
        {
            match list.iter().position(|x| x == b) {
                Some(j) => *i = j,
                None if list.len() == *n => {}
                None => self.binding = None,
            }
        }
        if self.binding.as_ref().is_some_and(|b| b.1 >= list.len()) {
            self.binding = None;
        }
        self.seen = self
            .binding
            .as_ref()
            .map(|b| (b.1, list.len(), list[b.1].clone()));
    }

    /// The selected field and the closed ones found again in instance `id`'s schema `fields` after
    /// it changed (Remove, Undo, a script). On another instance the first is selected, as in legacy
    /// 5.5.
    fn follow_fields(&mut self, id: &str, fields: &[Field]) {
        match self.seen_fields.take() {
            Some((was, old)) if was == id => {
                if old != fields {
                    self.field = (self.field.take())
                        .and_then(|(i, p)| Some((i, moved_path(&old, fields, &p)?)));
                    self.collapsed = std::mem::take(&mut self.collapsed)
                        .into_iter()
                        .filter_map(|(i, p)| {
                            let p = if i == id {
                                moved_path(&old, fields, &p)?
                            } else {
                                p
                            };
                            Some((i, p))
                        })
                        .collect();
                }
            }
            _ => self.field = (!fields.is_empty()).then(|| (id.to_owned(), vec![0])),
        }
        self.seen_fields = Some((id.to_owned(), fields.to_vec()));
    }

    /// The Bindings and Schema tabs and their dialogs, for the selected instance at `path`
    /// (its schema `c`, `uniqueID` `id`).
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        s: &Session,
        c: &Component,
        id: &str,
    ) -> Option<Change> {
        if self.binding.as_ref().is_some_and(|(i, _)| i != id) {
            self.binding = None;
        }
        self.follow_fields(id, &c.fields);
        if self.pending.as_ref().is_some_and(|(i, _)| i != id) {
            self.pending = None;
        }
        let scene = s.binding_scene();
        let list = scene
            .map(|sc| db::scene_bindings(&s.doc, sc))
            .unwrap_or_default();
        self.follow(&list);
        let comps = scene
            .map(|sc| db::scene_components(&s.doc, sc))
            .unwrap_or_default();
        let mut out = match self.tab {
            Tab::Bindings => self.bindings_tab(ui, scene.is_some(), c, id, &list, &comps),
            Tab::Schema => self.schema_tab(ui, crate::kept::owner(s), c, id),
            Tab::Parameters => None,
        };
        if let Some(o) = self.dialogs(ui.ctx(), s, c, id, &list, &comps) {
            out = Some(o);
        }
        out
    }

    /// The panel menu (legacy 5.5's: Help on Component; Add Binding, Remove Binding; Add Property,
    /// Add Field, Remove Field/Property, Import XML Schema). `selected`: a component instance is
    /// selected.
    pub fn menu(
        &mut self,
        ui: &mut egui::Ui,
        s: &Session,
        target: Option<(&Component, &str)>,
        selected: bool,
    ) -> Option<Change> {
        let mut out = None;
        crate::icons::menu_button(ui, crate::icons::Icon::PanelMenu, "Panel menu", |ui| {
            // Legacy 5.5's opens its help's start page, only with a component selected;
            // SplashCraft's opens its Help at the components section.
            if ui
                .add_enabled(selected, egui::Button::new("Help on Component"))
                .clicked()
            {
                out = Some(Change::Help);
                ui.close();
            }
            ui.separator();
            let on = target.is_some() && s.binding_scene().is_some();
            if ui
                .add_enabled(on, egui::Button::new("Add Binding"))
                .clicked()
            {
                self.tab = Tab::Bindings;
                self.open_add_binding();
                ui.close();
            }
            let sel = self.binding.as_ref().map(|b| b.1);
            if ui
                .add_enabled(
                    on && (sel.is_some() || self.pending.is_some()),
                    egui::Button::new("Remove Binding"),
                )
                .clicked()
            {
                if target.is_some() {
                    out = self.remove_binding(s);
                }
                ui.close();
            }
            ui.separator();
            if ui
                .add_enabled(target.is_some(), egui::Button::new("Add Property"))
                .clicked()
            {
                if let Some((c, id)) = target {
                    self.tab = Tab::Schema;
                    out = Some(self.add_field(c, id));
                }
                ui.close();
            }
            let fsel = self.field.as_ref().map(|f| f.1.clone());
            let (can_nest, can_import) = match (target, &fsel) {
                (Some((c, _)), Some(p)) => (can_add_under(c, p), p.len() == 1),
                _ => (false, false),
            };
            if ui
                .add_enabled(can_nest, egui::Button::new("Add Field"))
                .clicked()
            {
                if let (Some((c, id)), Some(p)) = (target, &fsel) {
                    self.tab = Tab::Schema;
                    out = self.add_nested(c, id, p);
                }
                ui.close();
            }
            if ui
                .add_enabled(
                    target.is_some() && fsel.is_some(),
                    egui::Button::new("Remove Field/Property"),
                )
                .clicked()
            {
                if let (Some((c, _)), Some(p)) = (target, &fsel) {
                    out = Some(self.remove_field(c, p));
                }
                ui.close();
            }
            if ui
                .add_enabled(can_import, egui::Button::new("Import XML Schema"))
                .clicked()
            {
                if let Some(p) = &fsel {
                    self.tab = Tab::Schema;
                    out = Some(Change::ImportSchema(p[0]));
                }
                ui.close();
            }
        });
        out
    }

    fn open_add_binding(&mut self) {
        self.dialog = Some(Dialog::AddBinding {
            field: None,
            use_path: false,
            path: String::new(),
        });
    }

    fn remove_binding(&mut self, s: &Session) -> Option<Change> {
        if self.pending.take().is_some() {
            return None;
        }
        let (_, i) = self.binding.take()?;
        let mut list = db::scene_bindings(&s.doc, s.binding_scene()?);
        if i < list.len() {
            list.remove(i);
            return Some(Change::Bindings(list, "Remove Binding"));
        }
        None
    }

    fn add_field(&mut self, c: &Component, id: &str) -> Change {
        let mut c = c.clone();
        c.fields.push(db::new_field(&c));
        self.field = Some((id.to_owned(), vec![c.fields.len() - 1]));
        Change::Schema(c, "Add Property")
    }

    /// Add Field: a field under the one at `path` (selected, and shown).
    fn add_nested(&mut self, c: &Component, id: &str, path: &[usize]) -> Option<Change> {
        let mut c = c.clone();
        let parent = c.field_at_mut(path)?;
        let f = db::new_nested_field(parent);
        parent.schema.fields.push(f);
        let mut p = path.to_vec();
        p.push(parent.schema.fields.len() - 1);
        self.collapsed.retain(|(i, x)| !(i == id && x == path));
        self.field = Some((id.to_owned(), p));
        Some(Change::Schema(c, "Add Field"))
    }

    fn remove_field(&mut self, c: &Component, path: &[usize]) -> Change {
        let mut c = c.clone();
        match path {
            [i] if *i < c.fields.len() => {
                let name = c.fields.remove(*i).name;
                c.events.retain(|(k, _)| *k != name);
            }
            [parent @ .., i] => {
                if let Some(f) = c.field_at_mut(parent)
                    && *i < f.schema.fields.len()
                {
                    f.schema.fields.remove(*i);
                }
            }
            [] => {}
        }
        self.field = None;
        Change::Schema(c, "Remove Field/Property")
    }

    /// The schema's fields as a tree, nested ones indented under a disclosure triangle.
    fn field_rows(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        fields: &[Field],
        prefix: &mut Vec<usize>,
    ) {
        for (i, f) in fields.iter().enumerate() {
            prefix.push(i);
            let depth = prefix.len() - 1;
            let shut = self.collapsed.iter().any(|(x, p)| x == id && p == prefix);
            ui.horizontal(|ui| {
                ui.add_space(depth as f32 * 16.0);
                if f.schema.fields.is_empty() {
                    ui.add_space(14.0);
                } else if ui
                    .add(egui::Label::new(if shut { "▶" } else { "▼" }).sense(egui::Sense::click()))
                    .clicked()
                {
                    if shut {
                        self.collapsed.retain(|(x, p)| !(x == id && p == prefix));
                    } else {
                        self.collapsed.push((id.to_owned(), prefix.clone()));
                    }
                }
                let sel = self.field.as_ref().is_some_and(|x| x.1 == *prefix);
                if ui.selectable_label(sel, field_label(f)).clicked() {
                    self.field = Some((id.to_owned(), prefix.clone()));
                }
            });
            if !shut {
                self.field_rows(ui, id, &f.schema.fields, prefix);
            }
            prefix.pop();
        }
    }

    fn bindings_tab(
        &mut self,
        ui: &mut egui::Ui,
        on_scene: bool,
        c: &Component,
        id: &str,
        list: &[Binding],
        comps: &[SceneComponent],
    ) -> Option<Change> {
        use crate::icons::{Icon, small_button};
        let mut out = None;
        if !on_scene {
            ui.weak("Bindings belong to scenes: edit a scene to bind its components.");
            return None;
        }
        ui.horizontal(|ui| {
            if small_button(ui, Icon::Plus, false, true)
                .on_hover_text("Add Binding")
                .clicked()
            {
                self.open_add_binding();
            }
            let any = self.binding.is_some() || self.pending.is_some();
            if small_button(ui, Icon::Minus, false, any)
                .on_hover_text("Remove Binding")
                .clicked()
            {
                self.pending = None;
                if let Some((_, i)) = self.binding.take()
                    && i < list.len()
                {
                    let mut l = list.to_vec();
                    l.remove(i);
                    out = Some(Change::Bindings(l, "Remove Binding"));
                }
            }
        });
        // The bindings this instance takes part in, each named by its own property.
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_height(60.0);
            ui.set_width(ui.available_width());
            for (i, b) in list.iter().enumerate() {
                let Some((mine, _)) = b.ends_at(id) else {
                    continue;
                };
                // A nested field's end: its names dotted (`value.root.dec`).
                let label = mine.dotted();
                let sel = self.binding.as_ref().is_some_and(|x| x.1 == i) && self.pending.is_none();
                if ui.selectable_label(sel, label).clicked() {
                    self.binding = Some((id.to_owned(), i));
                    self.pending = None;
                }
            }
            if let Some((_, b)) = &self.pending
                && let Some((mine, _)) = b.ends_at(id)
            {
                let _ = ui.selectable_label(true, mine.dotted());
            }
        });
        // The selected binding's settings.
        let pending = self.pending.as_ref().map(|p| p.1.clone());
        let chosen = match (&pending, &self.binding) {
            (Some(b), _) => Some((None, b.clone())),
            (None, Some((_, i))) => list.get(*i).map(|b| (Some(*i), b.clone())),
            _ => None,
        };
        egui::Grid::new("ci-binding")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Name").weak());
                ui.label(egui::RichText::new("Value").weak());
                ui.end_row();
                let Some((index, b)) = chosen else {
                    for n in ["direction", "bound to", "formatter", "formatter options"] {
                        ui.label(n);
                        ui.weak(EMPTY);
                        ui.end_row();
                    }
                    return;
                };
                let save = |b: Binding, label: &'static str| -> Change {
                    let mut l = list.to_vec();
                    match index {
                        Some(i) => l[i] = b,
                        None => l.push(b),
                    }
                    Change::Bindings(l, label)
                };
                ui.label("direction");
                let d = b.direction(id);
                egui::ComboBox::from_id_salt("ci-direction")
                    .selected_text(d.label())
                    .show_ui(ui, |ui| {
                        for x in Direction::ALL {
                            if ui.selectable_label(x == d, x.label()).clicked() && x != d {
                                let mut nb = b.clone();
                                nb.set_direction(id, x);
                                match index {
                                    Some(_) => out = Some(save(nb, "Binding Direction")),
                                    None => self.pending = Some((id.to_owned(), nb)),
                                }
                            }
                        }
                    });
                ui.end_row();
                ui.label("bound to");
                ui.horizontal(|ui| {
                    let other = b.ends_at(id).map(|(_, o)| o.clone());
                    let text = match (&other, index) {
                        (_, None) => String::new(),
                        (Some(o), _) => db::end_label(o, comps),
                        (None, _) => String::new(),
                    };
                    ui.label(text);
                    if small_button(ui, Icon::Zoom, false, true)
                        .on_hover_text("Bound To")
                        .clicked()
                    {
                        self.dialog = Some(bound_to(
                            index,
                            other.as_ref().filter(|_| index.is_some()),
                            comps,
                        ));
                    }
                });
                ui.end_row();
                ui.label("formatter");
                let name = b
                    .formatter
                    .as_ref()
                    .map_or("none", |f| f.name.as_str())
                    .to_owned();
                egui::ComboBox::from_id_salt("ci-formatter")
                    .selected_text(&name)
                    .show_ui(ui, |ui| {
                        let mut pick = None;
                        if ui.selectable_label(name == "none", "none").clicked() && name != "none" {
                            pick = Some(None);
                        }
                        for f in FORMATTERS {
                            if ui.selectable_label(name == f.name, f.name).clicked()
                                && name != f.name
                            {
                                pick = Some(Some(Filter::of(f)));
                            }
                        }
                        if let Some(f) = pick {
                            let mut nb = b.clone();
                            nb.formatter = f;
                            match index {
                                Some(_) => out = Some(save(nb, "Binding Formatter")),
                                None => self.pending = Some((id.to_owned(), nb)),
                            }
                        }
                    });
                ui.end_row();
                ui.label("formatter options");
                ui.horizontal(|ui| {
                    let def = b
                        .formatter
                        .as_ref()
                        .and_then(|f| db::find(FORMATTERS, &f.name))
                        .filter(|d| !d.props.is_empty());
                    match (&b.formatter, def) {
                        (Some(f), Some(d)) => {
                            ui.label(f.summary());
                            if let Some(i) = index
                                && small_button(ui, Icon::Zoom, false, true).clicked()
                            {
                                self.dialog = Some(Dialog::Options {
                                    of: OptionsOf::Binding(i),
                                    title: d.title.unwrap_or(d.name).to_owned(),
                                    def: d,
                                    values: f.props.clone(),
                                });
                            }
                        }
                        _ => {
                            ui.weak(EMPTY);
                        }
                    }
                });
                ui.end_row();
            });
        let _ = c;
        out
    }

    fn schema_tab(
        &mut self,
        ui: &mut egui::Ui,
        owner: egui::Id,
        c: &Component,
        id: &str,
    ) -> Option<Change> {
        use crate::icons::{Icon, small_button};
        let mut out = None;
        ui.horizontal(|ui| {
            if small_button(ui, Icon::Plus, false, true)
                .on_hover_text("Add a component property")
                .clicked()
            {
                out = Some(self.add_field(c, id));
            }
            // Add Field: under the selected field, unless it is stored as an attribute; Import XML
            // Schema: on a top-level field.
            let sel = self.field.as_ref().map(|f| f.1.clone());
            let nest = sel.as_ref().is_some_and(|p| can_add_under(c, p));
            if small_button(ui, Icon::AddNested, false, nest)
                .on_hover_text("Add a field under the selected field")
                .clicked()
                && let Some(p) = &sel
            {
                out = self.add_nested(c, id, p);
            }
            if small_button(ui, Icon::Minus, false, sel.is_some())
                .on_hover_text("Delete the selected field or property")
                .clicked()
                && let Some(p) = &sel
            {
                out = Some(self.remove_field(c, p));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let top = sel.as_ref().is_some_and(|p| p.len() == 1);
                if small_button(ui, Icon::ArrowDown, false, top)
                    .on_hover_text("Import a schema from a sample XML file")
                    .clicked()
                    && let Some(p) = &sel
                {
                    out = Some(Change::ImportSchema(p[0]));
                }
            });
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_height(60.0);
            ui.set_width(ui.available_width());
            self.field_rows(ui, id, &c.fields, &mut Vec::new());
        });
        let Some(path) = self
            .field
            .as_ref()
            .map(|f| f.1.clone())
            .filter(|p| c.field_at(p).is_some())
        else {
            return out;
        };
        let i = path.clone();
        // A field's text, reported once when its edit ends.
        let text = |ui: &mut egui::Ui, what: &str, value: &str| {
            let of = owner.with(("ci", what, id, &path));
            crate::kept::text(ui, of, value, "", |t| t.desired_width(f32::INFINITY))
        };
        let f = c.field_at(&path).expect("checked").clone();
        let set = |f2: Field, label: &'static str| -> Change {
            let mut c2 = c.clone();
            if f2.name != f.name && path.len() == 1 {
                for e in &mut c2.events {
                    if e.0 == f.name {
                        e.0 = f2.name.clone();
                    }
                }
                c2.events.sort();
            }
            if let Some(x) = c2.field_at_mut(&path) {
                *x = f2;
            }
            Change::Schema(c2, label)
        };
        egui::Grid::new("ci-schema")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Name").weak());
                ui.label(egui::RichText::new("Value").weak());
                ui.end_row();
                ui.label("field name");
                if let Some(t) = text(ui, "name", &f.name)
                    && !t.is_empty()
                    && !c.siblings(&path).iter().any(|x| x.name == t)
                {
                    let mut f2 = f.clone();
                    f2.name = t;
                    out = Some(set(f2, "Field Name"));
                }
                ui.end_row();
                ui.label("data type");
                egui::ComboBox::from_id_salt("ci-dtype")
                    .selected_text(type_label(&f.schema.type_name))
                    .show_ui(ui, |ui| {
                        for d in DATA_TYPES {
                            if ui
                                .selectable_label(f.schema.type_name == d.name, d.name)
                                .clicked()
                                && f.schema.type_name != d.name
                            {
                                let mut f2 = f.clone();
                                f2.schema.set_type(d);
                                out = Some(set(f2, "Data Type"));
                            }
                        }
                    });
                ui.end_row();
                ui.label("validation options");
                ui.horizontal(|ui| {
                    ui.label(db::summary(&f.schema.validation()));
                    if let Some(d) =
                        db::find(DATA_TYPES, &f.schema.type_name).filter(|d| !d.props.is_empty())
                        && small_button(ui, Icon::Zoom, false, true).clicked()
                    {
                        self.dialog = Some(Dialog::Options {
                            of: OptionsOf::Validation(i.clone()),
                            title: d.title.unwrap_or(d.name).to_owned(),
                            def: d,
                            values: f.schema.validation(),
                        });
                    }
                });
                ui.end_row();
                for (label, flag) in [("required", 0), ("read only", 1)] {
                    ui.label(label);
                    let v = if flag == 0 {
                        f.schema.required
                    } else {
                        f.schema.readonly
                    };
                    egui::ComboBox::from_id_salt(("ci-flag", flag))
                        .selected_text(v.to_string())
                        .show_ui(ui, |ui| {
                            for x in [false, true] {
                                if ui.selectable_label(v == x, x.to_string()).clicked() && v != x {
                                    let mut f2 = f.clone();
                                    if flag == 0 {
                                        f2.schema.required = x;
                                    } else {
                                        f2.schema.readonly = x;
                                        if x {
                                            f2.schema.writeonly = false;
                                        }
                                    }
                                    out = Some(set(
                                        f2,
                                        if flag == 0 { "Required" } else { "Read Only" },
                                    ));
                                }
                            }
                        });
                    ui.end_row();
                }
                // kind, formatter, encoder: menus with =none, and their options.
                for (label, defs, which) in [
                    ("kind", KINDS, 0u8),
                    ("formatter", FORMATTERS, 1),
                    ("encoder", ENCODERS, 2),
                ] {
                    let cur = match which {
                        0 => &f.schema.kind,
                        1 => &f.schema.formatter,
                        _ => &f.schema.encoder,
                    };
                    let name = cur.as_ref().map_or("=none", |x| x.name.as_str()).to_owned();
                    ui.label(label);
                    egui::ComboBox::from_id_salt(("ci-filter", which))
                        .selected_text(&name)
                        .show_ui(ui, |ui| {
                            let mut pick = None;
                            if ui.selectable_label(name == "=none", "=none").clicked()
                                && name != "=none"
                            {
                                pick = Some(None);
                            }
                            for d in defs {
                                if ui.selectable_label(name == d.name, d.name).clicked()
                                    && name != d.name
                                {
                                    pick = Some(Some(Filter::of(d)));
                                }
                            }
                            if let Some(p) = pick {
                                let mut f2 = f.clone();
                                match which {
                                    0 => f2.schema.kind = p,
                                    1 => f2.schema.formatter = p,
                                    _ => f2.schema.encoder = p,
                                }
                                out = Some(set(f2, "Schema Filter"));
                            }
                        });
                    ui.end_row();
                    ui.label(format!("{label} options"));
                    ui.horizontal(|ui| {
                        let def = cur.as_ref().and_then(|x| db::find(defs, &x.name));
                        match (cur, def) {
                            (Some(x), Some(d)) => {
                                ui.label(x.summary());
                                if !d.props.is_empty()
                                    && which != 0
                                    && small_button(ui, Icon::Zoom, false, true).clicked()
                                {
                                    self.dialog = Some(Dialog::Options {
                                        of: if which == 1 {
                                            OptionsOf::Formatter(i.clone())
                                        } else {
                                            OptionsOf::Encoder(i.clone())
                                        },
                                        title: d.title.unwrap_or(d.name).to_owned(),
                                        def: d,
                                        values: x.props.clone(),
                                    });
                                }
                            }
                            _ => {
                                ui.weak(EMPTY);
                            }
                        }
                    });
                    ui.end_row();
                }
                ui.label("default value");
                let dv = f.schema.default.clone().unwrap_or_default();
                if let Some(t) = text(ui, "default", &dv) {
                    let mut f2 = f.clone();
                    f2.schema.default = (!t.is_empty()).then_some(t);
                    out = Some(set(f2, "Default Value"));
                }
                ui.end_row();
                // Saved as the schema's `path` attribute.
                ui.label("path");
                let pv = f.schema.path.clone().unwrap_or_default();
                if let Some(t) = text(ui, "path", &pv) {
                    let mut f2 = f.clone();
                    f2.schema.path = (!t.is_empty()).then_some(t);
                    out = Some(set(f2, "Path"));
                }
                ui.end_row();
                ui.label("storage type");
                egui::ComboBox::from_id_salt("ci-storage")
                    .selected_text(&f.schema.category)
                    .show_ui(ui, |ui| {
                        for x in ["simple", "attribute", "array", "complex"] {
                            if ui.selectable_label(f.schema.category == x, x).clicked()
                                && f.schema.category != x
                            {
                                let mut f2 = f.clone();
                                f2.schema.category = x.to_owned();
                                out = Some(set(f2, "Storage Type"));
                            }
                        }
                    });
                ui.end_row();
            });
        out
    }

    fn dialogs(
        &mut self,
        ctx: &egui::Context,
        s: &Session,
        c: &Component,
        id: &str,
        list: &[Binding],
        comps: &[SceneComponent],
    ) -> Option<Change> {
        let mut out = None;
        let mut close = false;
        let dialog = self.dialog.as_mut()?;
        match dialog {
            Dialog::AddBinding {
                field,
                use_path,
                path,
            } => {
                egui::Window::new("Add Binding")
                    .collapsible(false)
                    .resizable(false)
                    .show_modal(ctx, |ui| {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_min_width(240.0);
                            ui.set_min_height(120.0);
                            pick_tree(ui, &c.fields, field, &mut Vec::new(), !*use_path);
                        });
                        if ui.checkbox(use_path, "Use path expression").changed() && *use_path {
                            top_only(field);
                        }
                        ui.add_enabled(*use_path, egui::TextEdit::singleline(path));
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(field.is_some(), egui::Button::new("OK"))
                                .ok_clicked()
                                && let Some(p) = field.as_deref()
                                && let (Some(f), Some(names)) = (c.field_at(p), c.names_at(p))
                            {
                                let me = end_at(id, &names, *use_path, path);
                                // New: in/out (in for a write-only field), no formatter; this
                                // end the destination until Bound To sets the other.
                                let b = Binding {
                                    source: End::field("", ""),
                                    dest: me,
                                    formatter: None,
                                    twoway: !f.schema.writeonly,
                                };
                                self.pending = Some((id.to_owned(), b));
                                self.binding = None;
                                close = true;
                            }
                            if ui.button("Cancel").cancel_clicked() {
                                close = true;
                            }
                        });
                    });
            }
            Dialog::BoundTo {
                binding,
                component,
                field,
                use_path,
                path,
                use_constant,
                constant,
            } => {
                let scene_name = s
                    .binding_scene()
                    .and_then(|i| s.scene_names().get(i).cloned())
                    .unwrap_or_default();
                egui::Window::new("Bound To")
                    .collapsible(false)
                    .resizable(false)
                    .show_modal(ctx, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                ui.label("Component path:");
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_min_size(egui::vec2(200.0, 150.0));
                                    ui.add_enabled_ui(!*use_constant, |ui| {
                                        ui.label(&scene_name);
                                        ui.indent("ci-bt-tree", |ui| {
                                            for x in comps {
                                                let label = format!("{}, <{}>", x.item, x.name);
                                                if ui
                                                    .selectable_label(
                                                        component.as_deref() == Some(x.id.as_str()),
                                                        label,
                                                    )
                                                    .clicked()
                                                {
                                                    *component = Some(x.id.clone());
                                                    *field = None;
                                                }
                                            }
                                        });
                                    });
                                });
                            });
                            ui.vertical(|ui| {
                                ui.label("Schema location:");
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_min_size(egui::vec2(200.0, 150.0));
                                    ui.add_enabled_ui(!*use_constant, |ui| {
                                        if let Some(x) =
                                            comps.iter().find(|x| Some(&x.id) == component.as_ref())
                                        {
                                            pick_tree(
                                                ui,
                                                &x.component.fields,
                                                field,
                                                &mut Vec::new(),
                                                !*use_path,
                                            );
                                        }
                                    });
                                });
                            });
                        });
                        ui.add_enabled_ui(!*use_constant, |ui| {
                            if ui.checkbox(use_path, "Use path expression").changed() && *use_path {
                                top_only(field);
                            }
                            ui.add_enabled(*use_path, egui::TextEdit::singleline(path));
                        });
                        ui.add_enabled_ui(!*use_path, |ui| {
                            ui.checkbox(use_constant, "Use constant value");
                            ui.add_enabled(*use_constant, egui::TextEdit::singleline(constant));
                        });
                        let other = if *use_constant {
                            Some(End::Constant(constant.clone()))
                        } else {
                            comps
                                .iter()
                                .find(|x| Some(&x.id) == component.as_ref())
                                .and_then(|x| {
                                    let names = x.component.names_at(field.as_deref()?)?;
                                    Some(end_at(&x.id, &names, *use_path, path))
                                })
                        };
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").cancel_clicked() {
                                close = true;
                            }
                            if ui
                                .add_enabled(other.is_some(), egui::Button::new("OK"))
                                .ok_clicked()
                                && let Some(other) = other
                            {
                                let base = match binding {
                                    Some(i) => list.get(*i).cloned(),
                                    None => self.pending.as_ref().map(|p| p.1.clone()),
                                };
                                if let Some(b) = base {
                                    let nb = with_other(&b, id, other);
                                    let mut l = list.to_vec();
                                    match binding {
                                        Some(i) => {
                                            l[*i] = nb;
                                            out = Some(Change::Bindings(l, "Bound To"));
                                        }
                                        None => {
                                            l.push(nb);
                                            self.binding = Some((id.to_owned(), l.len() - 1));
                                            self.pending = None;
                                            out = Some(Change::Bindings(l, "Add Binding"));
                                        }
                                    }
                                }
                                close = true;
                            }
                        });
                    });
            }
            Dialog::Options {
                of,
                title,
                def,
                values,
            } => {
                egui::Window::new(title.as_str())
                    .collapsible(false)
                    .resizable(false)
                    .show_modal(ctx, |ui| {
                        egui::Grid::new("ci-options").num_columns(2).show(ui, |ui| {
                            for p in def.props {
                                let v = values.iter().position(|(k, _)| k == p.id);
                                let mut text = v.map(|i| values[i].1.clone()).unwrap_or_default();
                                if p.check {
                                    let mut b = text == "true";
                                    if ui.checkbox(&mut b, p.label).changed() {
                                        text = b.to_string();
                                    }
                                    ui.end_row();
                                } else {
                                    ui.label(p.label);
                                    ui.text_edit_singleline(&mut text);
                                    ui.end_row();
                                }
                                db::set_prop(values, p.id, &text);
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("OK").ok_clicked() {
                                out = apply_options(of, values, c, list);
                                close = true;
                            }
                            if ui.button("Cancel").cancel_clicked() {
                                close = true;
                            }
                        });
                    });
            }
        }
        if close {
            self.dialog = None;
        }
        out
    }
}

/// The Bound To dialog for binding `index` (`None`: the one being added), showing its other
/// end.
fn bound_to(index: Option<usize>, other: Option<&End>, comps: &[SceneComponent]) -> Dialog {
    let (component, use_path, path, use_constant, constant) = match other {
        Some(End::Constant(v)) => (None, false, String::new(), true, v.clone()),
        Some(e @ End::Field { path, .. }) => (
            Some(path.clone()),
            e.location().is_some(),
            e.location().unwrap_or("").to_owned(),
            false,
            String::new(),
        ),
        None => (None, false, String::new(), false, String::new()),
    };
    // The field it is bound to, chosen (nested ones by their names).
    let field = other.and_then(|e| {
        let c = comps.iter().find(|x| Some(x.id.as_str()) == e.path())?;
        let mut names = vec![e.property()?];
        names.extend(e.segments());
        c.component.path_of(&names)
    });
    Dialog::BoundTo {
        binding: index,
        component,
        field,
        use_path,
        path,
        use_constant,
        constant,
    }
}

/// The end at instance `id`'s field `names` (top-level first): a nested field's names as its
/// segmented location, or the top-level field with a path expression.
fn end_at(id: &str, names: &[String], use_path: bool, path: &str) -> End {
    if use_path && !path.is_empty() {
        End::Field {
            path: id.to_owned(),
            property: names.first().cloned().unwrap_or_default(),
            location: Location::Path(path.to_owned()),
        }
    } else {
        End::nested(id, names)
    }
}

/// A path expression starts at a top-level field, the only ones listed with it: a nested one isn't
/// chosen any more.
fn top_only(field: &mut Option<Vec<usize>>) {
    if field.as_ref().is_some_and(|f| f.len() > 1) {
        *field = None;
    }
}

/// Where the field at `path` of the fields `old` is in `new`: found by its names; one gone
/// without another coming is taken as renamed in its place.
fn moved_path(old: &[Field], new: &[Field], path: &[usize]) -> Option<Vec<usize>> {
    let Some((&i, rest)) = path.split_first() else {
        return Some(Vec::new());
    };
    let Some(was) = old.get(i) else {
        // Just added.
        return (i < new.len()).then(|| path.to_vec());
    };
    let j = match new.iter().position(|f| f.name == was.name) {
        Some(j) => j,
        None if new.len() == old.len() => i,
        None => return None,
    };
    let mut out = vec![j];
    out.extend(moved_path(&was.schema.fields, &new[j].schema.fields, rest)?);
    Some(out)
}

/// A schema's fields as an indented tree to choose one from (Add Binding, Bound To), as legacy 5.5
/// lists them.
fn pick_tree(
    ui: &mut egui::Ui,
    fields: &[Field],
    chosen: &mut Option<Vec<usize>>,
    prefix: &mut Vec<usize>,
    nested: bool,
) {
    for (i, f) in fields.iter().enumerate() {
        prefix.push(i);
        ui.horizontal(|ui| {
            ui.add_space((prefix.len() - 1) as f32 * 16.0);
            if ui
                .selectable_label(chosen.as_deref() == Some(&prefix[..]), field_label(f))
                .clicked()
            {
                *chosen = Some(prefix.clone());
            }
        });
        if nested {
            pick_tree(ui, &f.schema.fields, chosen, prefix, nested);
        }
        prefix.pop();
    }
}

/// `b` with its end other than instance `id`'s set to `other`, keeping the direction: a
/// constant is always the source.
fn with_other(b: &Binding, id: &str, other: End) -> Binding {
    let mut nb = b.clone();
    let d = b.direction(id);
    let mine_is_source = b.source.path() == Some(id);
    if mine_is_source {
        nb.dest = other;
    } else {
        nb.source = other;
    }
    if matches!(nb.dest, End::Constant(_)) {
        std::mem::swap(&mut nb.source, &mut nb.dest);
    }
    if !matches!(nb.source, End::Constant(_)) {
        nb.set_direction(id, d);
    }
    nb
}

/// Whether Add Field can put a field under the one at `path`: not under a field stored as an
/// attribute.
fn can_add_under(c: &Component, path: &[usize]) -> bool {
    c.field_at(path)
        .is_some_and(|f| f.schema.category != "attribute")
}

/// A data type as the inspector shows it: "<empty>" for none.
fn type_label(t: &str) -> &str {
    if t.is_empty() { EMPTY } else { t }
}

/// A schema row: "↔ @ name : Type" (`@` for a field stored as an attribute).
fn field_label(f: &Field) -> String {
    let at = if f.schema.category == "attribute" {
        "@ "
    } else {
        ""
    };
    format!(
        "{} {at}{} : {}",
        f.schema.arrow(),
        f.name,
        type_label(&f.schema.type_name)
    )
}

/// A settings dialog's OK.
fn apply_options(
    of: &OptionsOf,
    values: &[(String, String)],
    c: &Component,
    list: &[Binding],
) -> Option<Change> {
    let mut sorted = values.to_vec();
    sorted.sort();
    match of {
        OptionsOf::Binding(i) => {
            let mut l = list.to_vec();
            l.get_mut(*i)?.formatter.as_mut()?.props = sorted;
            Some(Change::Bindings(l, "Formatter Options"))
        }
        OptionsOf::Validation(p) => {
            let mut c2 = c.clone();
            let s = &mut c2.field_at_mut(p)?.schema;
            for (k, v) in &sorted {
                db::set_prop(&mut s.props, k, v);
            }
            Some(Change::Schema(c2, "Validation Options"))
        }
        OptionsOf::Formatter(p) => {
            let mut c2 = c.clone();
            c2.field_at_mut(p)?.schema.formatter.as_mut()?.props = sorted;
            Some(Change::Schema(c2, "Formatter Options"))
        }
        OptionsOf::Encoder(p) => {
            let mut c2 = c.clone();
            c2.field_at_mut(p)?.schema.encoder.as_mut()?.props = sorted;
            Some(Change::Schema(c2, "Encoder Options"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_binding_is_found_again() {
        let b = |n: &str| Binding {
            source: End::field(n, "value"),
            dest: End::field("9", "text"),
            formatter: None,
            twoway: false,
        };
        let mut s = State {
            binding: Some(("9".into(), 1)),
            ..Default::default()
        };
        s.follow(&[b("1"), b("2"), b("3")]);
        // The one before it removed, then back.
        s.follow(&[b("2"), b("3")]);
        assert_eq!(s.binding.as_ref().unwrap().1, 0);
        s.follow(&[b("1"), b("2"), b("3")]);
        assert_eq!(s.binding.as_ref().unwrap().1, 1);
        // Changed in its place; then removed.
        s.follow(&[b("1"), b("4"), b("3")]);
        assert_eq!(s.binding.as_ref().unwrap().1, 1);
        s.follow(&[b("1"), b("3")]);
        assert!(s.binding.is_none());
    }

    #[test]
    fn selected_field_is_found_again() {
        let f = |n: &str, nested: &[&str]| {
            let of = |n: &str| Field {
                name: n.into(),
                ..db::new_field(&Component::default())
            };
            let mut f = of(n);
            f.schema.fields = nested.iter().map(|n| of(n)).collect();
            f
        };
        let old = [f("a", &[]), f("b", &["x", "y"]), f("c", &[])];
        // The one before it removed; its nested one removed, renamed; itself removed.
        let new = [f("b", &["y"]), f("c", &[])];
        assert_eq!(moved_path(&old, &new, &[1, 1]), Some(vec![0, 0]));
        assert_eq!(moved_path(&old, &new, &[1, 0]), None);
        assert_eq!(moved_path(&old, &new, &[0]), None);
        let renamed = [f("a", &[]), f("b2", &["x", "y"]), f("c", &[])];
        assert_eq!(moved_path(&old, &renamed, &[1, 1]), Some(vec![1, 1]));
        // Just added, at the end.
        assert_eq!(moved_path(&new, &old, &[2]), Some(vec![2]));
    }

    #[test]
    fn bound_to_keeps_direction() {
        // ns (2) out to lbl (4): rebinding to another instance keeps ns the source.
        let b = Binding {
            source: End::field("2", "value"),
            dest: End::field("4", "text"),
            formatter: None,
            twoway: false,
        };
        let nb = with_other(&b, "2", End::field("6", "text"));
        assert_eq!(nb.source.path(), Some("2"));
        assert_eq!(nb.dest.path(), Some("6"));
        // A constant becomes the source, the instance the destination.
        let nb = with_other(&b, "2", End::Constant("Hi".into()));
        assert_eq!(nb.source, End::Constant("Hi".into()));
        assert_eq!(nb.dest.path(), Some("2"));
        // A new binding (this end the destination, in/out) bound to lbl.
        let pending = Binding {
            source: End::field("", ""),
            dest: End::field("2", "value"),
            formatter: None,
            twoway: true,
        };
        let nb = with_other(&pending, "2", End::field("4", "text"));
        assert_eq!(nb.direction("2"), Direction::InOut);
        assert_eq!(nb.source.path(), Some("4"));
    }
}
