mod card;
mod list;

use gtk4::gdk::{ContentFormats, Display, DragAction, FileList, Key};
use gtk4::gio::Cancellable;
use gtk4::gio::prelude::ApplicationExt;
use gtk4::glib::{self, Priority, Propagation};
use gtk4::prelude::{BoxExt, EventControllerExt, GtkWindowExt, StaticType, WidgetExt};
use gtk4::{Align, Box, PolicyType, ScrolledWindow, Separator};
use gtk4::{
    Application, ApplicationWindow, CssProvider, DropTargetAsync, EventControllerKey, Label,
    Orientation, PropagationPhase,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::config::Config;
use crate::helper::{copy_into, list_dir};
use crate::state::{DropItem, ItemData, StateLocation};
use crate::ui::card::Card;
use crate::ui::list::ItemList;
use crate::{debug, error};

pub fn focus_window(window: &gtk4::Window) {
    if !window.is_active() {
        window.set_keyboard_mode(KeyboardMode::Exclusive);
    }
    window.present();
}

pub fn build_ui(app: &Application, config: &Config, save: StateLocation, readonly: bool) {
    let state = match &save {
        StateLocation::Directory(path) => list_dir(path).unwrap_or_else(|err| {
            error!("{}", err);
            vec![]
        }),
        StateLocation::Free(_) => save.load_state(),
    };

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
    key_controller.set_propagation_phase(PropagationPhase::Capture);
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
            if w.keyboard_mode() == KeyboardMode::Exclusive {
                w.set_keyboard_mode(KeyboardMode::OnDemand);
            }
            Propagation::Proceed
        }
    });

    window.add_controller(key_controller);

    let vbox = Box::new(Orientation::Vertical, 0);

    let placeholder = Label::new(Some(&config.empty_text));

    let keep_text = config.keep_text;
    if !state.is_empty() && !keep_text {
        placeholder.set_visible(false);
    }

    vbox.append(&placeholder);
    let cwd = match &save {
        StateLocation::Directory(path) => {
            let path = path.canonicalize().unwrap_or_else(|_| path.clone());
            let label = Label::new(Some(&path.to_string_lossy()));
            label.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            vbox.append(&label);
            Some(label)
        }
        StateLocation::Free(_) => None,
    };
    let list = ItemList::new(state, cwd);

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
    for action in &config.actions {
        cards_box.append(&Card::new(action.clone()));
    }

    vbox.append(&cards_box);

    if !readonly {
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
                        Ok(val) => {
                            let action = match val.get::<FileList>() {
                                Ok(fl) => {
                                    let items: Vec<DropItem> = fl
                                        .files()
                                        .iter()
                                        .filter_map(|file| match &save2 {
                                            StateLocation::Directory(dir) => copy_into(file, dir)
                                                .inspect_err(|err| error!("{}", err))
                                                .ok(),
                                            StateLocation::Free(_) => Some(file.clone()),
                                        })
                                        .map(|file| DropItem::new(&file))
                                        .collect();
                                    if !items.is_empty() {
                                        list_box2.add_items(items);
                                        if !keep_text {
                                            placeholder2.set_visible(false);
                                        }
                                        DragAction::COPY
                                    } else {
                                        DragAction::empty()
                                    }
                                }
                                Err(e) => {
                                    error!("{}", e);
                                    DragAction::empty()
                                }
                            };

                            drop_ref2.finish(action);
                        }
                        Err(err) => {
                            error!("Failed to read dropped files: {err}");
                            drop_ref2.finish(DragAction::empty());
                        }
                    },
                );
            } else if matches!(save2, StateLocation::Directory(_)) {
                drop_ref2.finish(DragAction::empty());
                return false;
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
                                item: ItemData::Text(text),
                            };

                            list_box2.add_items(vec![item]);
                            save2.write_state(&list_box2.items.borrow());

                            if !keep_text {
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
