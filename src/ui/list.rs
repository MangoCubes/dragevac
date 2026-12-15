use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gtk4::gdk::{ContentProvider, DragAction, ModifierType};
use gtk4::gio::File;
use gtk4::gio::prelude::FileExt;
use gtk4::glib::Bytes;
use gtk4::glib::value::ToValue;
use gtk4::prelude::{BoxExt, EventControllerExt, GestureExt, ListBoxRowExt, WidgetExt};
use gtk4::{Align, Box, DragSource, EventSequenceState, GestureClick, Label, SelectionMode};
use gtk4::{ListBox, Orientation};

use crate::error;
use crate::helper::list_dir;
use crate::state::DropItem;

#[derive(Clone)]
pub struct ItemList {
    pub items: Rc<RefCell<Vec<DropItem>>>,
    pub list_box: ListBox,
    cwd: Option<Label>,
}

impl ItemList {
    pub fn new(state: Vec<DropItem>, cwd: Option<Label>) -> Self {
        let list_box = ListBox::new();
        list_box.set_selection_mode(SelectionMode::Multiple);

        let click_controller = GestureClick::new();
        let lb2 = list_box.clone();
        click_controller.connect_released(move |gesture, _, _, _| {
            if !gesture
                .current_event_state()
                .contains(ModifierType::CONTROL_MASK)
            {
                lb2.unselect_all();
            }
        });
        list_box.add_controller(click_controller);

        let ret = Self {
            items: Rc::new(RefCell::new(state)),
            list_box,
            cwd,
        };
        ret.init_rows();
        ret
    }

    fn new_row(&self, item: DropItem) -> Box {
        let row = Box::new(Orientation::Horizontal, 8);

        if item.item.is_dir() {
            let icon = Label::new(Some(" "));
            row.append(&icon);
        }

        let name = Label::new(Some(&item.display_name));
        name.set_hexpand(true);
        name.set_halign(Align::Start);

        let mime = Label::new(Some(item.item.mime()));

        row.append(&name);
        row.append(&mime);

        let double_click = GestureClick::new();
        double_click.connect_released({
            let list = self.clone();
            move |gesture, count, _, _| {
                if count < 2 {
                    return;
                }
                gesture.set_state(EventSequenceState::Claimed);
                if item.item.mime() != "text/uri-list" {
                    return;
                }
                if let Some(p) = File::for_uri(item.item.uri()).path() {
                    if p.is_dir() {
                        if let Err(e) = list.navigate_into_dir(&p) {
                            error!("{}", e);
                        }
                    }
                }
            }
        });

        row.add_controller(double_click);
        row
    }

    fn navigate_into_dir(&self, dir: &Path) -> Result<(), String> {
        let new_items = list_dir(dir)?;
        if let Some(cwd) = &self.cwd {
            cwd.set_text(&dir.to_string_lossy());
        }

        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        *self.items.borrow_mut() = new_items.clone();
        new_items.into_iter().for_each(|item| self.add_row(item));

        Ok(())
    }

    fn init_rows(&self) {
        self.items
            .borrow()
            .clone()
            .into_iter()
            .for_each(|i| self.add_row(i));
    }

    fn add_row(&self, item: DropItem) {
        let row = self.new_row(item);
        let drag_source = DragSource::new();
        drag_source.set_actions(DragAction::COPY);

        let list_box2 = self.list_box.clone();
        let items2 = self.items.clone();

        drag_source.connect_prepare(move |_, _, _| {
            let items = items2.borrow();
            let selected_items: Vec<DropItem> = list_box2
                .selected_rows()
                .iter()
                .filter_map(|row| items.get(row.index() as usize).cloned())
                .collect();
            let all_uris = selected_items
                .iter()
                .all(|i| i.item.mime() == "text/uri-list");
            let text = selected_items
                .iter()
                .map(|i| i.item.uri().to_owned())
                .collect::<Vec<String>>()
                .join("\n");
            if all_uris {
                Some(ContentProvider::for_bytes(
                    "text/uri-list",
                    &Bytes::from(text.as_bytes()),
                ))
            } else {
                Some(ContentProvider::for_value(&text.to_value()))
            }
        });
        row.add_controller(drag_source);

        self.list_box.append(&row);
    }

    pub fn add_items(&self, new: Vec<DropItem>) {
        self.items.borrow_mut().extend(new.iter().cloned());
        new.into_iter().for_each(|i| self.add_row(i));
    }
}
