use crate::chrome::element_shortcuts::parse_element_shortcut;
use crate::chrome::shortcuts::ShortcutPlatform;
use scriptcraft_model::formatting::FixedPoint;
use scriptcraft_model::{ElementDefinition, ElementTypeKey, Project};
use scriptcraft_session::editing::PAGINATION_LOCKED_ELEMENT_LABELS;
use std::sync::Arc;

pub(crate) const FONT_SIZES: [u8; 15] = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 48, 72];
pub(crate) const MAX_SPACE_BEFORE_LINES: u8 = 3;
const MAX_FONT_FAMILY_BYTES: usize = 128;
const MAX_INDENT_RAW: i64 = 61_200;
const MAX_SPACE_BEFORE_RAW: i64 = 79_200;
const BUNDLED_FAMILY: &str = "Courier Prime";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IndentField {
    First,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ElementDraftFields {
    pub(crate) shortcut_key: String,
    pub(crate) shortcut_modifier: bool,
    pub(crate) first_indent: String,
    pub(crate) left_indent: String,
    pub(crate) right_indent: String,
}

impl ElementDraftFields {
    fn new(definition: &ElementDefinition, platform: ShortcutPlatform) -> Self {
        let (source, modifier) = match platform {
            ShortcutPlatform::MacOS => (definition.behavior.shortcut.as_deref(), "Ctrl"),
            ShortcutPlatform::Windows | ShortcutPlatform::Other => {
                (definition.behavior.win_shortcut.as_deref(), "Shift")
            }
        };
        let mut components = source.unwrap_or("").trim().split('+').collect::<Vec<_>>();
        let shortcut_key = components.pop().unwrap_or("").to_owned();
        Self {
            shortcut_key,
            shortcut_modifier: components
                .iter()
                .any(|component| component.eq_ignore_ascii_case(modifier)),
            first_indent: format_inches(definition.paragraph.first_indent),
            left_indent: format_inches(definition.paragraph.left_indent),
            right_indent: format_inches(definition.paragraph.right_indent),
        }
    }

    pub(crate) fn apply_shortcut(&self, definition: &mut ElementDefinition) {
        let key = self.shortcut_key.trim();
        let (mac, win) = if key.is_empty() {
            (String::new(), String::new())
        } else if self.shortcut_modifier {
            (format!("Ctrl+{key}"), format!("Shift+{key}"))
        } else {
            (key.to_owned(), key.to_owned())
        };
        definition.behavior.shortcut = Some(mac);
        definition.behavior.win_shortcut = Some(win);
    }

    pub(crate) fn apply_indent(&self, definition: &mut ElementDefinition, field: IndentField) {
        let (text, target) = match field {
            IndentField::First => (&self.first_indent, &mut definition.paragraph.first_indent),
            IndentField::Left => (&self.left_indent, &mut definition.paragraph.left_indent),
            IndentField::Right => (&self.right_indent, &mut definition.paragraph.right_indent),
        };
        if let Some(value) = parse_inches(text) {
            *target = value;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ElementsDraft {
    pub(crate) document_identity: Arc<()>,
    pub(crate) expected: Vec<ElementDefinition>,
    pub(crate) updated: Vec<ElementDefinition>,
    pub(crate) fields: Vec<ElementDraftFields>,
    pub(crate) font_families: Vec<String>,
    pub(crate) error: Option<String>,
}

impl ElementsDraft {
    pub(crate) fn from_project(
        project: &Project,
        platform: ShortcutPlatform,
        system_families: Vec<String>,
    ) -> Self {
        let expected = project
            .element_definitions()
            .iter()
            .cloned()
            .collect::<Vec<_>>();
        let fields = expected
            .iter()
            .map(|definition| ElementDraftFields::new(definition, platform))
            .collect();
        let mut font_families = system_families;
        font_families.push(BUNDLED_FAMILY.to_owned());
        font_families.extend(
            expected
                .iter()
                .map(|definition| definition.font.family.clone()),
        );
        font_families.sort_by_key(|family| family.to_lowercase());
        font_families.dedup();
        Self {
            document_identity: Arc::clone(project.layout_identity()),
            updated: expected.clone(),
            expected,
            fields,
            font_families,
            error: None,
        }
    }

    pub(crate) fn index_of(&self, key: &ElementTypeKey) -> Option<usize> {
        self.updated
            .iter()
            .position(|definition| &definition.key == key)
    }

    pub(crate) fn validation_error(&self, platform: ShortcutPlatform) -> Option<String> {
        self.updated
            .iter()
            .zip(&self.expected)
            .zip(&self.fields)
            .find_map(|((updated, expected), fields)| {
                element_error(updated, expected, fields, platform)
                    .map(|message| format!("{}: {message}", updated.key.as_str()))
            })
    }
}

pub(crate) fn paginate_locked(key: &ElementTypeKey) -> bool {
    PAGINATION_LOCKED_ELEMENT_LABELS.contains(&key.as_str())
}

pub(crate) fn space_before_lines(definition: &ElementDefinition) -> u8 {
    let size_raw = i64::from(definition.font.size) * FixedPoint::SCALE;
    if size_raw <= 0 {
        return 0;
    }
    u8::try_from(definition.paragraph.space_before.raw() / size_raw).unwrap_or(u8::MAX)
}

pub(crate) fn set_space_before_lines(definition: &mut ElementDefinition, lines: u8) {
    definition.paragraph.space_before =
        FixedPoint::from_points(i64::from(lines) * i64::from(definition.font.size));
}

pub(crate) fn set_font_size(definition: &mut ElementDefinition, size: u8) {
    let lines = space_before_lines(definition);
    definition.font.size = size;
    set_space_before_lines(definition, lines);
}

fn parse_inches(text: &str) -> Option<FixedPoint> {
    FixedPoint::parse_inches(text.trim().trim_end_matches('"').trim())
}

fn format_inches(value: FixedPoint) -> String {
    format!("{:.3}", value.raw() as f64 / 7_200.0)
}

fn element_error(
    updated: &ElementDefinition,
    expected: &ElementDefinition,
    fields: &ElementDraftFields,
    platform: ShortcutPlatform,
) -> Option<&'static str> {
    if [
        &fields.first_indent,
        &fields.left_indent,
        &fields.right_indent,
    ]
    .iter()
    .any(|text| parse_inches(text).is_none())
    {
        return Some("Indents must be numbers in inches.");
    }
    if updated == expected {
        return None;
    }
    let key = fields.shortcut_key.trim();
    if !key.is_empty() && parse_element_shortcut(key, platform).is_err() {
        return Some("The shortcut key is not a supported key.");
    }
    let font = &updated.font;
    let paragraph = &updated.paragraph;
    if font.family.trim().is_empty() || font.family.len() > MAX_FONT_FAMILY_BYTES {
        return Some("Choose a font.");
    }
    if !(1..=72).contains(&font.size) {
        return Some("Font size must be between 1 and 72.");
    }
    let (first, left, right) = (
        paragraph.first_indent.raw(),
        paragraph.left_indent.raw(),
        paragraph.right_indent.raw(),
    );
    if left < 0 || right > MAX_INDENT_RAW || right <= left {
        return Some(
            "Left indent must be 0 or more and less than the right indent (at most 8.5 in).",
        );
    }
    if left + first < 0 || right - left - first <= 0 {
        return Some("First indent must keep the first line between the left and right indents.");
    }
    if !(0..=MAX_SPACE_BEFORE_RAW).contains(&paragraph.space_before.raw()) {
        return Some("Space before is too large for this font size.");
    }
    None
}
