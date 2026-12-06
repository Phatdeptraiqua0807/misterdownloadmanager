//! The macOS status menu uses the same commands and menu items as the desktop tray.
//! Running downloads occupy its first rows, so each progress window is one click away.

use std::cell::Cell;
use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem};

pub(super) struct StatusMenu {
    menu: Menu,
    divider: Cell<bool>,
}

impl StatusMenu {
    pub fn new(menu: Menu) -> Self {
        Self {
            menu,
            divider: Cell::new(false),
        }
    }

    pub fn update_downloads(&self, running: &[(u64, String)], ids: &mut Vec<(MenuId, u64)>) {
        if ids
            .iter()
            .map(|(_, id)| id)
            .eq(running.iter().map(|(id, _)| id))
        {
            for (row, (_, label)) in self.menu.items().iter().zip(running) {
                if let Some(item) = row.as_menuitem() {
                    item.set_text(label);
                }
            }
            return;
        }
        for _ in 0..ids.len() + usize::from(self.divider.replace(false)) {
            self.menu.remove_at(0);
        }
        ids.clear();
        let has_commands = !self.menu.items().is_empty();
        for (id, name) in running {
            let item = MenuItem::new(name, true, None);
            if self.menu.insert(&item, ids.len()).is_ok() {
                ids.push((item.id().clone(), *id));
            }
        }
        if !ids.is_empty() && has_commands {
            self.divider.set(
                self.menu
                    .insert(&PredefinedMenuItem::separator(), ids.len())
                    .is_ok(),
            );
        }
    }
}
