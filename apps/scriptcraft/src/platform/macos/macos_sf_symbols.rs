//! Main-thread-only AppKit SF Symbols images for selected native menu items.

use super::macos_menu::{find_unique_item_by_title, retain_native_menu};
use super::request_visible_menu_item_image;
use muda::Menu;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSImage, NSMenu, NSMenuItem};
use objc2_foundation::{NSSize, NSString};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;

use crate::chrome::menu_items::{MenuEntrySpec, MENU_CATALOG};

#[derive(Clone, Copy)]
enum SfSymbolItem {
    FileNew,
    FileOpen,
    FileClose,
    FileSave,
    FileSaveAs,
    EditUndo,
    EditRedo,
    EditCut,
    EditCopy,
    EditPaste,
}

impl SfSymbolItem {
    fn catalog_mapping(self) -> (&'static str, &'static str) {
        match self {
            Self::FileNew => ("file.new", "plus"),
            Self::FileOpen => ("file.open", "arrow.up.right"),
            Self::FileClose => ("file.close", "xmark"),
            Self::FileSave => ("file.save", "square.and.arrow.down"),
            Self::FileSaveAs => ("file.save-as", "square.and.arrow.down.on.square"),
            Self::EditUndo => ("edit.undo", "arrow.uturn.backward"),
            Self::EditRedo => ("edit.redo", "arrow.uturn.forward"),
            Self::EditCut => ("edit.cut", "scissors"),
            Self::EditCopy => ("edit.copy", "doc.on.doc"),
            Self::EditPaste => ("edit.paste", "doc.on.clipboard"),
        }
    }
}

const ITEM_SYMBOLS: &[SfSymbolItem] = &[
    SfSymbolItem::FileNew,
    SfSymbolItem::FileOpen,
    SfSymbolItem::FileClose,
    SfSymbolItem::FileSave,
    SfSymbolItem::FileSaveAs,
    SfSymbolItem::EditUndo,
    SfSymbolItem::EditRedo,
    SfSymbolItem::EditCut,
    SfSymbolItem::EditCopy,
    SfSymbolItem::EditPaste,
];

/// Retains each catalog item resolved from the installed muda hierarchy.
/// The `Rc` marker keeps these AppKit references confined to the UI thread.
pub(super) struct SfSymbolsAdapter {
    _root_menu: Option<Retained<NSMenu>>,
    _items: HashMap<&'static str, Retained<NSMenuItem>>,
    _main_thread_only: PhantomData<Rc<()>>,
}

impl SfSymbolsAdapter {
    /// Resolves requested menu items once after muda has installed the root menu,
    /// then applies only images for which both item and symbol are available.
    pub(super) fn install(root: &Menu) -> Self {
        let requests = requested_symbols();
        let Some(_main_thread) = MainThreadMarker::new() else {
            return Self::empty();
        };
        let Some(root_menu) = retain_native_menu(root) else {
            return Self::empty();
        };

        let mut menus = HashMap::new();
        for (menu_label, _, _, _) in &requests {
            menus.entry(*menu_label).or_insert_with(|| {
                find_unique_item_by_title(&root_menu, menu_label).and_then(|item| item.submenu())
            });
        }

        let mut items = HashMap::with_capacity(requests.len());
        let mut images = HashMap::with_capacity(requests.len());
        for (menu_label, item_id, symbol_name, label) in &requests {
            if let Some(item) = menus
                .get(menu_label)
                .and_then(Option::as_ref)
                .and_then(|menu| find_unique_item_by_title(menu, label))
            {
                items.insert(*item_id, item);
            }
            if let Some(image) = template_symbol_image(symbol_name) {
                images.insert(*item_id, image);
            }
        }

        for (_, item_id, _, _) in &requests {
            if let (Some(item), Some(image)) = (items.get(item_id), images.get(item_id)) {
                item.setImage(Some(image));
                request_visible_menu_item_image(item);
            }
        }

        Self {
            _root_menu: Some(root_menu),
            _items: items,
            _main_thread_only: PhantomData,
        }
    }

    fn empty() -> Self {
        Self {
            _root_menu: None,
            _items: HashMap::new(),
            _main_thread_only: PhantomData,
        }
    }
}

fn requested_symbols() -> Vec<(&'static str, &'static str, &'static str, &'static str)> {
    MENU_CATALOG
        .iter()
        .flat_map(|menu| {
            menu.entries.iter().filter_map(move |entry| {
                let MenuEntrySpec::Item(item) = entry else {
                    return None;
                };
                ITEM_SYMBOLS
                    .iter()
                    .find(|symbol_item| symbol_item.catalog_mapping().0 == item.id)
                    .map(|symbol_item| {
                        (
                            menu.label,
                            item.id,
                            symbol_item.catalog_mapping().1,
                            item.label,
                        )
                    })
            })
        })
        .collect()
}

fn template_symbol_image(symbol_name: &str) -> Option<Retained<NSImage>> {
    let name = NSString::from_str(symbol_name);
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, None)?;
    image.setSize(NSSize::new(18.0, 18.0));
    image.setTemplate(true);
    Some(image)
}
