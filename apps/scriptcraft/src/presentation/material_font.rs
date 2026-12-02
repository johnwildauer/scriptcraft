use eframe::egui::{
    self,
    epaint::text::{FontInsert, FontPriority, InsertFontFamily, VariationCoords},
    FontData, FontFamily, RichText,
};

const MATERIAL_SYMBOLS_TTF: &[u8] = include_bytes!(
    "../../../../fonts/MaterialSymbols/MaterialSymbolsRounded[FILL,GRAD,opsz,wght].ttf"
);

const STANDARD_WEIGHTS: [MaterialIconWeight; 7] = [
    MaterialIconWeight::W100,
    MaterialIconWeight::W200,
    MaterialIconWeight::W300,
    MaterialIconWeight::W400,
    MaterialIconWeight::W500,
    MaterialIconWeight::W600,
    MaterialIconWeight::W700,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum MaterialIconWeight {
    W100,
    W200,
    W300,
    W400,
    W500,
    W600,
    W700,
}

impl MaterialIconWeight {
    fn value(self) -> f32 {
        match self {
            Self::W100 => 100.0,
            Self::W200 => 200.0,
            Self::W300 => 300.0,
            Self::W400 => 400.0,
            Self::W500 => 500.0,
            Self::W600 => 600.0,
            Self::W700 => 700.0,
        }
    }

    fn family_value(self) -> u16 {
        match self {
            Self::W100 => 100,
            Self::W200 => 200,
            Self::W300 => 300,
            Self::W400 => 400,
            Self::W500 => 500,
            Self::W600 => 600,
            Self::W700 => 700,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum MaterialIconOpticalSize {
    Size20,
    Size24,
    Size48,
}

impl MaterialIconOpticalSize {
    fn value(self) -> f32 {
        match self {
            Self::Size20 => 20.0,
            Self::Size24 => 24.0,
            Self::Size48 => 48.0,
        }
    }

    fn family_value(self) -> u16 {
        match self {
            Self::Size20 => 20,
            Self::Size24 => 24,
            Self::Size48 => 48,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum MaterialIconGrade {
    Minus50,
    Zero,
    Plus200,
}

impl MaterialIconGrade {
    fn value(self) -> f32 {
        match self {
            Self::Minus50 => -50.0,
            Self::Zero => 0.0,
            Self::Plus200 => 200.0,
        }
    }

    fn family_value(self) -> i16 {
        match self {
            Self::Minus50 => -50,
            Self::Zero => 0,
            Self::Plus200 => 200,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct MaterialIconAxes {
    pub(crate) weight: MaterialIconWeight,
    pub(crate) optical_size: MaterialIconOpticalSize,
    pub(crate) grade: MaterialIconGrade,
}

impl MaterialIconAxes {
    pub(crate) const DEFAULT: Self = Self {
        weight: MaterialIconWeight::W200,
        optical_size: MaterialIconOpticalSize::Size24,
        grade: MaterialIconGrade::Zero,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MaterialIconAxisOverrides {
    pub(crate) weight: Option<MaterialIconWeight>,
    pub(crate) optical_size: Option<MaterialIconOpticalSize>,
    pub(crate) grade: Option<MaterialIconGrade>,
}

impl MaterialIconAxisOverrides {
    pub(crate) const NONE: Self = Self {
        weight: None,
        optical_size: None,
        grade: None,
    };

    pub(crate) fn resolve(self, defaults: MaterialIconAxes) -> MaterialIconAxes {
        MaterialIconAxes {
            weight: self.weight.unwrap_or(defaults.weight),
            optical_size: self.optical_size.unwrap_or(defaults.optical_size),
            grade: self.grade.unwrap_or(defaults.grade),
        }
    }
}

/// Adds a bounded set of native faces without replacing other app fonts.
///
/// All standard weights are registered at the application default optical size
/// and grade. Additional optical-size/grade pairs are registered only when a
/// toolbar icon explicitly requests that complete axis combination.
pub(crate) fn install(context: &egui::Context, custom_axes: &[MaterialIconAxes]) {
    let mut registered_axes = Vec::with_capacity(STANDARD_WEIGHTS.len() + custom_axes.len());
    for weight in STANDARD_WEIGHTS {
        registered_axes.push(MaterialIconAxes {
            weight,
            ..MaterialIconAxes::DEFAULT
        });
    }
    for axes in custom_axes.iter().copied() {
        if !registered_axes.contains(&axes) {
            registered_axes.push(axes);
        }
    }

    for axes in registered_axes {
        add_face(context, IconStyle::Filled, axes, 1.0);
        add_face(context, IconStyle::Outlined, axes, 0.0);
    }
}

/// Builds icon text using the registered face matching the resolved axes.
pub(crate) fn rich_text(
    icon: MaterialIcon,
    overrides: Option<MaterialIconAxisOverrides>,
) -> RichText {
    let axes = overrides
        .unwrap_or(MaterialIconAxisOverrides::NONE)
        .resolve(MaterialIconAxes::DEFAULT);
    RichText::new(icon.codepoint).family(FontFamily::Name(family_name(icon.style, axes).into()))
}

fn add_face(context: &egui::Context, style: IconStyle, axes: MaterialIconAxes, fill: f32) {
    let family_name = family_name(style, axes);
    let data_key = format!("{family_name}-font-data");
    let mut data = FontData::from_static(MATERIAL_SYMBOLS_TTF);
    data.tweak.y_offset_factor = 0.05;
    data.tweak.coords = VariationCoords::new([
        (b"FILL", fill),
        (b"GRAD", axes.grade.value()),
        (b"opsz", axes.optical_size.value()),
        (b"wght", axes.weight.value()),
    ]);

    context.add_font(FontInsert::new(
        data_key.as_str(),
        data,
        vec![
            InsertFontFamily {
                family: FontFamily::Proportional,
                priority: FontPriority::Lowest,
            },
            InsertFontFamily {
                family: FontFamily::Name(family_name.into()),
                priority: FontPriority::Highest,
            },
        ],
    ));
}

fn family_name(style: IconStyle, axes: MaterialIconAxes) -> String {
    if axes == MaterialIconAxes::DEFAULT {
        return match style {
            IconStyle::Filled => FONT_FAMILY.to_owned(),
            IconStyle::Outlined => FONT_FAMILY_OUTLINED.to_owned(),
        };
    }

    let (style, fill_name) = match style {
        IconStyle::Filled => ("filled", "fill-1"),
        IconStyle::Outlined => ("outlined", "fill-0"),
    };
    format!(
        "scriptcraft-material-symbols-{style}-{fill_name}-wght-{}-opsz-{}-grad-{}",
        axes.weight.family_value(),
        axes.optical_size.family_value(),
        axes.grade.family_value()
    )
}

pub(crate) const FONT_FAMILY: &str = "material-icons";
pub(crate) const FONT_FAMILY_OUTLINED: &str = "material-icons-outlined";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum IconStyle {
    Filled,
    Outlined,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MaterialIcon {
    pub(crate) codepoint: &'static str,
    pub(crate) style: IconStyle,
}

impl MaterialIcon {
    pub(crate) const fn new(codepoint: &'static str) -> Self {
        Self {
            codepoint,
            style: IconStyle::Filled,
        }
    }

    pub(crate) const fn outlined(self) -> Self {
        Self {
            codepoint: self.codepoint,
            style: IconStyle::Outlined,
        }
    }

    pub(crate) const fn filled(self) -> Self {
        Self {
            codepoint: self.codepoint,
            style: IconStyle::Filled,
        }
    }

    pub(crate) fn font_family(&self) -> FontFamily {
        match self.style {
            IconStyle::Filled => FontFamily::Name(FONT_FAMILY.into()),
            IconStyle::Outlined => FontFamily::Name(FONT_FAMILY_OUTLINED.into()),
        }
    }
}

pub(crate) mod icons {
    use super::MaterialIcon;

    pub(crate) const ICON_ADD: MaterialIcon = MaterialIcon::new("\u{e145}");
    pub(crate) const ICON_ADD_CIRCLE: MaterialIcon = MaterialIcon::new("\u{e3ba}");
    pub(crate) const ICON_ARROW_LEFT: MaterialIcon = MaterialIcon::new("\u{e5de}");
    pub(crate) const ICON_ARROW_RIGHT: MaterialIcon = MaterialIcon::new("\u{e5df}");
    pub(crate) const ICON_ARTICLE: MaterialIcon = MaterialIcon::new("\u{ef42}");
    pub(crate) const ICON_BOOK_5: MaterialIcon = MaterialIcon::new("\u{f53b}");
    pub(crate) const ICON_CANCEL: MaterialIcon = MaterialIcon::new("\u{e888}");
    pub(crate) const ICON_CHAT_BUBBLE: MaterialIcon = MaterialIcon::new("\u{e0cb}");
    pub(crate) const ICON_CHECK: MaterialIcon = MaterialIcon::new("\u{e5ca}");
    pub(crate) const ICON_CHEVRON_LEFT: MaterialIcon = MaterialIcon::new("\u{e5cb}");
    pub(crate) const ICON_CHEVRON_RIGHT: MaterialIcon = MaterialIcon::new("\u{e5cc}");
    pub(crate) const ICON_CLOSE: MaterialIcon = MaterialIcon::new("\u{e5cd}");
    pub(crate) const ICON_CONTENT_COPY: MaterialIcon = MaterialIcon::new("\u{e14d}");
    pub(crate) const ICON_CONTENT_CUT: MaterialIcon = MaterialIcon::new("\u{e14e}");
    pub(crate) const ICON_CONTENT_PASTE: MaterialIcon = MaterialIcon::new("\u{e14f}");
    pub(crate) const ICON_DASHBOARD: MaterialIcon = MaterialIcon::new("\u{e871}");
    pub(crate) const ICON_DELETE: MaterialIcon = MaterialIcon::new("\u{e92e}");
    pub(crate) const ICON_DO_NOT_DISTURB_ON: MaterialIcon = MaterialIcon::new("\u{f08f}");
    pub(crate) const ICON_DOUBLE_ARROW: MaterialIcon = MaterialIcon::new("\u{ea50}");
    pub(crate) const ICON_DRAFT: MaterialIcon = MaterialIcon::new("\u{e66d}");
    pub(crate) const ICON_FILE_OPEN: MaterialIcon = MaterialIcon::new("\u{eaf3}");
    pub(crate) const ICON_FOLDER_OPEN: MaterialIcon = MaterialIcon::new("\u{e2c8}");
    pub(crate) const ICON_FORMAT_ALIGN_CENTER: MaterialIcon = MaterialIcon::new("\u{e234}");
    pub(crate) const ICON_FORMAT_ALIGN_JUSTIFY: MaterialIcon = MaterialIcon::new("\u{e235}");
    pub(crate) const ICON_FORMAT_ALIGN_LEFT: MaterialIcon = MaterialIcon::new("\u{e236}");
    pub(crate) const ICON_FORMAT_ALIGN_RIGHT: MaterialIcon = MaterialIcon::new("\u{e237}");
    pub(crate) const ICON_FORMAT_BOLD: MaterialIcon = MaterialIcon::new("\u{e238}");
    pub(crate) const ICON_FORMAT_ITALIC: MaterialIcon = MaterialIcon::new("\u{e23f}");
    pub(crate) const ICON_FORMAT_STRIKETHROUGH: MaterialIcon = MaterialIcon::new("\u{e246}");
    pub(crate) const ICON_FORMAT_UNDERLINED: MaterialIcon = MaterialIcon::new("\u{e249}");
    pub(crate) const ICON_GRID_VIEW: MaterialIcon = MaterialIcon::new("\u{e9b0}");
    pub(crate) const ICON_KEYBOARD_ARROW_DOWN: MaterialIcon = MaterialIcon::new("\u{e313}");
    pub(crate) const ICON_LEADERBOARD: MaterialIcon = MaterialIcon::new("\u{f20c}");
    pub(crate) const ICON_LIST_2: MaterialIcon = MaterialIcon::new("\u{FFECA}");
    pub(crate) const ICON_LOCATION_SEARCHING: MaterialIcon = MaterialIcon::new("\u{e1b7}");
    pub(crate) const ICON_MODE_NIGHT: MaterialIcon = MaterialIcon::new("\u{f036}");
    pub(crate) const ICON_NOTES: MaterialIcon = MaterialIcon::new("\u{e26c}");
    pub(crate) const ICON_PICTURE_AS_PDF: MaterialIcon = MaterialIcon::new("\u{e415}");
    pub(crate) const ICON_REDO: MaterialIcon = MaterialIcon::new("\u{e15a}");
    pub(crate) const ICON_SAVE: MaterialIcon = MaterialIcon::new("\u{e161}");
    pub(crate) const ICON_SAVE_AS: MaterialIcon = MaterialIcon::new("\u{eb60}");
    pub(crate) const ICON_SELECT_ALL: MaterialIcon = MaterialIcon::new("\u{e162}");
    pub(crate) const ICON_STRAIGHTEN: MaterialIcon = MaterialIcon::new("\u{e41c}");
    pub(crate) const ICON_TABLE: MaterialIcon = MaterialIcon::new("\u{f191}");
    pub(crate) const ICON_TEXT_FIELDS: MaterialIcon = MaterialIcon::new("\u{e262}");
    pub(crate) const ICON_TIMER: MaterialIcon = MaterialIcon::new("\u{e425}");
    pub(crate) const ICON_UNDO: MaterialIcon = MaterialIcon::new("\u{e166}");
    pub(crate) const ICON_UNFOLD_MORE: MaterialIcon = MaterialIcon::new("\u{e5d7}");
    pub(crate) const ICON_UPLOAD_FILE: MaterialIcon = MaterialIcon::new("\u{e9fc}");
    pub(crate) const ICON_VIEW_LIST: MaterialIcon = MaterialIcon::new("\u{e8ef}");
    pub(crate) const ICON_VISIBILITY: MaterialIcon = MaterialIcon::new("\u{e8f4}");
    pub(crate) const ICON_WEB_ASSET: MaterialIcon = MaterialIcon::new("\u{e069}");
}
