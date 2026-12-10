use gtk4::{
    Align, DropTargetAsync, Frame, Label,
    gdk::{ContentFormats, DragAction, FileList},
    gio::{Cancellable, File, prelude::FileExt},
    glib::{Priority, types::StaticType},
    prelude::{FrameExt, WidgetExt},
};

use crate::config::action::Action;
use crate::state::{DropItem, ItemData};
use crate::{debug, error};

pub struct Card {}

impl Card {
    pub fn new(action: Action) -> Frame {
        let card = Frame::builder()
            .css_classes(["action-card", "card"])
            .build();

        if let Some(class_name) = &action.class_name {
            card.add_css_class(class_name);
        }

        let text_formats = ContentFormats::new(&["text/uri-list", "text/plain"]);
        let file_formats = ContentFormats::for_type(FileList::static_type());
        let combined_formats = text_formats.union(&file_formats);
        let card_label = Label::new(Some(&action.title));
        card_label.set_halign(Align::Center);
        card_label.set_valign(Align::Center);
        card.set_child(Some(&card_label));

        let card_drop_target =
            DropTargetAsync::new(Some(combined_formats.clone()), DragAction::COPY);

        card_drop_target.connect_drop(move |_target, drop, _x, _y| {
            // Ignore self drop
            if action.block_self_drop && drop.drag().is_some() {
                debug!("Self drop into the card ignored.");
                drop.finish(DragAction::empty());
                return false;
            }

            let formats = drop.formats();

            // Check if the format is acceptable
            if !action.accept.is_empty() {
                let acceptable = action
                    .accept
                    .iter()
                    .any(|mime| formats.contain_mime_type(mime));
                if !acceptable {
                    drop.finish(DragAction::empty());
                    return false;
                }
            }

            let action_clone = action.clone();

            // Handler
            let handle_dropped_items = move |drops: Vec<DropItem>| {
                let uris = drops
                    .iter()
                    .map(|i| i.item.uri().to_string())
                    .collect::<Vec<String>>();
                let uris_str = uris.join(&action_clone.concat);
                let paths = drops
                    .iter()
                    .map(|i| {
                        if i.item.mime() == "text/uri-list" {
                            File::for_uri(i.item.uri())
                                .path()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| i.item.uri().to_string())
                        } else {
                            i.item.uri().to_string()
                        }
                    })
                    .collect::<Vec<String>>();
                let paths_str = paths.join(&action_clone.concat);
                let home_str =
                    std::env::var("HOME").expect("Can't get environment variable $HOME.");

                let processed: Vec<String> =
                    action_clone
                        .command
                        .into_iter()
                        .fold(Vec::new(), |mut acc, arg| {
                            match arg.as_str() {
                                "%%ITEMS" => acc.push("%ITEMS".to_owned()),
                                "%ITEMS" => acc.extend(paths.clone()),
                                "%%URIS" => acc.push("%URIS".to_owned()),
                                "%URIS" => acc.extend(uris.clone()),
                                other => {
                                    let replaced = other
                                        .replace("%%ITEMSSTR", "\0ITEMSSTR\0")
                                        .replace("%%HOME", "\0HOME\0")
                                        .replace("%%URISSTR", "\0URISSTR\0")
                                        .replace("%ITEMSSTR", &paths_str)
                                        .replace("%HOME", &home_str)
                                        .replace("%URISSTR", &uris_str)
                                        .replace("\0ITEMSSTR\0", "%ITEMSSTR")
                                        .replace("\0HOME\0", "%HOME")
                                        .replace("\0URISSTR\0", "%URISSTR");

                                    acc.push(replaced);
                                }
                            };
                            acc
                        });

                if let Some((cmd, args_slice)) = processed.split_first() {
                    match std::process::Command::new(cmd).args(args_slice).spawn() {
                        Ok(_) => debug!("Executed command: {:?}", processed),
                        Err(e) => error!("Failed to execute command: {}", e),
                    }
                }
            };

            let drop_ref = drop.clone();
            drop.read_value_async(
                FileList::static_type(),
                Priority::DEFAULT,
                None::<&Cancellable>,
                move |result| match result {
                    Ok(fl) => {
                        let file_list: FileList = match fl.get() {
                            Ok(f) => f,
                            Err(err) => {
                                error!("Card failed to read files: {}", err);
                                drop_ref.finish(DragAction::empty());
                                return;
                            }
                        };
                        let drops = file_list
                            .files()
                            .iter()
                            .map(|f| {
                                let uri = f.uri().to_string();
                                DropItem {
                                    display_name: f
                                        .basename()
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_else(|| uri.clone()),
                                    item: if f.path().map_or(false, |p| p.is_dir()) {
                                        ItemData::Dir(uri)
                                    } else {
                                        ItemData::File(uri)
                                    },
                                }
                            })
                            .collect();
                        handle_dropped_items(drops);
                        drop_ref.finish(DragAction::COPY);
                    }
                    Err(err) => {
                        error!("Card failed to read files: {}", err);
                        drop_ref.finish(DragAction::empty());
                    }
                },
            );
            true
        });

        card.add_controller(card_drop_target);
        card
    }
}
