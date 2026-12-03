use super::beat_board::{
    order_graph, register_new_graph, register_paragraph, remove_deleted_card_graph,
    valid_sent_rect, BeatParagraphIdAllocators, BeatSelection,
};
use super::body_fragment::{insert_fragment_at, BodyFragment, BodyFragmentParagraph};
use super::candidate::MutationValidationScope;
use super::text::replace_range;
use super::{EditError, EditingSession, Selection};
use scriptcraft_model::formatted_text::{
    beat_paragraph_direct_overrides, complete_alt_run_projection,
    complete_definition_paragraph_overrides, match_element_definition, normalize_runs,
    sparse_alt_run_projection,
};
use scriptcraft_model::formatting::{SourceParagraphOverrides, SourceParagraphSpec};
use scriptcraft_model::{
    BeatBoard, BeatCard, BeatParagraph, BeatRect, BoardFixed, ModelError, TextRun,
    BOARD_SNAP_INCREMENT, MAX_CARD_HEIGHT, MIN_CARD_HEIGHT,
};

type PreparedParagraph = (String, Vec<TextRun>, SourceParagraphOverrides);

impl EditingSession {
    pub fn send_selection_to_beat_board(&mut self) -> Result<(), EditError> {
        let fragment = self
            .body_selection_fragment()
            .ok_or(EditError::InvalidSelection)?;
        let definitions = self.project.element_definitions();
        let prepared = fragment
            .paragraphs
            .iter()
            .map(|paragraph| {
                let definition = definitions.get(&paragraph.element_type).ok_or_else(|| {
                    EditError::Model(ModelError::MissingElementDefinition(
                        paragraph.element_type.clone(),
                    ))
                })?;
                let runs = if paragraph.text.is_empty() {
                    Vec::new()
                } else {
                    complete_alt_run_projection(definition, &paragraph.text, &paragraph.runs)
                        .map_err(EditError::FormattedText)?
                };
                let base = complete_definition_paragraph_overrides(definition);
                let settings = match paragraph.direct {
                    Some(d) => SourceParagraphOverrides {
                        paragraph: SourceParagraphSpec {
                            alignment: d.paragraph.alignment.or(base.paragraph.alignment),
                            first_indent: d.paragraph.first_indent.or(base.paragraph.first_indent),
                            left_indent: d.paragraph.left_indent.or(base.paragraph.left_indent),
                            right_indent: d.paragraph.right_indent.or(base.paragraph.right_indent),
                            leading: d.paragraph.leading.or(base.paragraph.leading),
                            space_before: d.paragraph.space_before.or(base.paragraph.space_before),
                            spacing: d.paragraph.spacing.or(base.paragraph.spacing),
                        },
                        starts_new_page: d.starts_new_page.or(base.starts_new_page),
                    },
                    None => base,
                };
                Ok((paragraph.text.clone(), runs, settings))
            })
            .collect::<Result<Vec<PreparedParagraph>, EditError>>()?;
        let rect = sent_card_rect(self.project.beat_board(), &prepared);
        self.mutate_structural(
            MutationValidationScope::Complete,
            |project, selection, _, _| {
                let mut board = project.beat_board().clone();
                if !valid_sent_rect(rect, &board) {
                    return Err(EditError::InvalidElement);
                }
                let mut ids = BeatParagraphIdAllocators::new(project)?;
                let card_id = ids.stable.allocate("beat-card")?;
                if board.foreign_id.is_none() {
                    board.foreign_id = Some(
                        ids.durable
                            .allocate()
                            .map_err(|_| EditError::InvalidElement)?,
                    );
                }
                let card_foreign_id = ids
                    .durable
                    .allocate()
                    .map_err(|_| EditError::InvalidElement)?;
                let mut paragraphs = Vec::with_capacity(prepared.len());
                let mut allocated = Vec::with_capacity(prepared.len());
                for (text, runs, settings) in &prepared {
                    let (id, foreign) = ids.allocate()?;
                    allocated.push(foreign.clone());
                    paragraphs.push(BeatParagraph {
                        id,
                        foreign_id: Some(foreign),
                        source_paragraph_ordinal: None,
                        text: text.clone(),
                        runs: runs.clone(),
                        direct_settings: *settings,
                    });
                }
                board.cards.push(BeatCard {
                    id: card_id.clone(),
                    foreign_id: card_foreign_id.clone(),
                    title: String::new(),
                    color: None,
                    paragraphs,
                    rect,
                    story_map_placement: None,
                });
                board.card_creation_order.push(card_id);
                let (first, rest) = allocated.split_first().ok_or(EditError::InvalidElement)?;
                register_new_graph(
                    project,
                    board
                        .foreign_id
                        .as_deref()
                        .ok_or(EditError::InvalidElement)?,
                    &card_foreign_id,
                    first,
                )?;
                for id in rest {
                    register_paragraph(project, id)?;
                }
                order_graph(project, &board);
                project.replace_beat_board(board)?;
                let (start, end) = selection.ordered();
                replace_range(project, start, end, "")?;
                Ok(Selection::caret(start))
            },
        )
    }

    pub fn send_beat_card_to_script(&mut self) -> Result<(), EditError> {
        let (BeatSelection::Card { card } | BeatSelection::Text { card, .. }) =
            self.beat_selection.clone()
        else {
            return Err(EditError::InvalidSelection);
        };
        let source = self
            .project
            .beat_board()
            .cards
            .iter()
            .find(|item| item.id == card)
            .ok_or(EditError::InvalidSelection)?;
        let definitions = self.project.element_definitions();
        let fallback = definitions
            .get_by_label("General")
            .ok_or(EditError::InvalidElement)?
            .key
            .clone();
        let key_for = |label: &str| {
            definitions
                .get_by_label(label)
                .map_or_else(|| fallback.clone(), |definition| definition.key.clone())
        };
        let mut paragraphs = Vec::new();
        if !source.title.is_empty() {
            paragraphs.push(BodyFragmentParagraph {
                element_type: key_for("Outline 1"),
                text: source.title.clone(),
                runs: Vec::new(),
                direct: None,
            });
        }
        for paragraph in &source.paragraphs {
            let (text, runs) = (&paragraph.text, &paragraph.runs);
            let fragment =
                match match_element_definition(definitions, &paragraph.direct_settings, text, runs)
                {
                    Some(definition) => BodyFragmentParagraph {
                        element_type: definition.key.clone(),
                        text: text.clone(),
                        runs: sparse_alt_run_projection(definition, text, runs)
                            .map_err(EditError::FormattedText)?,
                        direct: beat_paragraph_direct_overrides(
                            definition,
                            &paragraph.direct_settings,
                        ),
                    },
                    None if text.is_empty() => continue,
                    None => {
                        let stripped = runs
                            .iter()
                            .map(|run| TextRun {
                                text: run.text.clone(),
                                attributes: run
                                    .attributes
                                    .iter()
                                    .filter(|attribute| {
                                        !DEFAULT_BEAT_RUN_ATTRIBUTES.contains(&(
                                            attribute.name.as_str(),
                                            attribute.value.as_str(),
                                        ))
                                    })
                                    .cloned()
                                    .collect(),
                            })
                            .collect::<Vec<_>>();
                        BodyFragmentParagraph {
                            element_type: key_for("Summary"),
                            text: text.clone(),
                            runs: normalize_runs(text, &stripped)
                                .map_err(EditError::FormattedText)?,
                            direct: None,
                        }
                    }
                };
            paragraphs.push(fragment);
        }
        if paragraphs.is_empty() {
            return Err(EditError::InvalidSelection);
        }
        self.mutate_structural(
            MutationValidationScope::Complete,
            |project, selection, _, _| {
                let mut board = project.beat_board().clone();
                let index = board
                    .cards
                    .iter()
                    .position(|item| item.id == card)
                    .ok_or(EditError::InvalidSelection)?;
                let deleted = board.cards.remove(index);
                board.card_creation_order.retain(|id| id != &card);
                remove_deleted_card_graph(project, board.foreign_id.as_deref(), &deleted)?;
                project.replace_beat_board(board)?;
                insert_fragment_at(
                    project,
                    selection.focus,
                    &BodyFragment {
                        paragraphs: paragraphs.clone(),
                        inline: false,
                    },
                )
            },
        )?;
        self.beat_selection = BeatSelection::None;
        self.mark_mutated();
        Ok(())
    }
}

const DEFAULT_BEAT_RUN_ATTRIBUTES: [(&str, &str); 5] = [
    ("AdornmentStyle", "0"),
    ("Font", "Arial"),
    ("RevisionID", "0"),
    ("Size", "12"),
    ("Style", ""),
];

fn sent_card_rect(board: &BeatBoard, paragraphs: &[PreparedParagraph]) -> BeatRect {
    let step = BOARD_SNAP_INCREMENT.raw();
    let board_w = board.width.raw();
    let board_h = board.height.raw();
    let width = 635_000.min(board_w);

    let content: i64 = paragraphs
        .iter()
        .enumerate()
        .map(|(i, (text, runs, settings))| {
            let spec = &settings.paragraph;
            let size = runs
                .first()
                .and_then(|run| run.attributes.iter().find(|a| a.name == "Size"))
                .and_then(|a| a.value.parse::<f64>().ok())
                .map_or(120, |v| (v * 10.0).round() as i64)
                .max(1);
            let left = spec
                .left_indent
                .map_or(0, |v| v.raw())
                .saturating_sub(4_800)
                .max(1_200);
            let wrap = (62_300 - left).max(3_600);
            let columns = (wrap / (size * 6)).max(1);
            let lines = (text.chars().count() as i64 + columns - 1) / columns;
            let before = if i > 0 {
                spec.space_before.map_or(0, |v| v.raw())
            } else {
                0
            };
            lines.max(1) * size * 12 + before
        })
        .sum();
    let height_px = (5_200 + content + 99) / 100;
    let height = (height_px * 1_000)
        .clamp(MIN_CARD_HEIGHT.raw(), MAX_CARD_HEIGHT.raw())
        .min(board_h);

    let snap = |v: i64| (v.max(0) + step / 2) / step * step;
    let (left, top) = board
        .cards
        .iter()
        .max_by_key(|card| (card.rect.top, card.rect.left))
        .map_or((step, step), |card| {
            (
                snap(card.rect.left.raw()) + step,
                snap(card.rect.top.raw()) + step,
            )
        });
    let left = left.clamp(0, (board_w - width).max(0) / step * step);
    let top = top.clamp(0, (board_h - height).max(0) / step * step);
    BeatRect {
        left: BoardFixed::from_milli_pixels(left),
        top: BoardFixed::from_milli_pixels(top),
        width: BoardFixed::from_milli_pixels(width),
        height: BoardFixed::from_milli_pixels(height),
    }
}
