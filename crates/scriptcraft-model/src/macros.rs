use crate::{ElementTypeKey, ModelError};

pub const MACRO_SLOT_COUNT: usize = 20;
pub const MAX_MACRO_NAME_BYTES: usize = 128;
pub const MAX_MACRO_TEXT_BYTES: usize = 1_024;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MacroSlot {
    name: String,
    text: String,
    element: Option<ElementTypeKey>,
    transition: Option<ElementTypeKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MacroSettings {
    slots: [MacroSlot; MACRO_SLOT_COUNT],
}

impl MacroSlot {
    pub fn new(
        name: String,
        text: String,
        element: Option<ElementTypeKey>,
        transition: Option<ElementTypeKey>,
    ) -> Result<Self, ModelError> {
        let slot = Self {
            name,
            text,
            element,
            transition,
        };
        slot.validate()?;
        Ok(slot)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn element(&self) -> Option<&ElementTypeKey> {
        self.element.as_ref()
    }

    pub fn transition(&self) -> Option<&ElementTypeKey> {
        self.transition.as_ref()
    }

    pub fn valid_text(value: &str, max_bytes: usize) -> bool {
        value.len() <= max_bytes
            && value.chars().all(|c| {
                !c.is_control()
                    && matches!(
                        c,
                        '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}'
                    )
            })
    }

    fn validate(&self) -> Result<(), ModelError> {
        let none_key =
            |key: &Option<ElementTypeKey>| key.as_ref().is_some_and(|k| k.as_str() == "None");
        if Self::valid_text(&self.name, MAX_MACRO_NAME_BYTES)
            && Self::valid_text(&self.text, MAX_MACRO_TEXT_BYTES)
            && !none_key(&self.element)
            && !none_key(&self.transition)
        {
            Ok(())
        } else {
            Err(ModelError::InvalidMacroValue)
        }
    }
}

impl MacroSettings {
    pub fn new(slots: [MacroSlot; MACRO_SLOT_COUNT]) -> Result<Self, ModelError> {
        let settings = Self { slots };
        settings.validate()?;
        Ok(settings)
    }

    pub fn slots(&self) -> &[MacroSlot; MACRO_SLOT_COUNT] {
        &self.slots
    }

    pub fn slot(&self, index: usize) -> Option<&MacroSlot> {
        self.slots.get(index)
    }

    pub(crate) fn validate(&self) -> Result<(), ModelError> {
        self.slots.iter().try_for_each(MacroSlot::validate)
    }
}
