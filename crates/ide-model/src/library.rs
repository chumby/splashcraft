//! Library items: symbols (stored in `LIBRARY/*.xml`) and the items listed in
//! `DOMDocument.xml` (folders, bitmaps, sounds, fonts, …).

use crate::attrs;
use crate::node::{List, XmlNode, opt_list};
use crate::timeline::Timeline;
use crate::xmlmap::{R, W};
use ide_xfl::xml::Element;

attrs! {
    /// A library item listed in `DOMDocument.xml`: `DOMFolderItem`, `DOMBitmapItem`,
    /// `DOMSoundItem`, `DOMFontItem`, `DOMVideoItem`, `DOMCompiledClipItem`, … (`kind`).
    /// Kind-specific settings are kept as extra attributes in M1.
    pub struct LibItem {
        name: String = "name",
        item_id: String = "itemID",
        linkage_export_for_as: bool = "linkageExportForAS",
        linkage_export_for_rs: bool = "linkageExportForRS",
        linkage_import_for_rs: bool = "linkageImportForRS",
        linkage_export_in_first_frame: bool = "linkageExportInFirstFrame",
        linkage_identifier: String = "linkageIdentifier",
        linkage_class_name: String = "linkageClassName",
        linkage_base_class: String = "linkageBaseClass",
        linkage_url: String = "linkageURL",
        // Folders
        is_expanded: bool = "isExpanded",
        // Bitmaps and sounds, in the order legacy 5.5 writes them (for new items; loaded ones keep
        // their own order).
        source_external_filepath: String = "sourceExternalFilepath",
        source_last_imported: u64 = "sourceLastImported",
        source_last_modified: u64 = "sourceLastModified",
        source_platform: String = "sourcePlatform",
        // Video items: the data file; `isSpecial` is set on video objects for ActionScript and on
        // video embedded from an FLV.
        video_data_href: String = "videoDataHRef",
        // Embedded video's settings, from its data file.
        video_type: String = "videoType",
        fps: f64 = "fps",
        rate: f64 = "rate",
        bits: u32 = "bits",
        width: u32 = "width",
        height: u32 = "height",
        length: f64 = "length",
        channels: u32 = "channels",
        is_special: bool = "isSpecial",
        external_file_crc32: u64 = "externalFileCRC32",
        external_file_size: u64 = "externalFileSize",
        use_imported_jpeg_data: bool = "useImportedJPEGData",
        // Bitmap Properties ▸ Enable deblocking.
        use_deblocking: bool = "useDeblocking",
        compression_type: String = "compressionType",
        original_compression_type: String = "originalCompressionType",
        quality: u32 = "quality",
        href: String = "href",
        bitmap_data_href: String = "bitmapDataHRef",
        sound_data_href: String = "soundDataHRef",
        // Sound Properties' Device sound, as typed.
        device_sound_href: String = "deviceSoundHRef",
        frame_left: f64 = "frameLeft",
        frame_top: f64 = "frameTop",
        frame_right: f64 = "frameRight",
        frame_bottom: f64 = "frameBottom",
        allow_smoothing: bool = "allowSmoothing",
        is_jpeg: bool = "isJPEG",
        format: String = "format",
        sample_count: u64 = "sampleCount",
        export_format: u32 = "exportFormat",
        export_bits: u32 = "exportBits",
        // Sounds imported as MP3: the MP3's length in the data file, "use imported MP3
        // quality", and the waveform cache that follows the MP3.
        data_length: u64 = "dataLength",
        export_native: bool = "exportNative",
        cache_format: String = "cacheFormat",
        cached_sample_count: u64 = "cachedSampleCount",
        // Fonts
        font: String = "font",
        size: f64 = "size",
        id: u32 = "id",
        bold: bool = "bold",
        italic: bool = "italic",
        bitmap: bool = "bitmap",
        bitmap_size: f64 = "bitmapSize",
        embed_ranges: String = "embedRanges",
        embedded_characters: String = "embeddedCharacters",
        // fontItem.embedVariantGlyphs and isDefineFont4Symbol.
        include_font_variants: bool = "includeFontVariants",
        is_define_font4: bool = "isDefineFont4",
    }
    children {
        kind: String,
    }
}

impl LibItem {
    /// A video object for ActionScript: a video item without media (`videoType`).
    pub fn is_video_object(&self) -> bool {
        self.kind == "DOMVideoItem" && self.video_type.is_none()
    }

    /// Video JSFL calls "embedded video" (`videoItem.videoType`, an instance's `instanceType`):
    /// media embedded from an FLV (its import path's extension; without a path, `isSpecial`); other
    /// media is "video", as a video object is (from WMV "video"; from FLV, no `isSpecial`,
    /// "embedded video").
    pub fn is_embedded_flv(&self) -> bool {
        if self.kind != "DOMVideoItem" || self.video_type.is_none() {
            return false;
        }
        match self.source_external_filepath.as_deref() {
            Some(p) if !p.is_empty() => {
                let p = p.to_ascii_lowercase();
                p.ends_with(".flv") || p.ends_with(".f4v")
            }
            _ => self.is_special == Some(true),
        }
    }
}

impl XmlNode for LibItem {
    fn accepts(name: &str) -> bool {
        name.starts_with("DOM") && name.ends_with("Item")
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self {
            kind: e.name.clone(),
            ..Default::default()
        };
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let mut w = W::new(&self.kind, &self.meta);
        self.write_attrs(&mut w);
        w.finish(&self.extra)
    }
}

attrs! {
    /// `<Include href="Symbol 1.xml">` in `<symbols>`: points to a `LIBRARY/` file.
    /// In the order legacy 5.5 writes them (loaded ones keep their own).
    pub struct Include {
        href: String = "href",
        item_icon: String = "itemIcon",
        load_immediate: bool = "loadImmediate",
        item_id: String = "itemID",
        last_modified: u64 = "lastModified",
    }
}
crate::geom::leaf_node!(Include, "Include");

attrs! {
    /// `<DOMSymbolItem>`: the root of a `LIBRARY/*.xml` file.
    pub struct SymbolItem {
        name: String = "name",
        item_id: String = "itemID",
        symbol_type: String = "symbolType",
        last_modified: u64 = "lastModified",
        // A component's (Component Definition…), in legacy 5.5's order after lastModified.
        tooltip: String = "tooltip",
        display_as_component: bool = "displayAsComponent",
        custom_icon_id: u32 = "customIconID",
        // Component Definition's Description, Live Preview and Custom UI (legacy 5.5's order,
        // actionscriptClass's place among them assumed).
        description_type: String = "descriptionType",
        actionscript_class: String = "actionscriptClass",
        live_preview_scm_href: String = "livePreviewScmHRef",
        live_preview_scm_source_filename: String = "livePreviewScmSourceFilename",
        persist_live_preview11: bool = "persistLivePreview11",
        live_preview11_scm_href: String = "livePreview11ScmHRef",
        live_preview11_scm_source_filename: String = "livePreview11ScmSourceFilename",
        custom_ui_scm_href: String = "customUIScmHRef",
        custom_ui_scm_source_filename: String = "customUIScmSourceFilename",
        symbol_description: String = "symbolDescription",
        edit_frame_index: u32 = "editFrameIndex",
        required_minimum_player_version: u32 = "requiredMinimumPlayerVersion",
        required_minimum_as_version: u32 = "requiredMinimumASVersion",
        parameters_are_locked: bool = "parametersAreLocked",
        linkage_export_for_as: bool = "linkageExportForAS",
        linkage_export_for_rs: bool = "linkageExportForRS",
        linkage_import_for_rs: bool = "linkageImportForRS",
        linkage_export_in_first_frame: bool = "linkageExportInFirstFrame",
        linkage_identifier: String = "linkageIdentifier",
        linkage_class_name: String = "linkageClassName",
        linkage_base_class: String = "linkageBaseClass",
        linkage_url: String = "linkageURL",
        source_library_item_href: String = "sourceLibraryItemHRef",
        source_fla_filepath: String = "sourceFlashFilepath",
        source_last_modified: u64 = "sourceLastModified",
        source_auto_update: bool = "sourceAutoUpdate",
        source_item_id: String = "sourceItemID",
        last_unique_identifier: u32 = "lastUniqueIdentifier",
        scale_grid_left: f64 = "scaleGridLeft",
        scale_grid_right: f64 = "scaleGridRight",
        scale_grid_top: f64 = "scaleGridTop",
        scale_grid_bottom: f64 = "scaleGridBottom",
    }
    children {
        /// `<timeline>` wrapping the symbol's `DOMTimeline`.
        timeline: Option<List<Timeline>>,
    }
}

impl SymbolItem {
    /// A component (`DOMComponentItem`: its parameters, live preview and the like kept as
    /// XML).
    pub fn is_component(&self) -> bool {
        self.meta.element_name() == Some("DOMComponentItem")
    }
}

impl XmlNode for SymbolItem {
    fn accepts(name: &str) -> bool {
        name == "DOMSymbolItem" || name == "DOMComponentItem"
    }
    fn from_xml(e: &Element) -> Self {
        let mut s = Self::default();
        let mut r = R::new(e);
        s.read_attrs(&mut r);
        s.timeline = opt_list(&mut r, "timeline");
        (s.meta, s.extra) = r.finish();
        s
    }
    fn to_xml(&self) -> Element {
        let tag = if self.is_component() {
            "DOMComponentItem"
        } else {
            "DOMSymbolItem"
        };
        let mut w = W::new(tag, &self.meta);
        self.write_attrs(&mut w);
        if let Some(t) = &self.timeline {
            w.child(t.write());
        }
        w.finish(&self.extra)
    }
}

impl SymbolItem {
    pub fn timeline(&self) -> Option<&Timeline> {
        self.timeline.as_ref().and_then(|l| l.iter().next())
    }
    /// `"movie clip"` when the attribute is absent (legacy 5.5's default), else its value.
    pub fn symbol_type(&self) -> &str {
        self.symbol_type.as_deref().unwrap_or("movie clip")
    }
}
