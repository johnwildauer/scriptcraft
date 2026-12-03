use super::theme::ResolvedAppearance;
use super::theme_specs::ThemeSpec;
use crate::presentation::material_font::MaterialIconWeight;
use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Shadow};
use std::sync::Arc;

const INTER_TTF: &[u8] = include_bytes!("../../../../fonts/Inter/InterVariable.ttf");
const INTER_REGULAR: &str = "scriptcraft-inter-regular";
const INTER_STRONG: &str = "scriptcraft-inter-strong";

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
    pub(crate) dark: bool,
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
    pub(crate) fn chrome() -> Self {
        Self {
            regular: FontFamily::Proportional,
            strong: FontFamily::Name(INTER_STRONG.into()),
        }
    }

    pub(crate) fn register(definitions: &mut FontDefinitions) {
        let fallbacks = definitions
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        for (key, weight) in [(INTER_REGULAR, 400.0), (INTER_STRONG, 600.0)] {
            let mut data = FontData::from_static(INTER_TTF);
            data.tweak.hinting = Some(cfg!(target_os = "windows"));
            data.tweak.subpixel_binning = Some(true);
            data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
            definitions.font_data.insert(key.to_owned(), Arc::new(data));
        }
        definitions
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, INTER_REGULAR.to_owned());
        definitions.families.insert(
            FontFamily::Name(INTER_STRONG.into()),
            std::iter::once(INTER_STRONG.to_owned())
                .chain(fallbacks)
                .collect(),
        );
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
    pub(crate) fn new(appearance: ResolvedAppearance) -> Self {
        let spec = ThemeSpec::for_appearance(appearance);
        let colors = spec.colors;
        let shadow = |offset: [i8; 2], blur: u8| Shadow {
            offset,
            blur,
            spread: 0,
            color: colors.shadow,
        };
        Self {
            appearance,
            dark: spec.dark,
            neutral: spec.neutral,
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
            typeface: Typeface::chrome(),
            icon_weight: MaterialIconWeight::W300,
        }
    }

    pub(crate) fn is_dark(&self) -> bool {
        self.dark
    }

    pub(crate) fn font(&self, size: f32) -> FontId {
        FontId::new(size, self.typeface.regular.clone())
    }

    pub(crate) fn font_strong(&self, size: f32) -> FontId {
        FontId::new(size, self.typeface.strong.clone())
    }
}
