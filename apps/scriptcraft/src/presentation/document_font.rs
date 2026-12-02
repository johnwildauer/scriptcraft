//! Desktop document-font ownership facade.
//!
//! Bundled startup registration, exact document preparation, and renderer
//! activation/readiness are implemented by separate private sibling modules.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use scriptcraft_model::Project;

use super::document_font_preparation::DocumentFontPreparation;
use super::renderer_font_registration::RendererFontRegistration;

pub(crate) use super::document_font_preparation::{FontPreparationError, PreparedDocumentFonts};

pub(crate) const COURIER_PRIME_FAMILY: &str = "Courier Prime";
const REGULAR_KEY: &str = "scriptcraft-courier-prime-regular";
const BOLD_KEY: &str = "scriptcraft-courier-prime-bold";
const ITALIC_KEY: &str = "scriptcraft-courier-prime-italic";
const BOLD_ITALIC_KEY: &str = "scriptcraft-courier-prime-bold-italic";

pub(crate) fn install(context: &egui::Context) -> DocumentFontStore {
    let mut definitions = FontDefinitions::default();
    let faces = courier_prime_faces();
    let families = [
        COURIER_PRIME_FAMILY,
        "Courier Prime Bold",
        "Courier Prime Italic",
        "Courier Prime Bold Italic",
    ];
    let keys = [REGULAR_KEY, BOLD_KEY, ITALIC_KEY, BOLD_ITALIC_KEY];
    for ((family, key), bytes) in families.into_iter().zip(keys).zip(faces) {
        definitions.font_data.insert(
            key.to_owned(),
            std::sync::Arc::new(FontData::from_static(bytes)),
        );
        definitions
            .families
            .insert(FontFamily::Name(family.into()), vec![key.to_owned()]);
    }
    crate::chrome::tokens::Typeface::register(&mut definitions);
    context.set_fonts(definitions);
    DocumentFontStore::default()
}

pub(super) fn courier_prime_faces() -> [&'static [u8]; 4] {
    [
        include_bytes!("../../../../fonts/CourierPrime/Courier Prime.ttf"),
        include_bytes!("../../../../fonts/CourierPrime/Courier Prime Bold.ttf"),
        include_bytes!("../../../../fonts/CourierPrime/Courier Prime Italic.ttf"),
        include_bytes!("../../../../fonts/CourierPrime/Courier Prime Bold Italic.ttf"),
    ]
}

#[derive(Debug, Default)]
pub(crate) struct DocumentFontStore {
    preparation: DocumentFontPreparation,
    renderer_registration: RendererFontRegistration,
}

impl DocumentFontStore {
    pub(crate) fn prepare_document(
        &mut self,
        project: &Project,
    ) -> Result<PreparedDocumentFonts, FontPreparationError> {
        self.preparation.prepare_document(project)
    }

    pub(crate) fn register_prepared_fonts(
        &mut self,
        context: &egui::Context,
        prepared: &PreparedDocumentFonts,
    ) -> Result<bool, FontPreparationError> {
        self.renderer_registration
            .register_prepared_fonts(context, prepared)
    }
}
