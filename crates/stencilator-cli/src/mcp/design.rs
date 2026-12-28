//! Artwork and project settings at the MCP boundary.

#![allow(clippy::doc_markdown, reason = "these comments are the descriptions a model reads")]

use std::path::{Path, PathBuf};

use schemars::generate::SchemaSettings;
use schemars::transform::transform_subschemas;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use stencilator_core::project::{
    BUILT_IN_FONT, Colour, Font, Project, STENCIL_FONT, Settings, Source, TEXT_MM, read_project,
};

use super::workspace::Workspace;
use crate::{parse_colour, sources};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub(super) struct Design {
    #[schemars(schema_with = "artwork_schema")]
    source: Artwork,
    /// Settings patch with project-file names. Use describe_settings for the schema and defaults.
    #[serde(default)]
    #[schemars(schema_with = "settings_schema")]
    settings: Option<Map<String, Value>>,
}

/// Any object here; the names and values are checked when the design is built, and
/// `describe_settings` has the full list.
fn settings_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({ "type": "object", "additionalProperties": true })
}

/// One flat shape for the four kinds of artwork, which keeps the tool list short; the
/// fields that go with each kind are checked when the design is read.
fn artwork_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "type": "object",
        "description": "file or project: path of a PNG, JPEG, WebP, SVG or .stencilator file, or of a saved \
                        project of any name. svg: markup. text: lines split by newlines, with optional font_mm \
                        (30), colour (\"#1d2f5c\") and font.",
        "properties": {
            "kind": { "enum": ["file", "project", "svg", "text"] },
            "path": { "type": "string" },
            "svg": { "type": "string" },
            "text": { "type": "string" },
            "font_mm": { "type": "number" },
            "colour": { "type": "string" },
            "font": { "enum": ["noto-sans-bold", "allerta-stencil"] }
        },
        "required": ["kind"],
        "additionalProperties": false
    })
}

// The parts of the settings that `describe_settings` can narrow to.
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub(super) enum Section {
    Colours,
    Tiles,
    Freeform,
    Stencils,
}

impl Section {
    fn name(self) -> &'static str {
        match self {
            Self::Colours => "colours",
            Self::Tiles => "tiles",
            Self::Freeform => "freeform",
            Self::Stencils => "stencils",
        }
    }
}

/// The schema of everything `design.settings` accepts, or of one section of it.
pub(super) fn describe_settings(section: Option<Section>) -> Value {
    // Leave full project schemas alone. Here omissions inherit values from the
    // source, and unknown settings are errors even though project files accept them.
    let mut generator =
        SchemaSettings::draft2020_12().with(|settings| settings.inline_subschemas = true).into_generator();
    let mut schema = generator.subschema_for::<Option<Settings>>();
    describe_patch(&mut schema);
    let schema = Value::from(schema);
    let Some(section) = section else { return schema };
    let pointer = format!("/properties/{}", section.name());
    let found = schema
        .pointer(&pointer)
        .or_else(|| {
            schema.get("anyOf").and_then(Value::as_array).into_iter().flatten().find_map(|part| part.pointer(&pointer))
        })
        .cloned()
        .unwrap_or(Value::Null);
    json!({ "section": section.name(), "schema": found })
}

fn describe_patch(schema: &mut Schema) {
    schema.remove("default");
    if schema.get("properties").is_some() && schema.get("additionalProperties").is_none() {
        schema.insert("additionalProperties".to_owned(), Value::Bool(false));
    }
    transform_subschemas(&mut describe_patch, schema);
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Artwork {
    /// Open a PNG, JPEG, WebP, SVG or .stencilator file.
    File {
        /// Path relative to the workspace.
        path: PathBuf,
    },
    /// Open a Stencilator project saved under any file name.
    Project {
        /// Path relative to the workspace.
        path: PathBuf,
    },
    /// Make a free-form design from the given SVG markup.
    Svg {
        /// A self-contained SVG, up to 1 MiB. External links are ignored.
        svg: String,
    },
    /// Make a free-form design from text, centred line by line.
    Text {
        /// Newlines separate lines of text.
        text: String,
        /// Font size in millimetres, 30 by default.
        font_mm: Option<f64>,
        /// Hex colour such as "#1d2f5c"; black by default.
        colour: Option<String>,
        /// Built-in font. Defaults to Noto Sans Bold.
        font: Option<BuiltInFont>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum BuiltInFont {
    NotoSansBold,
    AllertaStencil,
}

impl Design {
    pub(super) fn project(self, workspace: &Workspace) -> Result<Project, String> {
        let mut project = self.source.load(workspace)?;
        if let Some(settings) = self.settings {
            apply_settings(&mut project, settings)?;
        }
        project.check().map_err(|error| error.to_string())?;
        Ok(project)
    }
}

impl Artwork {
    fn load(self, workspace: &Workspace) -> Result<Project, String> {
        let open_project =
            |path: &Path| read_project(&workspace.read(path)?).map_err(|error| format!("{}: {error}", path.display()));
        match self {
            Self::File { path } => match extension(&path).as_deref() {
                Some("stencilator") => open_project(&path),
                Some("png" | "jpg" | "jpeg" | "webp" | "svg") => Ok(sources::artwork(&path, workspace.read(&path)?)),
                _ => Err("Use a PNG, JPEG, WebP, SVG or .stencilator file for the artwork.".to_owned()),
            },
            Self::Project { path } => open_project(&path),
            Self::Svg { svg } => {
                if svg.len() > 1024 * 1024 {
                    return Err(
                        "Inline SVG is limited to 1 MiB. Save the SVG in the workspace and open the file.".to_owned()
                    );
                }
                Ok(sources::artwork(Path::new("drawing.svg"), svg.into_bytes()))
            }
            Self::Text { text, font_mm, colour, font } => {
                if text.len() > 16 * 1024 {
                    return Err("Typed text is limited to 16 KiB.".to_owned());
                }
                let colour = Colour(colour.as_deref().map(parse_colour).transpose()?.unwrap_or([0; 3]));
                let mut project = Project::new(Source::Text { text, font_mm: font_mm.unwrap_or(TEXT_MM), colour });
                if let Some(font) = font {
                    let name = match font {
                        BuiltInFont::NotoSansBold => BUILT_IN_FONT,
                        BuiltInFont::AllertaStencil => STENCIL_FONT,
                    };
                    project.fonts.push(Font { name: name.to_owned(), data: None });
                }
                Ok(project)
            }
        }
    }
}

fn apply_settings(project: &mut Project, mut patch: Map<String, Value>) -> Result<(), String> {
    // A newly enabled connector uses today's defaults. A patch to an existing
    // connector inherits its saved geometry, including legacy roofs and feet.
    if project.freeform.raised_connectors.is_none()
        && let Some(raised) = patch.get_mut("freeform").and_then(|f| f.get_mut("raised_connectors"))
        && let Some(raised) = raised.as_object_mut()
    {
        raised.entry("chamfer_feet").or_insert(Value::Bool(true));
        raised.entry("normal_roof").or_insert(Value::Bool(true));
        raised.entry("smooth_joins").or_insert(Value::Bool(true));
        raised.entry("fit_to_room").or_insert(Value::Bool(true));
        raised.entry("roof").or_insert(Value::from("triangular"));
    }
    let mut effective = serde_json::to_value(project.settings()).map_err(|error| error.to_string())?;
    overlay(&mut effective, Value::Object(patch));
    let mut ignored = None;
    let settings: Settings = serde_ignored::deserialize(effective, |field| {
        ignored.get_or_insert_with(|| field.to_string());
    })
    .map_err(|error| format!("Check the settings: {error}."))?;
    if let Some(field) = ignored {
        return Err(format!("Unknown setting: {field}."));
    }
    project.mode = settings.mode;
    project.colours = settings.colours;
    project.tiles = settings.tiles;
    project.freeform = settings.freeform;
    project.stencils = settings.stencils;
    Ok(())
}

fn overlay(current: &mut Value, patch: Value) {
    match (current, patch) {
        (Value::Object(existing), Value::Object(updates)) => {
            for (key, value) in updates {
                // Size is one choice (for example width or height), not a settings group.
                if let Some(previous) = existing.get_mut(&key).filter(|_| key != "size") {
                    overlay(previous, value);
                } else {
                    existing.insert(key, value);
                }
            }
        }
        (current, replacement) => *current = replacement,
    }
}

pub(super) fn extension(path: &Path) -> Option<String> {
    path.extension().and_then(|suffix| suffix.to_str()).map(str::to_ascii_lowercase)
}
