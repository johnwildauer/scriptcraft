use super::theme::ResolvedAppearance;
use crate::presentation::material_font::MaterialIconWeight;
use eframe::egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily, VariationCoords};
use eframe::egui::{self, Color32, FontFamily, FontId, Shadow};

const INTER_TTF: &[u8] = include_bytes!("../../../../fonts/Inter/InterVariable.ttf");

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Typeface {
    pub(crate) regular: FontFamily,
    pub(crate) strong: FontFamily,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Colors {
    pub(crate) workspace: Color32,
    pub(crate) bar: Color32,
    pub(crate) bar_border: Color32,
    pub(crate) surface: Color32,
    pub(crate) surface_raised: Color32,
    pub(crate) surface_sunken: Color32,
    pub(crate) field: Color32,
    pub(crate) fill: Color32,
    pub(crate) fill_hover: Color32,
    pub(crate) fill_pressed: Color32,
    pub(crate) fill_selected: Color32,
    pub(crate) thumb: Color32,
    pub(crate) separator: Color32,
    pub(crate) border: Color32,
    pub(crate) border_hover: Color32,
    pub(crate) text: Color32,
    pub(crate) text_secondary: Color32,
    pub(crate) text_weak: Color32,
    pub(crate) text_disabled: Color32,
    pub(crate) text_on_accent: Color32,
    pub(crate) accent: Color32,
    pub(crate) accent_hover: Color32,
    pub(crate) accent_pressed: Color32,
    pub(crate) focus: Color32,
    pub(crate) danger: Color32,
    pub(crate) warning: Color32,
    pub(crate) success: Color32,
    pub(crate) shadow: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Space {
    pub(crate) xxs: f32,
    pub(crate) xs: f32,
    pub(crate) sm: f32,
    pub(crate) md: f32,
    pub(crate) lg: f32,
    pub(crate) xl: f32,
    pub(crate) xxl: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Radius {
    pub(crate) sm: u8,
    pub(crate) md: u8,
    pub(crate) lg: u8,
    pub(crate) pill: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TypeScale {
    pub(crate) caption: f32,
    pub(crate) small: f32,
    pub(crate) body: f32,
    pub(crate) emphasis: f32,
    pub(crate) title: f32,
    pub(crate) display: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sizes {
    pub(crate) control_sm: f32,
    pub(crate) control: f32,
    pub(crate) control_lg: f32,
    pub(crate) row: f32,
    pub(crate) icon_sm: f32,
    pub(crate) icon: f32,
    pub(crate) icon_lg: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Strokes {
    pub(crate) thin: f32,
    pub(crate) thick: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Shadows {
    pub(crate) low: Shadow,
    pub(crate) mid: Shadow,
    pub(crate) high: Shadow,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Motion {
    pub(crate) fast: f32,
    pub(crate) normal: f32,
    pub(crate) slow: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Tokens {
    pub(crate) appearance: ResolvedAppearance,
    pub(crate) neutral: [Color32; 12],
    pub(crate) colors: Colors,
    pub(crate) space: Space,
    pub(crate) radius: Radius,
    pub(crate) text: TypeScale,
    pub(crate) size: Sizes,
    pub(crate) stroke: Strokes,
    pub(crate) shadow: Shadows,
    pub(crate) motion: Motion,
    pub(crate) typeface: Typeface,
    pub(crate) icon_weight: MaterialIconWeight,
}

impl Typeface {
    pub(crate) fn egui_default() -> Self {
        Self {
            regular: FontFamily::Proportional,
            strong: FontFamily::Proportional,
        }
    }

    pub(crate) fn inter(ctx: &egui::Context, hinting: bool, subpixel: bool) -> Self {
        let face = |name: &str, weight: f32| {
            let key = format!(
                "scriptcraft-inter-{name}-h{}-s{}",
                u8::from(hinting),
                u8::from(subpixel)
            );
            let mut data = egui::FontData::from_static(INTER_TTF);
            data.tweak.hinting = Some(hinting);
            data.tweak.subpixel_binning = Some(subpixel);
            data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
            let family = FontFamily::Name(key.as_str().into());
            ctx.add_font(FontInsert::new(
                &key,
                data,
                vec![InsertFontFamily {
                    family: family.clone(),
                    priority: FontPriority::Highest,
                }],
            ));
            family
        };
        Self {
            regular: face("regular", 400.0),
            strong: face("strong", 600.0),
        }
    }

    pub(crate) fn is_ready(&self, ctx: &egui::Context) -> bool {
        ctx.fonts(|fonts| {
            [&self.regular, &self.strong].into_iter().all(|family| {
                *family == FontFamily::Proportional
                    || fonts.definitions().families.contains_key(family)
            })
        })
    }
}

pub(crate) fn neutral_ramp(appearance: ResolvedAppearance) -> [Color32; 12] {
    let levels: [u8; 12] = match appearance {
        ResolvedAppearance::Day => [255, 248, 239, 236, 230, 220, 208, 190, 165, 140, 90, 32],
        ResolvedAppearance::Night => [10, 33, 35, 44, 48, 54, 60, 72, 80, 140, 180, 238],
        ResolvedAppearance::Midnight => [10, 17, 22, 33, 40, 44, 54, 68, 76, 140, 180, 238],
    };
    levels.map(Color32::from_gray)
}

fn colors(appearance: ResolvedAppearance, n: &[Color32; 12]) -> Colors {
    let at = |day: usize, night: usize, midnight: usize| {
        n[match appearance {
            ResolvedAppearance::Day => day,
            ResolvedAppearance::Night => night,
            ResolvedAppearance::Midnight => midnight,
        }]
    };
    let dark = appearance != ResolvedAppearance::Day;
    let rgb = |day: [u8; 3], night: [u8; 3]| {
        let [r, g, b] = if dark { night } else { day };
        Color32::from_rgb(r, g, b)
    };
    let text_secondary = at(10, 10, 10);
    Colors {
        workspace: at(2, 2, 1),
        bar: at(3, 5, 6),
        bar_border: at(6, 0, 0),
        surface: at(1, 3, 4),
        surface_raised: at(1, 4, 5),
        surface_sunken: at(1, 1, 3),
        field: at(0, 1, 2),
        fill: at(4, 6, 6),
        fill_hover: at(5, 7, 7),
        fill_pressed: at(8, 5, 5),
        fill_selected: at(6, 8, 8),
        thumb: at(0, 8, 8),
        separator: at(5, 7, 7),
        border: at(7, 6, 6),
        border_hover: at(10, 9, 9),
        text: at(11, 11, 11),
        text_secondary,
        text_weak: at(9, 9, 9),
        text_disabled: text_secondary.gamma_multiply(0.45),
        text_on_accent: Color32::WHITE,
        accent: rgb([56, 109, 177], [75, 117, 163]),
        accent_hover: rgb([48, 98, 163], [88, 131, 178]),
        accent_pressed: rgb([40, 86, 148], [64, 104, 148]),
        focus: rgb([0, 114, 229], [30, 144, 255]),
        danger: rgb([255, 0, 0], [255, 0, 0]),
        warning: rgb([255, 100, 0], [255, 143, 0]),
        success: rgb([38, 138, 78], [88, 190, 124]),
        shadow: if dark {
            Color32::from_black_alpha(96)
        } else {
            Color32::from_black_alpha(25)
        },
    }
}

impl Colors {
    pub(crate) fn entries(&self) -> [(&'static str, Color32); 28] {
        [
            ("workspace", self.workspace),
            ("bar", self.bar),
            ("bar_border", self.bar_border),
            ("surface", self.surface),
            ("surface_raised", self.surface_raised),
            ("surface_sunken", self.surface_sunken),
            ("field", self.field),
            ("fill", self.fill),
            ("fill_hover", self.fill_hover),
            ("fill_pressed", self.fill_pressed),
            ("fill_selected", self.fill_selected),
            ("thumb", self.thumb),
            ("separator", self.separator),
            ("border", self.border),
            ("border_hover", self.border_hover),
            ("text", self.text),
            ("text_secondary", self.text_secondary),
            ("text_weak", self.text_weak),
            ("text_disabled", self.text_disabled),
            ("text_on_accent", self.text_on_accent),
            ("accent", self.accent),
            ("accent_hover", self.accent_hover),
            ("accent_pressed", self.accent_pressed),
            ("focus", self.focus),
            ("danger", self.danger),
            ("warning", self.warning),
            ("success", self.success),
            ("shadow", self.shadow),
        ]
    }
}

impl Tokens {
    pub(crate) fn new(appearance: ResolvedAppearance, typeface: Typeface) -> Self {
        let neutral = neutral_ramp(appearance);
        let colors = colors(appearance, &neutral);
        let shadow = |offset: [i8; 2], blur: u8| Shadow {
            offset,
            blur,
            spread: 0,
            color: colors.shadow,
        };
        Self {
            appearance,
            neutral,
            colors,
            space: Space {
                xxs: 2.0,
                xs: 4.0,
                sm: 6.0,
                md: 8.0,
                lg: 12.0,
                xl: 16.0,
                xxl: 24.0,
            },
            radius: Radius {
                sm: 4,
                md: 6,
                lg: 10,
                pill: 255,
            },
            text: TypeScale {
                caption: 10.0,
                small: 11.0,
                body: 12.0,
                emphasis: 13.0,
                title: 15.0,
                display: 18.0,
            },
            size: Sizes {
                control_sm: 22.0,
                control: 26.0,
                control_lg: 32.0,
                row: 24.0,
                icon_sm: 14.0,
                icon: 16.0,
                icon_lg: 20.0,
            },
            stroke: Strokes {
                thin: 1.0,
                thick: 2.0,
            },
            shadow: Shadows {
                low: shadow([0, 1], 3),
                mid: shadow([0, 4], 14),
                high: shadow([0, 12], 32),
            },
            motion: Motion {
                fast: 0.08,
                normal: 0.14,
                slow: 0.22,
            },
            typeface,
            icon_weight: MaterialIconWeight::W300,
        }
    }

    pub(crate) fn is_dark(&self) -> bool {
        self.appearance != ResolvedAppearance::Day
    }

    pub(crate) fn font(&self, size: f32) -> FontId {
        FontId::new(size, self.typeface.regular.clone())
    }

    pub(crate) fn font_strong(&self, size: f32) -> FontId {
        FontId::new(size, self.typeface.strong.clone())
    }
}
