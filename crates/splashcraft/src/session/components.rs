//! Components: their parameters, data bindings, cue points and video.

use super::*;

/// What the Bind tool has picked on a shape armature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindSel {
    /// A bone, by its number (that of its tail joint in the tree's order).
    Bone(usize),
    /// Outline points (anchors), by index: one clicked, or those in a marquee.
    Points(Vec<usize>),
}

impl Session {
    /// The Components panel: component `name` of component document `src` copied in with
    /// its assets and an instance placed at the stage's centre (one History step).
    pub fn add_component(&mut self, src: &Document, name: &str) -> Result<(), String> {
        let frame = self.plain_frame("The current layer is locked, or has no frame here.")?;
        let scene = self.label(&TimelineRef::Scene(self.current_scene()));
        let at = self.stage_centre();
        let (cmd, i) =
            ide_command::library::add_component(&self.doc, src, name, &frame, &scene, at)
                .map_err(|e| e.to_string())?;
        self.edit("Add Component", cmd)?;
        self.selection = vec![ElementRef {
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: i,
        }];
        Ok(())
    }

    /// The Components panel's add in an ActionScript 2.0 document: V2 component `swc` (its
    /// item made unless the library has it) placed at the middle of the visible stage and
    /// selected, as one History step.
    pub fn add_v2_component(&mut self, swc: &ide_command::swc::V2Swc) -> Result<(), String> {
        let frame = self.plain_frame("The current layer is locked, or has no frame here.")?;
        let scene = self.label(&TimelineRef::Scene(self.current_scene()));
        let at = self.stage_centre();
        let now = crate::session::now();
        let (cmd, i) = ide_command::swc::add_v2_component(&self.doc, swc, &frame, &scene, at, now)
            .map_err(|e| e.to_string())?;
        self.edit("Add Component", cmd)?;
        self.selection = vec![ElementRef {
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: i,
        }];
        Ok(())
    }

    /// The selected component instance for the Component Inspector's Bindings and Schema
    /// tabs: its path, schema and `uniqueID`.
    pub fn binding_target(
        &self,
    ) -> Option<(ElementPath, ide_command::databinding::Component, String)> {
        let [er] = self.selection[..] else {
            return None;
        };
        let path = self.path(er);
        let (c, id) = ide_command::databinding::instance(&self.doc, &path)?;
        Some((path, c, id))
    }

    /// The scene whose bindings the Component Inspector edits: the current one (`None` while
    /// a symbol is edited: bindings belong to scenes).
    pub fn binding_scene(&self) -> Option<usize> {
        matches!(self.current().timeline, TimelineRef::Scene(_)).then(|| self.current_scene())
    }

    /// Component Inspector ▸ Import XML Schema: the selected instance's top-level field `field`
    /// typed from the sample XML `bytes`.
    pub fn import_xml_schema(&mut self, field: usize, bytes: &[u8]) -> Result<(), String> {
        let (_, mut c, _) = self
            .binding_target()
            .ok_or("No component instance is selected.")?;
        if field >= c.fields.len() {
            return Err("No such field.".into());
        }
        let fields = ide_command::databinding::import_xml(bytes)
            .map_err(|e| format!("Not an XML file: {e}"))?;
        c.import_schema(field, fields);
        self.set_binding_schema(c, "Import XML Schema")
    }

    /// Sets the selected component instance's schema (the Schema tab), marked edited as legacy 5.5
    /// marks it; one History step named `label`.
    pub fn set_binding_schema(
        &mut self,
        mut c: ide_command::databinding::Component,
        label: &str,
    ) -> Result<(), String> {
        let (path, _, _) = self
            .binding_target()
            .ok_or("No component instance is selected.")?;
        c.set_edited();
        let cmd = ide_command::databinding::set_instance(&self.doc, &path, &c)
            .map_err(|e| e.to_string())?;
        self.edit(label, cmd)
    }

    /// Sets the current scene's bindings (the Bindings tab); one History step named `label`.
    /// The first binding brings the DataBindingClasses compiled clip into the library, as legacy
    /// 5.5 does, from the settings folder's `Data/DataBindingClasses.swc` (when it is missing
    /// there, the bindings are still made and the error says so).
    pub fn set_scene_bindings(
        &mut self,
        list: &[ide_command::databinding::Binding],
        label: &str,
    ) -> Result<(), String> {
        let scene = self
            .binding_scene()
            .ok_or("Bindings belong to scenes: edit a scene to bind its components.")?;
        let now = now();
        let mut cmds = Vec::new();
        let mut missing = None;
        let have = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .any(|m| m.name.as_deref() == Some("DataBindingClasses"));
        if !list.is_empty() && !have {
            let path =
                crate::extlib::settings_dir("Data").map(|d| d.join("DataBindingClasses.swc"));
            match path
                .as_ref()
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| ide_command::swc::V2Swc::read(&b))
            {
                Some(swc) => {
                    if let Some((c, _)) = ide_command::swc::add_v2_item(&self.doc, &swc, now) {
                        cmds.push(c);
                    }
                }
                None => {
                    missing = Some(format!(
                        "DataBindingClasses.swc is not in the settings folder ({}): the movie \
                         needs it for its bindings.",
                        path.map_or_else(|| "Data".to_owned(), |p| p.display().to_string())
                    ));
                }
            }
        }
        cmds.push(ide_command::databinding::set_scene_bindings(
            &self.doc, scene, list, now,
        ));
        let cmd = if cmds.len() == 1 {
            cmds.remove(0)
        } else {
            Command::Batch(cmds)
        };
        self.edit(label, cmd)?;
        match missing {
            Some(m) => Err(m),
            None => Ok(()),
        }
    }

    /// An ActionScript 2.0 V2 component placed from its SWC with `values` for its parameters
    /// (Import Video's playback component in an AS2 document: FLVPlayback), at the middle of the
    /// visible stage, selected; one History step named `label`.
    pub fn add_v2_component_with(
        &mut self,
        swc: &ide_command::swc::V2Swc,
        values: &[(String, String)],
        label: &str,
    ) -> Result<(), String> {
        let frame = self.plain_frame("The current layer is locked, or has no frame here.")?;
        let scene = self.label(&TimelineRef::Scene(self.current_scene()));
        let at = self.stage_centre();
        let (cmd, i) = ide_command::swc::add_v2_component_with(
            &self.doc,
            swc,
            &frame,
            &scene,
            at,
            values,
            now(),
        )
        .map_err(|e| e.to_string())?;
        self.edit(label, cmd)?;
        self.selection = vec![ElementRef {
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: i,
        }];
        Ok(())
    }

    /// An ActionScript 3.0 component placed from its SWC (Import Video's playback component:
    /// FLVPlayback), its item made unless the library has it, at the middle of the visible stage
    /// with `values` for its parameters, selected; one History step named `label`.
    pub fn add_as3_component(
        &mut self,
        swc: &[u8],
        values: &[(String, String)],
        label: &str,
    ) -> Result<(), String> {
        let comp = ide_command::swc_as3::read(swc).ok_or("The component's SWC can't be read.")?;
        let frame = self.plain_frame("The current layer is locked, or has no frame here.")?;
        let scene = self.label(&TimelineRef::Scene(self.current_scene()));
        let at = self.stage_centre();
        let (cmd, i) = ide_command::swc_as3::add_component(
            &self.doc,
            &comp,
            swc,
            &frame,
            &scene,
            at,
            values,
            now(),
        )
        .map_err(|e| e.to_string())?;
        self.edit(label, cmd)?;
        self.selection = vec![ElementRef {
            layer: frame.layer,
            keyframe: frame.keyframe,
            element: i,
        }];
        Ok(())
    }

    /// Modify ▸ Transform (rotate, flip, scale and rotate, Remove Transform) on the
    /// selected elements, as one step.
    /// The Component Inspector: a parameter of the selected component instances (one
    /// History step).
    pub fn set_component_param(&mut self, name: &str, value: &str) -> Result<(), String> {
        self.set_component_param_sized(name, value, None, &[])
    }

    /// The Select Skin dialog's OK: the skin, and its colour parameter when that changed
    /// (one step).
    pub fn set_component_params(
        &mut self,
        name: &str,
        value: &str,
        also: &[(String, String)],
    ) -> Result<(), String> {
        self.set_component_param_sized(name, value, None, also)
    }

    /// The Content Path dialog's OK: the video's path, and with Match source dimensions the
    /// instance sized to the video's metadata width and height about its centre, in the same step
    /// (160×100 became 320×240 at the same centre; a video without them leaves the size).
    pub fn set_video_source(
        &mut self,
        name: &str,
        value: &str,
        match_size: bool,
    ) -> Result<(), String> {
        let size = match_size
            .then(|| ide_command::cue_points::dimensions(&self.video_bytes(value)?))
            .flatten();
        self.set_component_param_sized(name, value, size, &[])
    }

    pub(super) fn set_component_param_sized(
        &mut self,
        name: &str,
        value: &str,
        size: Option<(f64, f64)>,
        also: &[(String, String)],
    ) -> Result<(), String> {
        let paths: Vec<ElementPath> = self.selection.iter().map(|er| self.path(*er)).collect();
        let params = paths
            .first()
            .and_then(|p| ide_command::component::params(&self.doc, p))
            .unwrap_or_default();
        // A video's source brings the cue points embedded in it in place of the list, as legacy
        // 5.5's Content Path dialog does.
        let cues = params
            .iter()
            .find(|p| p.name == name && p.kind == "Video Content Path")
            .and_then(|_| params.iter().find(|p| p.kind == "Video Cue Points"))
            .and_then(|c| Some((c.name.clone(), self.video_cue_points(value)?)))
            .map(|(n, l)| (n, ide_command::cue_points::write(&l)));
        let mut values = vec![(name, value)];
        values.extend(also.iter().map(|(n, v)| (n.as_str(), v.as_str())));
        if let Some((n, v)) = &cues {
            values.push((n.as_str(), v.as_str()));
        }
        let mut sized = None;
        let mut c = ide_command::component::set_values(&self.doc, &paths, &values);
        if let (Some((w, h)), [path]) = (size, paths.as_slice())
            && let Some((x0, y0, x1, y1)) = crate::panels::selection_bounds(self)
            && x1 - x0 > 1e-9
            && y1 - y0 > 1e-9
        {
            // The instance with its new values (as it is when they are those it has).
            let mut now = (*self.doc).clone();
            if let Ok(c) = &c {
                ide_command::apply(&mut now, c).map_err(|e| e.to_string())?;
            }
            let Some(PageElement::SymbolInstance(i)) = ide_command::element(&now, path) else {
                return Err("No component instance is selected.".to_owned());
            };
            let mut i = i.clone();
            let (sx, sy) = (w / (x1 - x0), h / (y1 - y0));
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let [a, b, cc, d, tx, ty] = i.matrix.as_ref().and_then(|m| m.get()).map_or(
                [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                ide_model::geom::Matrix::values,
            );
            let m = [
                a * sx,
                b * sy,
                cc * sx,
                d * sy,
                cx + (tx - cx) * sx,
                cy + (ty - cy) * sy,
            ];
            ide_command::set_matrix(&mut i.matrix, m);
            sized = Some(m);
            c = Ok(Command::Replace {
                path: path.clone(),
                element: Box::new(PageElement::SymbolInstance(i)),
            });
        }
        let c = c.map_err(|_| "No component instance is selected.".to_owned())?;
        self.edit("Component Parameter", c)?;
        let mut script: Vec<String> = values
            .iter()
            .filter_map(|(n, v)| {
                let i = params.iter().position(|p| p.name == *n)?;
                Some(crate::jsfl::component_param(i, n, v, paths.len()))
            })
            .collect();
        script.extend(sized.map(|m| crate::jsfl::element_matrix(&m)));
        if !script.is_empty() {
            self.record(Some(script.join("\n")));
        }
        Ok(())
    }

    /// The cue points embedded in the video at `source` (absolute, or relative to the
    /// document's folder); `None` when it can't be read or has no metadata list of them.
    pub(super) fn video_cue_points(
        &self,
        source: &str,
    ) -> Option<Vec<ide_command::cue_points::CuePoint>> {
        ide_command::cue_points::embedded(&self.video_bytes(source)?)
    }

    /// A component's video file: an absolute path, or one beside the document.
    pub(super) fn video_bytes(&self, source: &str) -> Option<Vec<u8>> {
        let p = std::path::Path::new(source);
        let p = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.file.as_ref()?.parent()?.join(p)
        };
        std::fs::read(p).ok()
    }

    /// The selected FLVPlayback instance's cue points (Properties ▸ CUE POINTS): its path,
    /// its cue points parameter's name and the list.
    pub fn cue_target(
        &self,
    ) -> Option<(ElementPath, String, Vec<ide_command::cue_points::CuePoint>)> {
        let path = self.selection.first().map(|er| self.path(*er))?;
        let ps = ide_command::component::params(&self.doc, &path)?;
        let p = ps.iter().find(|p| p.kind == "Video Cue Points")?;
        Some((
            path,
            p.name.clone(),
            ide_command::cue_points::parse(&p.value),
        ))
    }

    /// Sets the selected FLVPlayback instance's cue points; one History step.
    pub fn set_cue_points(
        &mut self,
        list: &[ide_command::cue_points::CuePoint],
    ) -> Result<(), String> {
        let (path, name, _) = self
            .cue_target()
            .ok_or("No video playback component is selected.")?;
        let v = ide_command::cue_points::write(list);
        // (The script sets the first thing selected.)
        let first = self.selection.first().map(|er| self.path(*er));
        let index = ide_command::component::params(&self.doc, &path)
            .filter(|_| first.as_ref() == Some(&path))
            .and_then(|l| l.iter().position(|p| p.name == name));
        let c = ide_command::component::set(&self.doc, &[path], &name, &v)
            .map_err(|e| e.to_string())?;
        self.edit("Component Parameter", c)?;
        if let Some(i) = index {
            self.record(Some(crate::jsfl::component_param(i, &name, &v, 1)));
        }
        Ok(())
    }

    /// CUE POINTS ▸ Import ActionScript Cue Points: the file's ActionScript cue points added to the
    /// selected instance's, then legacy 5.5's count alert.
    pub fn import_cue_points(&mut self, bytes: &[u8]) -> Result<(), String> {
        use ide_command::cue_points as cp;
        let (_, _, list) = self
            .cue_target()
            .ok_or("No video playback component is selected.")?;
        let file = cp::read_xml(bytes).ok_or("This isn't a cue points file.")?;
        let (list, n) = cp::import(&list, &file);
        if n > 0 {
            self.set_cue_points(&list)?;
        }
        self.notice = Some(format!("ActionScript Cue Points imported: {n}"));
        Ok(())
    }

    /// The video the first selected video instance shows (the Swap Video dialog marks it).
    pub fn selected_video(&self) -> Option<String> {
        self.selection.iter().find_map(|er| {
            match ide_command::element(&self.doc, &self.path(*er)) {
                Some(ide_model::PageElement::Video(v)) => v.library_item_name.clone(),
                _ => None,
            }
        })
    }

    /// The library's videos' names, sorted.
    pub fn video_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .doc
            .dom
            .media
            .iter()
            .flat_map(|l| l.iter())
            .filter(|m| m.kind == "DOMVideoItem")
            .filter_map(|m| m.name.clone())
            .collect();
        v.sort_by(|a, b| ide_command::symbol::natural_cmp(a, b));
        v
    }

    /// The bitmap the first selected bitmap instance shows (the Swap Bitmap dialog marks it).
    /// The one selected element's path when it is an FLVPlayback showing its video
    /// (`flv_stage`).
    pub fn selected_flv(&self) -> Option<ElementPath> {
        let [er] = self.selection.as_slice() else {
            return None;
        };
        let path = self.path(*er);
        match ide_command::element(&self.doc, &path)? {
            ide_model::PageElement::SymbolInstance(i)
                if crate::flv_stage::is_video_component(&self.doc, i) =>
            {
                Some(path)
            }
            _ => None,
        }
    }
}
