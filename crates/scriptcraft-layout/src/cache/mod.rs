mod prepared;
mod wrap;

use crate::{
    geometry::{LayoutError, LayoutErrorKind, ScreenplayLayout},
    inputs::{
        BodyEditorPresentation, ContinuationLayoutInput, LayoutComposition, LayoutEnvironment,
        LayoutPurpose,
    },
};
use scriptcraft_model::formatting::SourceLayoutSettings;
use scriptcraft_model::{ElementDefinition, LayoutInputs, PageLayoutInputs, Project};
use scriptcraft_session::editing::EditingSession;
use std::sync::Arc;

pub(crate) use prepared::{
    prepare_body_for_layout, PreparedBodyCache, PreparedBodyEnvironment, PreparedBodyParagraph,
};

pub(crate) use wrap::ElementWrapCache;

/// Session-owned immutable layout cache shared by desktop adapters and
/// headless measurements. Revision, semantic project state, effective page
/// inputs, resolved typography, and composition are identity inputs. The
/// desktop zoom baseline is refreshed on a hit but is not canonical identity.
/// Viewport and paint/presentation state are excluded.
#[derive(Debug, Default)]
pub struct LayoutCache {
    revision: Option<u64>,
    inputs: Option<PageLayoutInputs>,
    source_settings: Option<SourceLayoutSettings>,
    layout_environment: Option<Arc<LayoutEnvironment>>,
    purpose: Option<LayoutPurpose>,
    composition: Option<LayoutComposition>,
    body_presentation: Option<BodyEditorPresentation>,
    continuation_input: Option<ContinuationLayoutInput>,
    dialogue_continuation: Option<scriptcraft_model::DialogueContinuationSettings>,
    definition_registry: Option<Vec<ElementDefinition>>,
    layout: Option<Arc<ScreenplayLayout>>,
    project_identity: Option<Arc<()>>,
    element_wraps: ElementWrapCache,
    prepared_body: PreparedBodyCache,
}

impl LayoutCache {
    pub fn get_or_build_body_editor_for_session_with_relationship_snapshot_and_environment(
        &mut self,
        session: &EditingSession,
        snapshot: &scriptcraft_session::editing::SpeechRelationshipSnapshot,
        presentation: &BodyEditorPresentation,
        environment: &LayoutEnvironment,
    ) -> Result<(Arc<ScreenplayLayout>, bool), LayoutError> {
        self.get_or_build_with_environment(
            session.revision(),
            session.project(),
            session.layout_inputs(),
            LayoutPurpose::Editor,
            LayoutComposition::BodyEditor,
            presentation.clone(),
            environment,
            Some(ContinuationLayoutInput::from_snapshot(
                session.project(),
                snapshot,
            )),
        )
    }

    pub fn get_or_build_title_page_editor_for_session_with_environment(
        &mut self,
        session: &EditingSession,
        environment: &LayoutEnvironment,
    ) -> Result<(Arc<ScreenplayLayout>, bool), LayoutError> {
        self.get_or_build_with_environment(
            session.revision(),
            session.project(),
            session.layout_inputs(),
            LayoutPurpose::Editor,
            LayoutComposition::TitlePageEditor,
            BodyEditorPresentation::default(),
            environment,
            None,
        )
    }

    fn get_or_build_with_environment(
        &mut self,
        revision: u64,
        project: &Project,
        inputs: &LayoutInputs,
        purpose: LayoutPurpose,
        composition: LayoutComposition,
        body_presentation: BodyEditorPresentation,
        layout_environment: &LayoutEnvironment,
        continuation_input: Option<ContinuationLayoutInput>,
    ) -> Result<(Arc<ScreenplayLayout>, bool), LayoutError> {
        let mut source_settings = project
            .preservation
            .as_ref()
            .map(|preservation| preservation.source_layout_settings().clone())
            .unwrap_or_default();
        source_settings
            .direct_paragraph_overrides
            .extend(project.direct_paragraph_overrides.clone());
        let same_document = self
            .project_identity
            .as_ref()
            .is_some_and(|identity| Arc::ptr_eq(identity, project.layout_identity()));
        if self.project_identity.is_some() && !same_document {
            self.revision = None;
            self.inputs = None;
            self.source_settings = None;
            self.layout_environment = None;
            self.purpose = None;
            self.composition = None;
            self.body_presentation = None;
            self.continuation_input = None;
            self.dialogue_continuation = None;
            self.definition_registry = None;
            self.layout = None;
            self.element_wraps.clear();
            self.prepared_body.clear();
        }
        let current_definitions = project
            .element_definitions()
            .iter()
            .cloned()
            .collect::<Vec<_>>();
        let definition_registry_matches =
            self.definition_registry.as_ref() == Some(&current_definitions);
        if self
            .definition_registry
            .as_ref()
            .is_some_and(|cached| cached != &current_definitions)
        {
            self.element_wraps.clear();
            self.prepared_body.clear();
        }
        let environment_matches = self.layout_environment.as_deref() == Some(layout_environment);
        let layout_environment = match &self.layout_environment {
            Some(cached) if environment_matches => cached.clone(),
            _ => Arc::new(layout_environment.clone()),
        };
        self.prepared_body
            .set_layout_environment(Some(layout_environment.clone()));
        self.element_wraps
            .set_layout_environment(Some(layout_environment.clone()));
        let source_settings_match = self
            .source_settings
            .as_ref()
            .is_some_and(|cached| cached == &source_settings);
        let page_inputs = inputs.page_only();
        let continuation_input = match continuation_input {
            Some(input) => input,
            None if composition == LayoutComposition::TitlePageEditor => {
                ContinuationLayoutInput::unaffected()
            }
            None => ContinuationLayoutInput::fresh(project)?,
        };
        let dialogue_continuation = project.dialogue_continuation().clone();
        let cache_keys_match = self.revision == Some(revision)
            && self.inputs.as_ref() == Some(&page_inputs)
            && source_settings_match
            && environment_matches
            && definition_registry_matches
            && same_document
            && self.purpose == Some(purpose)
            && self.composition == Some(composition)
            && self.body_presentation.as_ref() == Some(&body_presentation)
            && self.continuation_input.as_ref() == Some(&continuation_input)
            && self.dialogue_continuation.as_ref() == Some(&dialogue_continuation);
        if cache_keys_match {
            return self
                .layout
                .clone()
                .ok_or(LayoutError {
                    kind: LayoutErrorKind::NoGeometry,
                })
                .map(|layout| (layout_with_current_font_size(layout, inputs), true));
        }
        self.element_wraps.start_generation();
        self.prepared_body.start_generation();
        let layout = match ScreenplayLayout::build_with_effective_inputs_for_purpose_internal(
            project,
            inputs,
            &source_settings,
            purpose,
            composition,
            Some(&mut self.element_wraps),
            Some(&mut self.prepared_body),
            true,
            &body_presentation,
            layout_environment.clone(),
            continuation_input.clone(),
        ) {
            Ok(layout) => Arc::new(layout),
            Err(error) => {
                // Do not retain partial lower-level products from a failed
                // complete-layout construction.
                self.element_wraps.clear();
                self.prepared_body.clear();
                return Err(error);
            }
        };
        self.element_wraps.evict_if_needed();
        self.prepared_body.evict_if_needed();
        self.revision = Some(revision);
        self.inputs = Some(page_inputs);
        self.source_settings = Some(source_settings);
        self.layout_environment = Some(layout_environment);
        self.purpose = Some(purpose);
        self.composition = Some(composition);
        self.body_presentation = Some(body_presentation);
        self.continuation_input = Some(continuation_input);
        self.dialogue_continuation = Some(dialogue_continuation);
        self.definition_registry = Some(current_definitions);
        self.layout = Some(layout.clone());
        self.project_identity = Some(project.layout_identity().clone());
        Ok((layout, false))
    }
}

fn layout_with_current_font_size(
    layout: Arc<ScreenplayLayout>,
    inputs: &LayoutInputs,
) -> Arc<ScreenplayLayout> {
    if layout.inputs.font_size == inputs.font_size {
        return layout;
    }
    // The desktop zoom baseline is presented through LayoutInputs but is not a
    // canonical geometry determinant. Refresh only that projection on a hit.
    let mut projected = layout.as_ref().clone();
    projected.inputs.font_size = inputs.font_size;
    Arc::new(projected)
}
