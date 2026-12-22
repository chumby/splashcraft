//! The History step names of a script's calls: legacy 5.5's (148 calls). Where its step has no name
//! ("Undo", "Undo Undefined") or the call makes none, the name the same change has from the menus
//! and panels.

use serde_json::Value;

/// The step name of editing call `op` with arguments `args`.
pub fn step_label(op: &str, args: &Value) -> String {
    let arg = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or("");
    let name = match op {
        "addNewRectangle" | "addNewPrimitiveRectangle" => "Rectangle",
        "addNewOval" | "addNewPrimitiveOval" => "Oval",
        "addNewLine" => "Line",
        "addNewText" | "setTextString" => "Text Change",
        "setTextRectangle" => "Resize Text",
        "setTextAttr" | "setElementTextAttr" => "Text Property",
        "setElementProp" => match arg(1) {
            "textType" | "lineType" | "selectable" | "scrollable" | "renderAsHTML" | "border"
            | "maxCharacters" | "variableName" | "fontRenderingMode" | "orientation"
            | "antiAliasSharpness" | "antiAliasThickness" | "autoExpand" | "useDeviceFonts" => {
                "Text Property"
            }
            "libraryItem" => "Swap Symbol",
            _ => "Instance Property",
        },
        "setElementProperty" => "Instance Property",
        "moveSelectionBy" => "Move",
        "duplicateSelection" => "Duplicate",
        "deleteSelection" => "Delete",
        "deleteEnvelope" => "Delete Envelope",
        "clipCut" => "Cut",
        "clipPaste" => "Paste",
        "unGroup" => "Ungroup",
        "scaleSelection" | "rotateSelection" | "skewSelection" | "transformSelection"
        | "setSelectionBounds" => "Reshape",
        "setTransformationPoint" => "Set Transformation Point",
        "rotate3DSelection" => "3D Rotation",
        "translate3DSelection" => "3D Translation",
        "translate3DCenter" => "Set 3D Transformation Point",
        "setCustomFill" | "setFillColor" => "Fill Color",
        "setStrokeColor" => "Stroke Color",
        "setStrokeSize" => "Stroke Size",
        "setStroke" | "setCustomStroke" | "setStrokeStyle" => "Stroke Style",
        "swapStrokeAndFill" => "Swap Fill and Stroke",
        "smoothSelection" => "Smooth",
        "straightenSelection" => "Straighten",
        "shapeEdit" => "Reshape",
        "match" => "Match Size",
        "changeFilterOrder" => "Filter Order",
        "setFilterProperty" | "setFilters" => "Change Filter",
        "setBlendMode" => "Blend Mode",
        "swapElement" => "Swap Symbol",
        "convertSelectionToBitmap" => "Convert to Bitmap",
        "setDocumentProp" => "Modify FLA Document",
        "addDataToDocument" | "removeDataFromDocument" => "Modify Document",
        "addNewScene" => "New Scene",
        "addNewLayer" => "New Layer",
        "setLayerProperty" => match arg(0) {
            "name" => "Layer Name",
            "visible" => "Hide Layers",
            "locked" => "Lock Layers",
            "outline" => "View Layers as Outlines",
            "color" => "Layer Color",
            "layerType" => "Layer Type",
            "height" => "Layer Height",
            _ => "Layer Properties",
        },
        "insertFrames" => "Insert Frame",
        "clearFrames" => "Remove Frames",
        "insertBlankKeyframe" | "convertToKeyframes" | "convertToBlankKeyframes" => {
            "Insert Keyframe"
        }
        "clearKeyframes" => "Clear Keyframe",
        "createMotionTween" => "Create Classic Tween",
        "createMotionObject" => "Create Motion Tween",
        "removeMotionObject" => "Remove Motion Tween",
        "setFrameProperty" if arg(0) == "actionScript" => "Actions",
        "setFrameScript" => "Actions",
        "setFrameProperty" | "setFrameSound" => "Frame Property",
        "addNewItem" if arg(0) == "folder" => "Create New Folder",
        "addNewItem" => "New Symbol",
        "newFolder" => "Create New Folder",
        "duplicateItem" => "Duplicate Library Item",
        "deleteItem" => "Delete",
        "renameItem" => "Rename",
        "moveToFolder" => "Move Library Item",
        // (legacy 5.5's: "Reshape". Its name for the same by hand.)
        "addItemToDocument" => "Add Library Item To Document",
        "setItemProperty" => match arg(0) {
            "symbolType" => "Symbol Behavior",
            "name" => "Rename",
            p if p.starts_with("linkage") => "Linkage Properties",
            _ => "Symbol Properties",
        },
        _ => return words(op),
    };
    name.to_owned()
}

/// "convertToSymbol" → "Convert to Symbol".
pub fn words(op: &str) -> String {
    let mut list: Vec<String> = Vec::new();
    for c in op.chars() {
        match list.last_mut() {
            Some(w) if !c.is_uppercase() => w.push(c),
            _ => list.push(c.to_uppercase().collect()),
        }
    }
    for w in list.iter_mut().skip(1) {
        if matches!(w.as_str(), "To" | "And" | "From" | "Of") {
            *w = w.to_lowercase();
        }
    }
    list.join(" ")
}
