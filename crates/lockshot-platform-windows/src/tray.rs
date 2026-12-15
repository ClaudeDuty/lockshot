//! Tray adapter backed by the `tray-icon` crate.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use lockshot_core::ports::tray::{Tray, TrayCommand, TrayConfig, TrayError, TrayItem};
use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Which command each menu entry triggers; replaced whenever the menu is rebuilt.
type Commands = Arc<RwLock<HashMap<MenuId, TrayCommand>>>;

/// The tray icon in the Windows notification area. Must live on the event loop's thread.
pub struct WindowsTray {
    icon: TrayIcon,
    commands: Commands,
    _items: Vec<Box<dyn IsMenuItem>>,
}

impl WindowsTray {
    /// Shows the icon. `on_command` runs whenever the user picks a menu item, and with
    /// [`TrayCommand::Gallery`] on a double click of the icon; it may be called from the event
    /// loop's thread and must only forward the command (e.g. to the event loop). The menu
    /// opens with the right button, so a left double click is free for the gallery.
    pub fn new(
        config: TrayConfig,
        on_command: impl Fn(TrayCommand) + Send + Sync + 'static,
    ) -> Result<Self, TrayError> {
        let create_error = |error: &dyn std::fmt::Display| TrayError::Create(error.to_string());
        let commands: Commands = Arc::default();
        let (menu, items) = build(config.items, &commands).map_err(|e| create_error(&e))?;
        let shared = commands.clone();
        let on_command = Arc::new(on_command);
        let on_menu = on_command.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let command = shared
                .read()
                .ok()
                .and_then(|map| map.get(&event.id).copied());
            if let Some(command) = command {
                on_menu(command);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                on_command(TrayCommand::Gallery);
            }
        }));

        let (width, height) = (config.icon.width(), config.icon.height());
        let image = Icon::from_rgba(config.icon.into_pixels(), width, height)
            .map_err(|e| create_error(&e))?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(config.tooltip)
            .with_icon(image)
            .build()
            .map_err(|e| create_error(&e))?;

        Ok(Self {
            icon,
            commands,
            _items: items,
        })
    }
}

/// Builds a menu from the port's items, recording each entry's command in `commands`.
fn build(
    items: Vec<TrayItem>,
    commands: &Commands,
) -> Result<(Menu, Vec<Box<dyn IsMenuItem>>), tray_icon::menu::Error> {
    let mut map = HashMap::new();
    let menu = Menu::new();
    let mut kept = Vec::new();
    for item in items {
        let entry = entry(item, &mut map, &mut kept)?;
        menu.append(entry.as_ref())?;
        kept.push(entry);
    }
    if let Ok(mut shared) = commands.write() {
        *shared = map;
    }
    Ok((menu, kept))
}

fn entry(
    item: TrayItem,
    map: &mut HashMap<MenuId, TrayCommand>,
    kept: &mut Vec<Box<dyn IsMenuItem>>,
) -> Result<Box<dyn IsMenuItem>, tray_icon::menu::Error> {
    let (entry, command): (Box<dyn IsMenuItem>, _) = match item {
        TrayItem::Command { command, label } => {
            (Box::new(MenuItem::new(label, true, None)), Some(command))
        }
        TrayItem::Toggle {
            command,
            label,
            checked,
        } => (
            Box::new(CheckMenuItem::new(label, true, checked, None)),
            Some(command),
        ),
        TrayItem::Note { label } => (Box::new(MenuItem::new(label, false, None)), None),
        TrayItem::Separator => (Box::new(PredefinedMenuItem::separator()), None),
        TrayItem::Submenu { label, items } => {
            let submenu = Submenu::new(label, true);
            for item in items {
                let child = entry(item, map, kept)?;
                submenu.append(child.as_ref())?;
                kept.push(child);
            }
            (Box::new(submenu), None)
        }
    };
    if let Some(command) = command {
        map.insert(entry.id().clone(), command);
    }
    Ok(entry)
}

impl Tray for WindowsTray {
    fn set_tooltip(&mut self, tooltip: &str) -> Result<(), TrayError> {
        self.icon
            .set_tooltip(Some(tooltip))
            .map_err(|e| TrayError::Update(e.to_string()))
    }

    fn set_items(&mut self, items: Vec<TrayItem>) -> Result<(), TrayError> {
        let (menu, kept) =
            build(items, &self.commands).map_err(|e| TrayError::Update(e.to_string()))?;
        self.icon.set_menu(Some(Box::new(menu)));
        self._items = kept;
        Ok(())
    }
}

impl Drop for WindowsTray {
    fn drop(&mut self) {
        // The handlers own the command map and the caller's callback; release them with the icon.
        MenuEvent::set_event_handler(None);
        TrayIconEvent::set_event_handler(None::<fn(TrayIconEvent)>);
    }
}
