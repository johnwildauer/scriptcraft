use crate::chrome::element_shortcuts::parse_element_shortcut;
use crate::chrome::shortcuts::ShortcutPlatform;
use scriptcraft_model::formatting::FixedPoint;
use scriptcraft_model::MAX_DOCUMENT_ELEMENT_DEFINITIONS;
use scriptcraft_model::{ElementDefinition, ElementTypeKey, Project};
use scriptcraft_session::editing::{
    ElementTypeRemapping, MAX_NEW_ELEMENT_KEY_BYTES, PAGINATION_LOCKED_ELEMENT_LABELS,
};
use std::sync::Arc;

pub(crate) const FONT_SIZES: [u8; 15] = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 48, 72];
pub(crate) const MAX_SPACE_BEFORE_LINES: u8 = 3;
const MAX_FONT_FAMILY_BYTES: usize = 128;
const MAX_INDENT_RAW: i64 = 61_200;
const MAX_SPACE_BEFORE_RAW: i64 = 79_200;
const SCREENPLAY_FAMILY: &str = "Courier Final Draft";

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
    pub(crate) origin: Option<ElementTypeKey>,
    pub(crate) name: String,
}

impl ElementDraftFields {
    fn new(
        definition: &ElementDefinition,
        platform: ShortcutPlatform,
        origin: Option<ElementTypeKey>,
    ) -> Self {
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
            origin,
            name: definition.key.as_str().to_owned(),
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

    pub(crate) fn step_indent(&mut self, field: IndentField, step: i8) {
        const STEP: i64 = 900;
        let (buffer, min) = match field {
            IndentField::First => (&mut self.first_indent, -MAX_INDENT_RAW),
            IndentField::Left => (&mut self.left_indent, 0),
            IndentField::Right => (&mut self.right_indent, 0),
        };
        let Some(value) = parse_inches(buffer) else {
            return;
        };
        let raw = value.raw();
        let next = if step > 0 {
            (raw.div_euclid(STEP) + 1) * STEP
        } else {
            ((raw + STEP - 1).div_euclid(STEP) - 1) * STEP
        };
        *buffer = format_inches(FixedPoint::from_raw(next.clamp(min, MAX_INDENT_RAW)));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingDelete {
    pub(crate) index: usize,
    pub(crate) target: ElementTypeKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ElementsDraft {
    pub(crate) document_identity: Arc<()>,
    pub(crate) expected: Vec<ElementDefinition>,
    pub(crate) updated: Vec<ElementDefinition>,
    pub(crate) fields: Vec<ElementDraftFields>,
    pub(crate) font_families: Vec<String>,
    pub(crate) error: Option<String>,
    pub(crate) removed: Vec<ElementTypeRemapping>,
    pub(crate) pending_delete: Option<PendingDelete>,
    pub(crate) reveal_selection: bool,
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
            .map(|definition| {
                ElementDraftFields::new(definition, platform, Some(definition.key.clone()))
            })
            .collect();
        let mut font_families = system_families;
        font_families.push(SCREENPLAY_FAMILY.to_owned());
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
            removed: Vec::new(),
            pending_delete: None,
            reveal_selection: false,
        }
    }

    fn retarget(&mut self, old: &ElementTypeKey, new: &ElementTypeKey) {
        for behavior in self
            .updated
            .iter_mut()
            .map(|definition| &mut definition.behavior)
        {
            for key in [&mut behavior.return_key, &mut behavior.tab_key] {
                if key.as_ref() == Some(old) {
                    *key = Some(new.clone());
                }
            }
        }
        for remapping in self
            .removed
            .iter_mut()
            .filter(|remapping| &remapping.to == old)
        {
            remapping.to = new.clone();
        }
        if let Some(pending) = self
            .pending_delete
            .as_mut()
            .filter(|pending| &pending.target == old)
        {
            pending.target = new.clone();
        }
    }

    pub(crate) fn name_error(&self, index: usize) -> Option<&'static str> {
        let fields = self.fields.get(index)?;
        let name = fields.name.as_str();
        if name == self.updated.get(index)?.key.as_str() {
            return None;
        }
        if name.is_empty() {
            return Some("Element names cannot be empty.");
        }
        if name.len() > MAX_NEW_ELEMENT_KEY_BYTES
            || name.chars().any(char::is_control)
            || name.trim() != name
        {
            return Some("Element names are at most 128 bytes with no leading or trailing spaces.");
        }
        let lowered = name.to_lowercase();
        if self.updated.iter().enumerate().any(|(other, definition)| {
            other != index && definition.key.as_str().to_lowercase() == lowered
        }) {
            return Some("Element names must be unique.");
        }
        if self.expected.iter().any(|definition| {
            Some(&definition.key) != fields.origin.as_ref()
                && definition.key.as_str().to_lowercase() == lowered
        }) {
            return Some("That name belongs to another element until these changes are applied.");
        }
        None
    }

    pub(crate) fn apply_name(&mut self, index: usize) -> Option<ElementTypeKey> {
        let old = self.updated.get(index)?.key.clone();
        let name = &self.fields.get(index)?.name;
        if paginate_locked(&old) || name == old.as_str() || self.name_error(index).is_some() {
            return None;
        }
        let new = ElementTypeKey::new(name.clone()).ok()?;
        self.updated[index].key = new.clone();
        self.retarget(&old, &new);
        Some(new)
    }

    pub(crate) fn add_element(&mut self, platform: ShortcutPlatform) -> Option<ElementTypeKey> {
        if self.updated.len() >= MAX_DOCUMENT_ELEMENT_DEFINITIONS {
            return None;
        }
        let template = self
            .updated
            .iter()
            .find(|definition| definition.key.as_str() == "General")
            .or(self.updated.first())?;
        let taken = |name: &str| {
            let lowered = name.to_lowercase();
            self.updated
                .iter()
                .chain(&self.expected)
                .any(|definition| definition.key.as_str().to_lowercase() == lowered)
        };
        let name = std::iter::once("New Element".to_owned())
            .chain((2..).map(|n| format!("New Element {n}")))
            .find(|name| !taken(name))?;
        let key = ElementTypeKey::new(name).ok()?;
        let mut definition = template.clone();
        definition.key = key.clone();
        definition.behavior.shortcut = Some(String::new());
        definition.behavior.win_shortcut = Some(String::new());
        self.fields
            .push(ElementDraftFields::new(&definition, platform, None));
        self.updated.push(definition);
        self.reveal_selection = true;
        Some(key)
    }

    pub(crate) fn request_delete(&mut self, index: usize) {
        let Some(definition) = self.updated.get(index) else {
            return;
        };
        if paginate_locked(&definition.key) || self.updated.len() < 2 {
            return;
        }
        let others = || {
            self.updated
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .map(|(_, definition)| &definition.key)
        };
        let Some(target) = others()
            .find(|key| key.as_str() == "Action")
            .or_else(|| others().next())
            .cloned()
        else {
            return;
        };
        self.pending_delete = Some(PendingDelete { index, target });
    }

    pub(crate) fn confirm_delete(&mut self) -> Option<ElementTypeKey> {
        let PendingDelete { index, target } = self.pending_delete.take()?;
        let removed_key = self.updated.get(index)?.key.clone();
        if paginate_locked(&removed_key) || self.index_of(&target).is_none_or(|i| i == index) {
            return None;
        }
        self.updated.remove(index);
        let fields = self.fields.remove(index);
        self.retarget(&removed_key, &target);
        if let Some(origin) = fields.origin {
            self.removed.push(ElementTypeRemapping::new(origin, target));
        }
        self.updated
            .get(index.min(self.updated.len() - 1))
            .map(|definition| definition.key.clone())
    }

    pub(crate) fn remappings(&self) -> Vec<ElementTypeRemapping> {
        self.updated
            .iter()
            .zip(&self.fields)
            .filter_map(|(definition, fields)| {
                fields
                    .origin
                    .as_ref()
                    .filter(|origin| *origin != &definition.key)
                    .map(|origin| ElementTypeRemapping::new(origin.clone(), definition.key.clone()))
            })
            .chain(self.removed.iter().cloned())
            .collect()
    }

    pub(crate) fn index_of(&self, key: &ElementTypeKey) -> Option<usize> {
        self.updated
            .iter()
            .position(|definition| &definition.key == key)
    }

    pub(crate) fn validation_error(&self, platform: ShortcutPlatform) -> Option<String> {
        self.updated
            .iter()
            .zip(&self.fields)
            .enumerate()
            .find_map(|(index, (updated, fields))| {
                let expected = fields.origin.as_ref().and_then(|origin| {
                    self.expected
                        .iter()
                        .find(|definition| &definition.key == origin)
                });
                self.name_error(index)
                    .or_else(|| element_error(updated, expected, fields, platform))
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
    expected: Option<&ElementDefinition>,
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
    if expected.is_some_and(|expected| {
        updated.font == expected.font
            && updated.paragraph == expected.paragraph
            && updated.behavior == expected.behavior
            && updated.outline == expected.outline
    }) {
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
