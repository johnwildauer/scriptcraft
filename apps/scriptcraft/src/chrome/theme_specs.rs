use super::theme::{BeatPaintPalette, PagePalette, ResolvedAppearance, RulerPalette};
use super::tokens::Colors;
use eframe::egui::Color32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ThemeSpec {
    pub(crate) name: &'static str,
    pub(crate) dark: bool,
    pub(crate) neutral: [Color32; 12],
    pub(crate) colors: Colors,
    pub(crate) page: PagePalette,
    pub(crate) beat: BeatPaintPalette,
    pub(crate) ruler: RulerPalette,
    pub(crate) story_map_lane: Color32,
    pub(crate) story_map_separator: Color32,
}

impl ThemeSpec {
    pub(crate) fn for_appearance(appearance: ResolvedAppearance) -> Self {
        match appearance {
            ResolvedAppearance::Day => day(),
            ResolvedAppearance::Night => night(),
            ResolvedAppearance::Midnight => midnight(),
        }
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const fn gray(level: u8) -> Color32 {
    Color32::from_gray(level)
}

fn day() -> ThemeSpec {
    let n = [255, 248, 239, 236, 230, 220, 208, 190, 165, 140, 90, 32].map(gray);
    let accent = rgb(56, 109, 177);
    ThemeSpec {
        name: "Day",
        dark: false,
        neutral: n,
        colors: Colors {
            workspace: n[2],
            bar: n[3],
            bar_border: n[6],
            surface: n[1],
            surface_raised: n[1],
            surface_sunken: n[1],
            field: n[0],
            fill: n[4],
            fill_hover: n[5],
            fill_pressed: n[8],
            fill_selected: n[6],
            thumb: n[0],
            separator: n[5],
            border: n[7],
            border_hover: n[10],
            text: n[11],
            text_secondary: n[10],
            text_weak: n[9],
            text_disabled: n[10].gamma_multiply(0.45),
            text_on_accent: Color32::WHITE,
            accent,
            accent_hover: rgb(48, 98, 163),
            accent_pressed: rgb(40, 86, 148),
            focus: rgb(0, 114, 229),
            danger: rgb(255, 0, 0),
            warning: rgb(255, 100, 0),
            success: rgb(38, 138, 78),
            shadow: Color32::from_black_alpha(25),
        },
        page: PagePalette {
            paper: Color32::WHITE,
            text: rgb(32, 32, 32),
            subdued_text: rgb(98, 98, 98),
            border: rgb(189, 189, 189),
            note_internal_separator: rgb(189, 189, 189),
            selection: accent,
            selection_text: Color32::WHITE,
            selection_boundary: rgb(0, 83, 125),
            dual_dialogue_boundary: rgb(142, 153, 163),
            caret: rgb(32, 32, 32),
            ime_text: rgb(76, 42, 122),
            scrollbar_background: rgb(246, 246, 246),
            scrollbar_neutral: rgb(175, 175, 175),
            scrollbar_hovered: rgb(125, 125, 125),
        },
        beat: BeatPaintPalette {
            grid: rgb(189, 189, 189),
            unselected_card_border: rgb(189, 189, 189),
        },
        ruler: RulerPalette {
            tick: gray(112),
            label: gray(80),
            marker_fill: gray(255),
            marker_outline: gray(64),
        },
        story_map_lane: rgb(245, 245, 245),
        story_map_separator: rgb(250, 250, 250),
    }
}

fn night() -> ThemeSpec {
    let n = [10, 33, 35, 44, 48, 54, 60, 72, 80, 140, 180, 238].map(gray);
    let accent = rgb(75, 117, 163);
    ThemeSpec {
        name: "Night",
        dark: true,
        neutral: n,
        colors: Colors {
            workspace: n[2],
            bar: n[5],
            bar_border: n[0],
            surface: n[3],
            surface_raised: n[4],
            surface_sunken: n[1],
            field: n[1],
            fill: n[6],
            fill_hover: n[7],
            fill_pressed: n[5],
            fill_selected: n[8],
            thumb: n[8],
            separator: n[7],
            border: n[6],
            border_hover: n[9],
            text: n[11],
            text_secondary: n[10],
            text_weak: n[9],
            text_disabled: n[10].gamma_multiply(0.45),
            text_on_accent: Color32::WHITE,
            accent,
            accent_hover: rgb(88, 131, 178),
            accent_pressed: rgb(64, 104, 148),
            focus: rgb(30, 144, 255),
            danger: rgb(255, 0, 0),
            warning: rgb(255, 143, 0),
            success: rgb(88, 190, 124),
            shadow: Color32::from_black_alpha(96),
        },
        page: PagePalette {
            paper: rgb(69, 69, 69),
            text: rgb(238, 238, 238),
            subdued_text: rgb(156, 163, 173),
            border: rgb(10, 10, 10),
            note_internal_separator: rgb(176, 176, 176),
            selection: accent,
            selection_text: Color32::WHITE,
            selection_boundary: rgb(192, 222, 255),
            dual_dialogue_boundary: rgb(143, 153, 163),
            caret: rgb(238, 238, 238),
            ime_text: rgb(211, 194, 255),
            scrollbar_background: rgb(33, 33, 33),
            scrollbar_neutral: rgb(100, 100, 100),
            scrollbar_hovered: rgb(150, 150, 150),
        },
        beat: BeatPaintPalette {
            grid: rgb(80, 80, 80),
            unselected_card_border: rgb(105, 105, 105),
        },
        ruler: RulerPalette {
            tick: gray(144),
            label: gray(224),
            marker_fill: gray(238),
            marker_outline: gray(20),
        },
        story_map_lane: rgb(42, 42, 42),
        story_map_separator: rgb(48, 48, 48),
    }
}

fn midnight() -> ThemeSpec {
    let n = [10, 17, 22, 33, 40, 44, 54, 68, 76, 140, 180, 238].map(gray);
    let accent = rgb(75, 117, 163);
    ThemeSpec {
        name: "Midnight",
        dark: true,
        neutral: n,
        colors: Colors {
            workspace: n[1],
            bar: n[6],
            bar_border: n[0],
            surface: n[4],
            surface_raised: n[5],
            surface_sunken: n[3],
            field: n[2],
            fill: n[6],
            fill_hover: n[7],
            fill_pressed: n[5],
            fill_selected: n[8],
            thumb: n[8],
            separator: n[7],
            border: n[6],
            border_hover: n[9],
            text: n[11],
            text_secondary: n[10],
            text_weak: n[9],
            text_disabled: n[10].gamma_multiply(0.45),
            text_on_accent: Color32::WHITE,
            accent,
            accent_hover: rgb(88, 131, 178),
            accent_pressed: rgb(64, 104, 148),
            focus: rgb(30, 144, 255),
            danger: rgb(255, 0, 0),
            warning: rgb(255, 143, 0),
            success: rgb(88, 190, 124),
            shadow: Color32::from_black_alpha(96),
        },
        page: PagePalette {
            paper: rgb(32, 32, 32),
            text: rgb(238, 240, 244),
            subdued_text: rgb(156, 163, 173),
            border: rgb(20, 20, 20),
            note_internal_separator: rgb(176, 176, 176),
            selection: accent,
            selection_text: Color32::WHITE,
            selection_boundary: rgb(192, 222, 255),
            dual_dialogue_boundary: rgb(124, 135, 146),
            caret: rgb(238, 240, 244),
            ime_text: rgb(211, 194, 255),
            scrollbar_background: rgb(33, 33, 33),
            scrollbar_neutral: rgb(100, 100, 100),
            scrollbar_hovered: rgb(150, 150, 150),
        },
        beat: BeatPaintPalette {
            grid: rgb(50, 50, 50),
            unselected_card_border: rgb(80, 80, 80),
        },
        ruler: RulerPalette {
            tick: gray(144),
            label: gray(224),
            marker_fill: gray(238),
            marker_outline: gray(20),
        },
        story_map_lane: rgb(20, 20, 20),
        story_map_separator: rgb(23, 23, 23),
    }
}
