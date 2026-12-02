use eframe::egui::{self, Color32};

use super::tokens::{Tokens, Typeface};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum AppearanceMode {
    #[default]
    System,
    Day,
    Night,
    Midnight,
}

impl AppearanceMode {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Day => "Day Mode",
            Self::Night => "Night Mode",
            Self::Midnight => "Midnight Mode",
        }
    }

    fn theme_preference(self) -> egui::ThemePreference {
        match self {
            Self::System => egui::ThemePreference::System,
            Self::Day => egui::ThemePreference::Light,
            Self::Night | Self::Midnight => egui::ThemePreference::Dark,
        }
    }
}

pub(crate) type AppliedAppearance = Option<(AppearanceMode, egui::Theme)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppearanceContext {
    Root,
    TitlePage,
    Elements,
    TemplateSelector,
    SmartTypeLists,
    Spelling,
    DialogueContinuation,
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AppearanceApplications {
    root: AppliedAppearance,
    title_page: AppliedAppearance,
    elements: AppliedAppearance,
    template_selector: AppliedAppearance,
    smart_type_lists: AppliedAppearance,
    spelling: AppliedAppearance,
    dialogue_continuation: AppliedAppearance,
}

impl AppearanceApplications {
    pub(crate) fn get(self, context: AppearanceContext) -> AppliedAppearance {
        match context {
            AppearanceContext::Root => self.root,
            AppearanceContext::TitlePage => self.title_page,
            AppearanceContext::Elements => self.elements,
            AppearanceContext::TemplateSelector => self.template_selector,
            AppearanceContext::SmartTypeLists => self.smart_type_lists,
            AppearanceContext::Spelling => self.spelling,
            AppearanceContext::DialogueContinuation => self.dialogue_continuation,
        }
    }

    pub(crate) fn set(&mut self, context: AppearanceContext, applied: AppliedAppearance) {
        match context {
            AppearanceContext::Root => self.root = applied,
            AppearanceContext::TitlePage => self.title_page = applied,
            AppearanceContext::Elements => self.elements = applied,
            AppearanceContext::TemplateSelector => self.template_selector = applied,
            AppearanceContext::SmartTypeLists => self.smart_type_lists = applied,
            AppearanceContext::Spelling => self.spelling = applied,
            AppearanceContext::DialogueContinuation => self.dialogue_continuation = applied,
        }
    }

    pub(crate) fn clear(&mut self, context: AppearanceContext) {
        self.set(context, None);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolvedAppearance {
    Day,
    Night,
    Midnight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PagePalette {
    pub(crate) paper: Color32,
    pub(crate) text: Color32,
    pub(crate) subdued_text: Color32,
    pub(crate) border: Color32,
    pub(crate) note_internal_separator: Color32,
    pub(crate) selection: Color32,
    pub(crate) selection_text: Color32,
    pub(crate) selection_boundary: Color32,
    pub(crate) dual_dialogue_boundary: Color32,
    pub(crate) caret: Color32,
    pub(crate) ime_text: Color32,
    pub(crate) scrollbar_background: Color32,
    pub(crate) scrollbar_neutral: Color32,
    pub(crate) scrollbar_hovered: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BeatPaintPalette {
    pub(crate) grid: Color32,
    pub(crate) unselected_card_border: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StoryMapPalette {
    pub(crate) strip_background: Color32,
    pub(crate) lane_background: Color32,
    pub(crate) label_background: Color32,
    pub(crate) label_foreground: Color32,
    pub(crate) text_foreground: Color32,
    pub(crate) separator: Color32,
    pub(crate) ruler_mark: Color32,
    pub(crate) overflow_ruler_mark: Color32,
    pub(crate) beat_fill: Color32,
    pub(crate) beat_title: Color32,
    pub(crate) beat_drag_fill: Color32,
    pub(crate) beat_drag_border: Color32,
    pub(crate) beat_drag_title: Color32,
    pub(crate) beat_carried_fill: Color32,
    pub(crate) beat_carried_border: Color32,
    pub(crate) beat_carried_title: Color32,
    pub(crate) beat_displaced_fill: Color32,
    pub(crate) beat_displaced_border: Color32,
    pub(crate) beat_displaced_title: Color32,
    pub(crate) beat_propagated_fill: Color32,
    pub(crate) beat_propagated_border: Color32,
    pub(crate) beat_propagated_title: Color32,
    pub(crate) beat_rejected_fill: Color32,
    pub(crate) beat_rejected_border: Color32,
    pub(crate) beat_rejected_title: Color32,
    pub(crate) scene_fill: Color32,
    pub(crate) scene_border: Color32,
    pub(crate) scene_heading: Color32,
    pub(crate) scene_caret: Color32,
    pub(crate) scene_preview_body: Color32,
    pub(crate) scene_preview_border: Color32,
    pub(crate) scene_preview_notch: Color32,
    pub(crate) scene_preview_text: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ToolbarPalette {
    pub(crate) background: Color32,
    pub(crate) border: Color32,
    pub(crate) formatting_separator: Color32,
    pub(crate) foreground: Color32,
    pub(crate) disabled_foreground: Color32,
    pub(crate) hover_fill: Color32,
    pub(crate) selected_fill: Color32,
    pub(crate) hover_foreground: Color32,
    pub(crate) pressed_fill: Color32,
    pub(crate) open_fill: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScriptWorkspacePalette {
    pub(crate) background: Color32,
    pub(crate) page: PagePalette,
    pub(crate) beat: BeatPaintPalette,
    pub(crate) editor_scrollbar: EditorScrollbarPalette,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EditorScrollbarPalette {
    pub(crate) track: Color32,
    pub(crate) resting_handle: Color32,
    pub(crate) hovered_handle: Color32,
    pub(crate) dragged_handle: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StatusPalette {
    pub(crate) background: Color32,
    pub(crate) border: Color32,
    pub(crate) foreground: Color32,
    pub(crate) center_foreground: Color32,
    pub(crate) hover_fill: Color32,
    pub(crate) hover_foreground: Color32,
    pub(crate) slider_rail: Color32,
    pub(crate) slider_trailing_fill: Color32,
    pub(crate) slider_knob: Color32,
    pub(crate) slider_knob_hover: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ControlPalette {
    pub(crate) noninteractive_fill: Color32,
    pub(crate) noninteractive_weak_fill: Color32,
    pub(crate) noninteractive_foreground: Color32,
    pub(crate) noninteractive_border: Color32,
    pub(crate) inactive_fill: Color32,
    pub(crate) inactive_weak_fill: Color32,
    pub(crate) inactive_foreground: Color32,
    pub(crate) inactive_border: Color32,
    pub(crate) hovered_fill: Color32,
    pub(crate) hovered_weak_fill: Color32,
    pub(crate) hovered_foreground: Color32,
    pub(crate) hovered_border: Color32,
    pub(crate) active_fill: Color32,
    pub(crate) active_weak_fill: Color32,
    pub(crate) active_foreground: Color32,
    pub(crate) active_border: Color32,
    pub(crate) open_fill: Color32,
    pub(crate) open_weak_fill: Color32,
    pub(crate) open_foreground: Color32,
    pub(crate) open_border: Color32,
    pub(crate) selection_fill: Color32,
    pub(crate) selection_foreground: Color32,
    pub(crate) text_cursor: Color32,
    pub(crate) weak_foreground: Color32,
    pub(crate) hyperlink: Color32,
    pub(crate) faint_background: Color32,
    pub(crate) extreme_background: Color32,
    pub(crate) text_edit_background: Color32,
    pub(crate) code_background: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OverlayPalette {
    pub(crate) window_background: Color32,
    pub(crate) window_border: Color32,
    pub(crate) window_shadow: Color32,
    pub(crate) popup_shadow: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FeedbackPalette {
    pub(crate) warning: Color32,
    pub(crate) error: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ApplicationPalette {
    pub(crate) toolbar: ToolbarPalette,
    pub(crate) script_workspace: ScriptWorkspacePalette,
    pub(crate) story_map: StoryMapPalette,
    pub(crate) status: StatusPalette,
    pub(crate) controls: ControlPalette,
    pub(crate) overlays: OverlayPalette,
    pub(crate) feedback: FeedbackPalette,
}

impl ApplicationPalette {
    pub(crate) fn for_appearance(appearance: ResolvedAppearance) -> Self {
        Self::from_tokens(&Tokens::new(appearance, Typeface::chrome()))
    }

    fn from_tokens(t: &Tokens) -> Self {
        let c = t.colors;
        let appearance = t.appearance;
        let dark = t.is_dark();
        let page = match appearance {
            ResolvedAppearance::Day => PagePalette {
                paper: Color32::WHITE,
                text: Color32::from_rgb(32, 32, 32),
                subdued_text: Color32::from_rgb(98, 98, 98),
                border: Color32::from_rgb(189, 189, 189),
                note_internal_separator: Color32::from_rgb(189, 189, 189),
                selection: Color32::from_rgb(56, 109, 177),
                selection_text: Color32::WHITE,
                selection_boundary: Color32::from_rgb(0, 83, 125),
                dual_dialogue_boundary: Color32::from_rgb(142, 153, 163),
                caret: Color32::from_rgb(32, 32, 32),
                ime_text: Color32::from_rgb(76, 42, 122),
                scrollbar_background: Color32::from_rgb(246, 246, 246),
                scrollbar_neutral: Color32::from_rgb(175, 175, 175),
                scrollbar_hovered: Color32::from_rgb(125, 125, 125),
            },
            ResolvedAppearance::Night => PagePalette {
                paper: Color32::from_rgb(69, 69, 69),
                text: Color32::from_rgb(238, 238, 238),
                subdued_text: Color32::from_rgb(156, 163, 173),
                border: Color32::from_rgb(10, 10, 10),
                note_internal_separator: Color32::from_rgb(176, 176, 176),
                selection: Color32::from_rgb(75, 117, 163),
                selection_text: Color32::WHITE,
                selection_boundary: Color32::from_rgb(192, 222, 255),
                dual_dialogue_boundary: Color32::from_rgb(143, 153, 163),
                caret: Color32::from_rgb(238, 238, 238),
                ime_text: Color32::from_rgb(211, 194, 255),
                scrollbar_background: Color32::from_rgb(33, 33, 33),
                scrollbar_neutral: Color32::from_rgb(100, 100, 100),
                scrollbar_hovered: Color32::from_rgb(150, 150, 150),
            },
            ResolvedAppearance::Midnight => PagePalette {
                paper: Color32::from_rgb(32, 32, 32),
                text: Color32::from_rgb(238, 240, 244),
                subdued_text: Color32::from_rgb(156, 163, 173),
                border: Color32::from_rgb(20, 20, 20),
                note_internal_separator: Color32::from_rgb(176, 176, 176),
                selection: Color32::from_rgb(75, 117, 163),
                selection_text: Color32::WHITE,
                selection_boundary: Color32::from_rgb(192, 222, 255),
                dual_dialogue_boundary: Color32::from_rgb(124, 135, 146),
                caret: Color32::from_rgb(238, 240, 244),
                ime_text: Color32::from_rgb(211, 194, 255),
                scrollbar_background: Color32::from_rgb(33, 33, 33),
                scrollbar_neutral: Color32::from_rgb(100, 100, 100),
                scrollbar_hovered: Color32::from_rgb(150, 150, 150),
            },
        };
        let beat = match appearance {
            ResolvedAppearance::Day => BeatPaintPalette {
                grid: Color32::from_rgb(189, 189, 189),
                unselected_card_border: Color32::from_rgb(189, 189, 189),
            },
            ResolvedAppearance::Night => BeatPaintPalette {
                grid: Color32::from_rgb(80, 80, 80),
                unselected_card_border: Color32::from_rgb(105, 105, 105),
            },
            ResolvedAppearance::Midnight => BeatPaintPalette {
                grid: Color32::from_rgb(50, 50, 50),
                unselected_card_border: Color32::from_rgb(80, 80, 80),
            },
        };
        let (story_map_lane_background, story_map_separator) = match appearance {
            ResolvedAppearance::Day => (
                Color32::from_rgb(245, 245, 245),
                Color32::from_rgb(250, 250, 250),
            ),
            ResolvedAppearance::Night => {
                (Color32::from_rgb(42, 42, 42), Color32::from_rgb(48, 48, 48))
            }
            ResolvedAppearance::Midnight => {
                (Color32::from_rgb(20, 20, 20), Color32::from_rgb(23, 23, 23))
            }
        };
        let open_fill = if dark { c.surface_raised } else { c.fill_hover };
        let feedback = FeedbackPalette {
            warning: c.warning,
            error: c.danger,
        };

        Self {
            toolbar: ToolbarPalette {
                background: c.bar,
                border: c.bar_border,
                formatting_separator: c.separator,
                foreground: c.text_secondary,
                disabled_foreground: c.text_disabled,
                hover_fill: c.fill_hover,
                selected_fill: c.fill_selected,
                hover_foreground: c.text,
                pressed_fill: c.fill_pressed,
                open_fill,
            },
            script_workspace: ScriptWorkspacePalette {
                background: c.workspace,
                page,
                beat,
                editor_scrollbar: EditorScrollbarPalette {
                    track: page.scrollbar_background,
                    resting_handle: page.scrollbar_neutral,
                    hovered_handle: page.scrollbar_hovered,
                    dragged_handle: page.scrollbar_hovered,
                },
            },
            story_map: StoryMapPalette {
                strip_background: c.workspace,
                lane_background: story_map_lane_background,
                label_background: c.workspace,
                label_foreground: page.text,
                text_foreground: page.text,
                separator: story_map_separator,
                ruler_mark: page.subdued_text,
                overflow_ruler_mark: feedback.error,
                beat_fill: page.paper,
                beat_title: page.text,
                beat_drag_fill: alpha_color(page.selection, 112.0 / 255.0),
                beat_drag_border: page.selection_boundary,
                beat_drag_title: page.text,
                beat_carried_fill: alpha_color(page.selection, 72.0 / 255.0),
                beat_carried_border: alpha_color(page.selection_boundary, 0.78),
                beat_carried_title: page.text,
                beat_displaced_fill: alpha_color(feedback.warning, 72.0 / 255.0),
                beat_displaced_border: feedback.warning,
                beat_displaced_title: page.text,
                beat_propagated_fill: alpha_color(page.selection_boundary, 56.0 / 255.0),
                beat_propagated_border: page.selection_boundary,
                beat_propagated_title: page.text,
                beat_rejected_fill: alpha_color(feedback.error, 72.0 / 255.0),
                beat_rejected_border: feedback.error,
                beat_rejected_title: page.text,
                scene_fill: page.paper,
                scene_border: beat.unselected_card_border,
                scene_heading: page.text,
                scene_caret: match appearance {
                    ResolvedAppearance::Day => Color32::from_rgb(0, 114, 229),
                    ResolvedAppearance::Night | ResolvedAppearance::Midnight => {
                        Color32::from_rgb(30, 144, 255)
                    }
                },
                scene_preview_body: page.paper,
                scene_preview_border: page.border,
                scene_preview_notch: page.paper,
                scene_preview_text: page.text,
            },
            status: StatusPalette {
                background: c.surface_sunken,
                border: if dark { c.surface_sunken } else { c.bar_border },
                foreground: c.text_secondary,
                center_foreground: c.text,
                hover_fill: c.fill_hover,
                hover_foreground: c.text,
                slider_rail: c.separator,
                slider_trailing_fill: c.accent,
                slider_knob: c.text_secondary,
                slider_knob_hover: c.text,
            },
            controls: ControlPalette {
                noninteractive_fill: c.surface,
                noninteractive_weak_fill: c.surface,
                noninteractive_foreground: if dark { c.text_weak } else { c.text_secondary },
                noninteractive_border: c.border,
                inactive_fill: c.fill,
                inactive_weak_fill: c.fill,
                inactive_foreground: c.text,
                inactive_border: c.border,
                hovered_fill: c.fill_hover,
                hovered_weak_fill: c.fill_hover,
                hovered_foreground: c.text,
                hovered_border: c.border_hover,
                active_fill: c.fill_pressed,
                active_weak_fill: c.fill_pressed,
                active_foreground: c.text,
                active_border: c.text,
                open_fill,
                open_weak_fill: open_fill,
                open_foreground: c.text,
                open_border: c.border,
                selection_fill: c.accent,
                selection_foreground: c.text_on_accent,
                text_cursor: c.text,
                weak_foreground: c.text_weak,
                hyperlink: c.focus,
                faint_background: c.workspace,
                extreme_background: t.neutral[0],
                text_edit_background: c.field,
                code_background: c.fill,
            },
            overlays: OverlayPalette {
                window_background: c.surface_raised,
                window_border: c.border,
                window_shadow: c.shadow,
                popup_shadow: c.shadow,
            },
            feedback,
        }
    }

    fn apply_to_visuals(self, visuals: &mut egui::Visuals) {
        let controls = self.controls;
        visuals.panel_fill = controls.noninteractive_fill;
        visuals.widgets.noninteractive.bg_fill = controls.noninteractive_fill;
        visuals.widgets.noninteractive.weak_bg_fill = controls.noninteractive_weak_fill;
        visuals.widgets.noninteractive.fg_stroke.color = controls.noninteractive_foreground;
        visuals.widgets.noninteractive.bg_stroke.color = controls.noninteractive_border;
        visuals.widgets.inactive.bg_fill = controls.inactive_fill;
        visuals.widgets.inactive.weak_bg_fill = controls.inactive_weak_fill;
        visuals.widgets.inactive.fg_stroke.color = controls.inactive_foreground;
        visuals.widgets.inactive.bg_stroke.color = controls.inactive_border;
        visuals.widgets.hovered.bg_fill = controls.hovered_fill;
        visuals.widgets.hovered.weak_bg_fill = controls.hovered_weak_fill;
        visuals.widgets.hovered.fg_stroke.color = controls.hovered_foreground;
        visuals.widgets.hovered.bg_stroke.color = controls.hovered_border;
        visuals.widgets.active.bg_fill = controls.active_fill;
        visuals.widgets.active.weak_bg_fill = controls.active_weak_fill;
        visuals.widgets.active.fg_stroke.color = controls.active_foreground;
        visuals.widgets.active.bg_stroke.color = controls.active_border;
        visuals.widgets.open.bg_fill = controls.open_fill;
        visuals.widgets.open.weak_bg_fill = controls.open_weak_fill;
        visuals.widgets.open.fg_stroke.color = controls.open_foreground;
        visuals.widgets.open.bg_stroke.color = controls.open_border;
        visuals.selection.bg_fill = controls.selection_fill;
        visuals.selection.stroke.color = controls.selection_foreground;
        visuals.text_cursor.stroke.color = controls.text_cursor;
        visuals.weak_text_color = Some(controls.weak_foreground);
        visuals.hyperlink_color = controls.hyperlink;
        visuals.faint_bg_color = controls.faint_background;
        visuals.extreme_bg_color = controls.extreme_background;
        visuals.text_edit_bg_color = Some(controls.text_edit_background);
        visuals.code.bg_color = controls.code_background;
        visuals.window_fill = self.overlays.window_background;
        visuals.window_stroke.color = self.overlays.window_border;
        visuals.window_shadow.color = self.overlays.window_shadow;
        visuals.popup_shadow.color = self.overlays.popup_shadow;
        visuals.warn_fg_color = self.feedback.warning;
        visuals.error_fg_color = self.feedback.error;
    }
}

fn alpha_color(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (f32::from(color.a()) * alpha).round().clamp(0.0, 255.0) as u8,
    )
}

fn visuals_for_appearance(appearance: ResolvedAppearance) -> egui::Visuals {
    let mut visuals = match appearance {
        ResolvedAppearance::Day => egui::Visuals::light(),
        ResolvedAppearance::Night | ResolvedAppearance::Midnight => egui::Visuals::dark(),
    };
    ApplicationPalette::for_appearance(appearance).apply_to_visuals(&mut visuals);
    visuals
}

pub(crate) fn resolved_appearance(mode: AppearanceMode, theme: egui::Theme) -> ResolvedAppearance {
    match mode {
        AppearanceMode::Day => ResolvedAppearance::Day,
        AppearanceMode::Night => ResolvedAppearance::Night,
        AppearanceMode::Midnight => ResolvedAppearance::Midnight,
        AppearanceMode::System => match theme {
            egui::Theme::Light => ResolvedAppearance::Day,
            egui::Theme::Dark => ResolvedAppearance::Night,
        },
    }
}

pub(crate) fn configure_appearance(
    ctx: &egui::Context,
    mode: AppearanceMode,
    currently_applied: AppliedAppearance,
) -> (egui::Theme, AppliedAppearance, ApplicationPalette) {
    let system_theme = ctx
        .system_theme()
        .unwrap_or_else(|| ctx.options(|options| options.fallback_theme));
    let (resolved_theme, applied, palette, _) =
        configure_appearance_for_theme(ctx, mode, currently_applied, system_theme);
    (resolved_theme, applied, palette)
}

fn configure_appearance_for_theme(
    ctx: &egui::Context,
    mode: AppearanceMode,
    currently_applied: AppliedAppearance,
    system_theme: egui::Theme,
) -> (egui::Theme, AppliedAppearance, ApplicationPalette, bool) {
    let resolved_theme = match mode {
        AppearanceMode::System => system_theme,
        AppearanceMode::Day => egui::Theme::Light,
        AppearanceMode::Night | AppearanceMode::Midnight => egui::Theme::Dark,
    };
    let applied = Some((mode, resolved_theme));
    let appearance = resolved_appearance(mode, resolved_theme);
    let palette = ApplicationPalette::for_appearance(appearance);
    let installed = currently_applied != applied;
    if installed {
        let dark_appearance = if mode == AppearanceMode::Midnight {
            ResolvedAppearance::Midnight
        } else {
            ResolvedAppearance::Night
        };
        ctx.set_visuals_of(
            egui::Theme::Light,
            visuals_for_appearance(ResolvedAppearance::Day),
        );
        ctx.set_visuals_of(egui::Theme::Dark, visuals_for_appearance(dark_appearance));
        ctx.set_theme(mode.theme_preference());
    }

    (resolved_theme, applied, palette, installed)
}
