use crate::presentation::material_font::{
    icons::{
        ICON_ARTICLE, ICON_BOOK_5, ICON_CANCEL, ICON_DASHBOARD, ICON_DOUBLE_ARROW, ICON_DRAFT,
        ICON_FILE_OPEN, ICON_FORMAT_ALIGN_LEFT, ICON_FORMAT_BOLD, ICON_FORMAT_ITALIC,
        ICON_FORMAT_STRIKETHROUGH, ICON_FORMAT_UNDERLINED, ICON_GRID_VIEW, ICON_LEADERBOARD,
        ICON_LIST_2, ICON_NOTES, ICON_PICTURE_AS_PDF, ICON_SAVE, ICON_SAVE_AS, ICON_TABLE,
        ICON_TEXT_FIELDS, ICON_UPLOAD_FILE, ICON_VIEW_LIST, ICON_VISIBILITY, ICON_WEB_ASSET,
    },
    MaterialIcon,
};
use crate::settings::Settings;
use scriptcraft_commands::{Command, CommandId, ScriptViewMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ToolbarIconVariant {
    Filled,
}

const SHOW_HIDE_GRAPHIC: ToolbarGraphic = ToolbarGraphic::IconDisclosure {
    primary: IconSpec::new(ICON_VISIBILITY),
};

const VIEWS_GRAPHIC: ToolbarGraphic = ToolbarGraphic::IconDisclosure {
    primary: IconSpec::new(ICON_WEB_ASSET),
};

#[derive(Debug, Clone, Copy)]
pub(super) struct IconSpec {
    pub(super) icon: MaterialIcon,
    pub(super) variant: Option<ToolbarIconVariant>,
}

impl IconSpec {
    pub(super) const fn new(icon: MaterialIcon) -> Self {
        Self {
            icon,
            variant: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum ToolbarGraphic {
    None,
    Icon(IconSpec),
    /// Icons are independently configurable and laid out left-to-right.
    Icons(&'static [IconSpec]),
    /// The disclosure icon has its own size and foreground overrides.
    IconDisclosure {
        primary: IconSpec,
    },
    /// The selected value is supplied by the behavior adapter, not this graphic.
    TextDropdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ToolbarBehavior {
    None,
    Action(CommandId),
    ScriptView(ScriptViewMode),
    ElementsRoleDropdown,
    ShowHideDropdown,
    ViewsDropdown,
    StylesInlineGroup,
    AlignmentInlineGroup,
    OverflowMenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EnablementPolicy {
    Enabled,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ToolbarLayoutPolicy {
    Measured,
    FixedWidth(f32),
    FixedSpace(f32),
    FlexibleSpace,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ToolbarItemSpec {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    pub(super) accessibility_name: &'static str,
    pub(super) graphic: ToolbarGraphic,
    pub(super) behavior: ToolbarBehavior,
    pub(super) enablement: EnablementPolicy,
    pub(super) layout: ToolbarLayoutPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ViewsAction {
    ScriptMode(ScriptViewMode),
    BeatBoard,
}

impl ViewsAction {
    pub(super) fn command(self) -> Command {
        match self {
            Self::ScriptMode(mode) => Command::ViewScriptViewSet { mode },
            Self::BeatBoard => Command::ViewBeatBoardShow,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ViewsChoiceSpec {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    pub(super) icon: IconSpec,
    pub(super) action: Option<ViewsAction>,
}

pub(super) const VIEWS_CHOICES: [ViewsChoiceSpec; 7] = [
    ViewsChoiceSpec {
        id: "script-normal",
        label: "Script - Normal View",
        icon: IconSpec::new(ICON_LIST_2),
        action: Some(ViewsAction::ScriptMode(ScriptViewMode::Normal)),
    },
    ViewsChoiceSpec {
        id: "script-page",
        label: "Script - Page View",
        icon: IconSpec::new(ICON_ARTICLE),
        action: Some(ViewsAction::ScriptMode(ScriptViewMode::Page)),
    },
    ViewsChoiceSpec {
        id: "script-speed",
        label: "Script - Speed View",
        icon: IconSpec::new(ICON_NOTES),
        action: Some(ViewsAction::ScriptMode(ScriptViewMode::Speed)),
    },
    ViewsChoiceSpec {
        id: "beat-board",
        label: "Beat Board",
        icon: IconSpec::new(ICON_DASHBOARD),
        action: Some(ViewsAction::BeatBoard),
    },
    ViewsChoiceSpec {
        id: "scene-view",
        label: "Scene View",
        icon: IconSpec::new(ICON_VIEW_LIST),
        action: None,
    },
    ViewsChoiceSpec {
        id: "index-cards-script",
        label: "Index Cards - Script",
        icon: IconSpec {
            variant: Some(ToolbarIconVariant::Filled),
            ..IconSpec::new(ICON_GRID_VIEW)
        },
        action: None,
    },
    ViewsChoiceSpec {
        id: "index-cards-summary",
        label: "Index Cards - Summary",
        icon: IconSpec::new(ICON_GRID_VIEW),
        action: None,
    },
];

const fn script_view_item(choice: ViewsChoiceSpec) -> ToolbarItemSpec {
    let mode = match choice.action {
        Some(ViewsAction::ScriptMode(mode)) => mode,
        _ => panic!("standalone Script toolbar item requires a Script view choice"),
    };
    ToolbarItemSpec {
        id: choice.id,
        label: choice.label,
        accessibility_name: choice.label,
        graphic: ToolbarGraphic::Icon(choice.icon),
        behavior: ToolbarBehavior::ScriptView(mode),
        enablement: EnablementPolicy::Enabled,
        layout: ToolbarLayoutPolicy::Measured,
    }
}

const SCRIPT_NORMAL_ITEM: ToolbarItemSpec = script_view_item(VIEWS_CHOICES[0]);
const SCRIPT_PAGE_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    label: "Page View",
    accessibility_name: "Page View",
    ..script_view_item(VIEWS_CHOICES[1])
};
const SCRIPT_SPEED_ITEM: ToolbarItemSpec = script_view_item(VIEWS_CHOICES[2]);

/// Immutable effective toolbar composition resolved from the raw settings snapshot.
pub(crate) struct ConfiguredToolbars {
    main: Vec<ToolbarItemSpec>,
    title_page: Vec<ToolbarItemSpec>,
}

impl ConfiguredToolbars {
    /// Resolves both surfaces once, retaining only owned built-in specifications.
    pub(crate) fn resolve(settings: &Settings) -> Self {
        let defaults = Settings::default();
        Self {
            main: resolve_toolbar_list(&settings.toolbar, &defaults.toolbar, "main"),
            title_page: resolve_toolbar_list(
                &settings.title_page_toolbar,
                &defaults.title_page_toolbar,
                "Title Page",
            ),
        }
    }

    pub(super) fn main_items(&self) -> &[ToolbarItemSpec] {
        &self.main
    }

    pub(super) fn title_page_items(&self) -> &[ToolbarItemSpec] {
        &self.title_page
    }
}

fn resolve_toolbar_list(
    configured_ids: &[String],
    default_ids: &[String],
    surface: &str,
) -> Vec<ToolbarItemSpec> {
    let ids = if configured_ids.is_empty() {
        default_ids
    } else {
        configured_ids
    };
    let mut resolved = Vec::with_capacity(ids.len());
    let mut omitted = 0;
    for id in ids {
        if let Some(item) = builtin_item(id) {
            resolved.push(item);
        } else {
            omitted += 1;
        }
    }
    if omitted != 0 {
        eprintln!("Warning: {surface} toolbar omitted {omitted} unknown item ID(s)");
    }
    if resolved.is_empty() {
        default_ids
            .iter()
            .filter_map(|id| builtin_item(id))
            .collect()
    } else {
        resolved
    }
}

fn builtin_item(id: &str) -> Option<ToolbarItemSpec> {
    BUILTIN_TOOLBAR_ITEM_CATALOG
        .iter()
        .find(|item| item.id == id)
        .copied()
}

const fn action(
    id: &'static str,
    label: &'static str,
    icon: MaterialIcon,
    action: CommandId,
) -> ToolbarItemSpec {
    ToolbarItemSpec {
        id,
        label,
        accessibility_name: label,
        graphic: ToolbarGraphic::Icon(IconSpec::new(icon)),
        behavior: ToolbarBehavior::Action(action),
        enablement: EnablementPolicy::Enabled,
        layout: ToolbarLayoutPolicy::Measured,
    }
}

pub(super) const STYLE_GROUP_ICONS: [IconSpec; 5] = [
    IconSpec::new(ICON_FORMAT_BOLD),
    IconSpec::new(ICON_FORMAT_ITALIC),
    IconSpec::new(ICON_FORMAT_UNDERLINED),
    IconSpec::new(ICON_TEXT_FIELDS),
    IconSpec::new(ICON_FORMAT_STRIKETHROUGH),
];

pub(super) const ALIGNMENT_GROUP_ICONS: [IconSpec; 4] = [
    IconSpec::new(ICON_FORMAT_ALIGN_LEFT),
    IconSpec::new(crate::presentation::material_font::icons::ICON_FORMAT_ALIGN_CENTER),
    IconSpec::new(crate::presentation::material_font::icons::ICON_FORMAT_ALIGN_RIGHT),
    IconSpec::new(crate::presentation::material_font::icons::ICON_FORMAT_ALIGN_JUSTIFY),
];

const STYLE_INLINE_GROUP_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    id: "styles",
    label: "Styles",
    accessibility_name: "Styles",
    graphic: ToolbarGraphic::Icons(&STYLE_GROUP_ICONS),
    behavior: ToolbarBehavior::StylesInlineGroup,
    enablement: EnablementPolicy::Enabled,
    layout: ToolbarLayoutPolicy::Measured,
};

const ALIGNMENT_INLINE_GROUP_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    id: "alignment",
    label: "Alignment",
    accessibility_name: "Alignment",
    graphic: ToolbarGraphic::Icons(&ALIGNMENT_GROUP_ICONS),
    behavior: ToolbarBehavior::AlignmentInlineGroup,
    enablement: EnablementPolicy::Enabled,
    layout: ToolbarLayoutPolicy::Measured,
};

const FLEXIBLE_SPACE_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    id: "flexible-space",
    label: "Flexible Space",
    accessibility_name: "Flexible Space",
    graphic: ToolbarGraphic::None,
    behavior: ToolbarBehavior::None,
    enablement: EnablementPolicy::Enabled,
    layout: ToolbarLayoutPolicy::FlexibleSpace,
};

const CLOSE_TITLE_PAGE_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    id: "close-title-page",
    label: "Close Title Page",
    accessibility_name: "Close Title Page",
    graphic: ToolbarGraphic::Icon(IconSpec::new(ICON_CANCEL)),
    behavior: ToolbarBehavior::Action(CommandId::WindowTitlePageClose),
    enablement: EnablementPolicy::Enabled,
    layout: ToolbarLayoutPolicy::Measured,
};

const NEW_ITEM: ToolbarItemSpec = action("new", "New", ICON_DRAFT, CommandId::FileNew);
const OPEN_ITEM: ToolbarItemSpec =
    action("open", "Open", ICON_FILE_OPEN, CommandId::FileOpenRequest);
const SAVE_ITEM: ToolbarItemSpec = action("save", "Save", ICON_SAVE, CommandId::FileSave);
const SAVE_AS_ITEM: ToolbarItemSpec = action(
    "save-as",
    "Save As",
    ICON_SAVE_AS,
    CommandId::FileSaveAsRequest,
);
const TITLE_PAGE_ITEM: ToolbarItemSpec = action(
    "title-page",
    "Title Page",
    ICON_BOOK_5,
    CommandId::WindowTitlePageOpen,
);
const BEAT_BOARD_ITEM: ToolbarItemSpec = action(
    "beat-board",
    "Beat Board",
    ICON_DASHBOARD,
    CommandId::ViewBeatBoardShow,
);
const ELEMENTS_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    id: "elements",
    label: "Elements",
    accessibility_name: "Elements",
    graphic: ToolbarGraphic::TextDropdown,
    behavior: ToolbarBehavior::ElementsRoleDropdown,
    enablement: EnablementPolicy::Enabled,
    layout: ToolbarLayoutPolicy::FixedWidth(128.0),
};
const SHOW_HIDE_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    id: "show-hide",
    label: "Show/Hide",
    accessibility_name: "Show/Hide",
    graphic: SHOW_HIDE_GRAPHIC,
    behavior: ToolbarBehavior::ShowHideDropdown,
    enablement: EnablementPolicy::Enabled,
    layout: ToolbarLayoutPolicy::Measured,
};
const VIEWS_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    id: "views",
    label: "Views",
    accessibility_name: "Views",
    graphic: VIEWS_GRAPHIC,
    behavior: ToolbarBehavior::ViewsDropdown,
    enablement: EnablementPolicy::Enabled,
    layout: ToolbarLayoutPolicy::Measured,
};
const EXPORT_TEXT_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    id: "export-text",
    label: "Export Text",
    accessibility_name: "Export Text",
    graphic: ToolbarGraphic::Icon(IconSpec::new(ICON_UPLOAD_FILE)),
    behavior: ToolbarBehavior::None,
    enablement: EnablementPolicy::Disabled,
    layout: ToolbarLayoutPolicy::Measured,
};
const STATS_ITEM: ToolbarItemSpec = ToolbarItemSpec {
    id: "stats",
    label: "Stats",
    accessibility_name: "Stats",
    graphic: ToolbarGraphic::Icon(IconSpec::new(ICON_LEADERBOARD)),
    behavior: ToolbarBehavior::None,
    enablement: EnablementPolicy::Disabled,
    layout: ToolbarLayoutPolicy::Measured,
};
const NAVIGATOR_ITEM: ToolbarItemSpec = action(
    "navigator",
    "Navigator",
    ICON_TABLE,
    CommandId::ViewNavigatorToggle,
);
const EXPORT_PDF_ITEM: ToolbarItemSpec = action(
    "export-pdf",
    "Export PDF",
    ICON_PICTURE_AS_PDF,
    CommandId::FileSaveAsPdf,
);

const BUILTIN_TOOLBAR_ITEM_CATALOG: [ToolbarItemSpec; 22] = [
    FLEXIBLE_SPACE_ITEM,
    SPACE_ITEM_SPEC,
    NEW_ITEM,
    OPEN_ITEM,
    SAVE_ITEM,
    SAVE_AS_ITEM,
    VIEWS_ITEM,
    SCRIPT_NORMAL_ITEM,
    SCRIPT_PAGE_ITEM,
    SCRIPT_SPEED_ITEM,
    BEAT_BOARD_ITEM,
    TITLE_PAGE_ITEM,
    ELEMENTS_ITEM,
    STATS_ITEM,
    SHOW_HIDE_ITEM,
    NAVIGATOR_ITEM,
    EXPORT_TEXT_ITEM,
    EXPORT_PDF_ITEM,
    STYLE_INLINE_GROUP_ITEM,
    ALIGNMENT_INLINE_GROUP_ITEM,
    CLOSE_TITLE_PAGE_ITEM,
    OVERFLOW_ITEM_SPEC,
];

/// Reusable fixed spacing specification; it is not part of the temporary composition.
pub(super) const SPACE_ITEM_SPEC: ToolbarItemSpec = ToolbarItemSpec {
    id: "space",
    label: "Space",
    accessibility_name: "Space",
    graphic: ToolbarGraphic::None,
    behavior: ToolbarBehavior::None,
    enablement: EnablementPolicy::Enabled,
    layout: ToolbarLayoutPolicy::FixedSpace(72.0),
};

pub(super) const OVERFLOW_ITEM_SPEC: ToolbarItemSpec = ToolbarItemSpec {
    id: "overflow",
    label: "More actions",
    accessibility_name: "Toolbar overflow",
    graphic: ToolbarGraphic::Icon(IconSpec::new(ICON_DOUBLE_ARROW)),
    behavior: ToolbarBehavior::OverflowMenu,
    enablement: EnablementPolicy::Enabled,
    layout: ToolbarLayoutPolicy::FixedWidth(32.0),
};
