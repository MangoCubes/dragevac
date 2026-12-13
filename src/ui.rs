mod card;
mod list;

use std::fs;

use gtk4::gdk::{ContentFormats, Display, DragAction, FileList, Key};
use gtk4::gio::Cancellable;
use gtk4::gio::prelude::ApplicationExt;
use gtk4::glib::{self, Priority, Propagation};
use gtk4::prelude::{BoxExt, FileExt, GtkWindowExt, StaticType, WidgetExt};
use gtk4::{Align, Box, PolicyType, ScrolledWindow, Separator};
use gtk4::{
    Application, ApplicationWindow, CssProvider, DropTargetAsync, EventControllerKey, Label,
    Orientation,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use std::path::{Path, PathBuf};

use crate::config::io::load_config;
use crate::helper::list_dir;
use crate::state::{DropItem, ItemData, StateLocation};
use crate::ui::card::Card;
use crate::ui::list::ItemList;
use crate::{debug, error};

pub fn build_ui(
    app: &Application,
    config_path: Option<&Path>,
    save: StateLocation,
    load_paths: Vec<PathBuf>,
    load_dirs: Vec<PathBuf>,
) {
    let config = load_config(config_path);
    let mut state = save.load_state();
    for path in load_paths {
        if let Ok(s) = fs::read_to_string(&path) {
            match serde_json::from_str::<Vec<DropItem>>(&s) {
                Ok(items) => state.extend(items),
                Err(e) => error!("Failed to parse load file: {}", e),
            }
        } else {
            error!("Failed to read load file: {:?}", path);
        }
    }

    load_dirs.into_iter().for_each(|d| match list_dir(&d) {
        Ok(mut items) => state.append(&mut items),
        Err(err) => error!("{}", err),
    });

    debug!("Loaded config: {:?}", config);
    debug!("Loaded state: {:?}", state);
    let window = ApplicationWindow::builder()
        .application(app)
        .title("DragEvac")
        .vexpand(true)
        .hexpand(true)
        .build();

    window.init_layer_shell();
    window.set_layer(Layer::Top);

    if config.exclusive {
        window.auto_exclusive_zone_enable();
    }
    window.set_keyboard_mode(KeyboardMode::OnDemand);

    let (top, bottom, left, right) = config.get_edges();
    window.set_anchor(Edge::Top, top);
    window.set_anchor(Edge::Bottom, bottom);
    window.set_anchor(Edge::Left, left);
    window.set_anchor(Edge::Right, right);

    let base_provider = CssProvider::new();
    base_provider.load_from_data(&config.css);
    let display = Display::default().unwrap();
    gtk4::style_context_add_provider_for_display(
        &display,
        &base_provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let key_controller = EventControllerKey::new();
    let a = app.clone();
    let w = window.clone();

    key_controller.connect_key_pressed(move |_, keyval, _, _| {
        // Quit on Escape
        if keyval == Key::Escape {
            w.set_visible(false);
            w.set_sensitive(false);
            a.quit();
            Propagation::Stop
        } else {
            Propagation::Proceed
        }
    });

    window.add_controller(key_controller);

    let vbox = Box::new(Orientation::Vertical, 0);

    let placeholder = Label::new(Some(&config.empty_text));

    if !state.is_empty() && !config.keep_text {
        placeholder.set_visible(false);
    }

    let list = ItemList::new(state);

    vbox.append(&placeholder);

    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .child(&list.list_box)
        .build();
    scroll.set_size_request(-1, config.list_height);
    vbox.append(&scroll);

    let text_formats = ContentFormats::new(&["text/uri-list", "text/plain"]);
    let file_formats = ContentFormats::for_type(FileList::static_type());
    let combined_formats = text_formats.union(&file_formats);

    let divider = Separator::builder().build();
    vbox.append(&divider);

    let cards_box = Box::new(Orientation::Horizontal, 0);
    cards_box.set_halign(Align::Center);
    for action in config.actions {
        cards_box.append(&Card::new(action));
    }

    vbox.append(&cards_box);

    if !matches!(save, StateLocation::ReadOnly(_)) {
        let drop_target = DropTargetAsync::new(Some(combined_formats), DragAction::COPY);

        drop_target.connect_drop(move |_target, drop, _x, _y| {
            // Ignore drops that originated from this program
            if drop.drag().is_some() {
                debug!("Ignoring self-drop.");
                drop.finish(DragAction::empty());
                return false;
            }

            let formats = drop.formats();
            let is_file = formats.contains_type(FileList::static_type());

            let list_box2 = list.clone();
            let placeholder2 = placeholder.clone();
            let drop_ref2 = drop.clone();
            let save2 = save.clone();

            if is_file {
                // Dropped item is a list of files
                debug!("File drop detected.");
                drop.read_value_async(
                    FileList::static_type(),
                    Priority::DEFAULT,
                    None::<&Cancellable>,
                    move |result| match result {
                        Ok(fl) => {
                            let file_list: FileList = fl.get().unwrap();
                            for file in file_list.files() {
                                let uri = file.uri().to_string();
                                let name = file
                                    .basename()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| uri.clone());
                                let item = DropItem {
                                    display_name: name,
                                    item: if file.path().map_or(false, |p| p.is_dir()) {
                                        ItemData::Dir(uri)
                                    } else {
                                        ItemData::File(uri)
                                    },
                                };
                                list_box2.add_items(vec![item]);
                                save2.write_state(&list_box2.items.borrow());
                            }

                            if !config.keep_text {
                                placeholder2.set_visible(false);
                            }

                            drop_ref2.finish(DragAction::COPY);
                        }
                        Err(err) => {
                            error!("Failed to read dropped files: {err}");
                            drop_ref2.finish(DragAction::empty());
                        }
                    },
                );
            } else {
                // Dropped item is text
                debug!("Text drop detected.");
                drop.read_value_async(
                    glib::Type::STRING,
                    Priority::DEFAULT,
                    None::<&Cancellable>,
                    move |result| match result {
                        Ok(value) => {
                            let text: String = value.get().unwrap_or_default();
                            if text.is_empty() {
                                drop_ref2.finish(DragAction::empty());
                                return;
                            }

                            let item = DropItem {
                                display_name: text.clone(),
                                item: ItemData::File(text),
                            };

                            list_box2.add_items(vec![item]);
                            save2.write_state(&list_box2.items.borrow());

                            if !config.keep_text {
                                placeholder2.set_visible(false);
                            }

                            drop_ref2.finish(DragAction::COPY);
                        }
                        Err(err) => {
                            error!("Failed to read dropped text: {err}");
                            drop_ref2.finish(DragAction::empty());
                        }
                    },
                );
            }

            true
        });

        vbox.add_controller(drop_target);
    }

    window.set_child(Some(&vbox));
    window.present();
}
