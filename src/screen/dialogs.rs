use super::{Browser, Dialog, DialogKind, MainWindow};
use crate::app::{Action, App, Question};
use crate::icons as icon;
use slint::{ComponentHandle, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::rc::Rc;

const KNOWN_TAGS: usize = 8;

fn words(list: &[String]) -> ModelRc<SharedString> {
    let list: Vec<SharedString> = list.iter().map(|word| word.as_str().into()).collect();
    ModelRc::from(Rc::new(VecModel::from(list)))
}

fn logo_bytes(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "Chrome" => include_bytes!("../../assets/browsers/chrome.png"),
        "Brave" | "Brave Origin" => include_bytes!("../../assets/browsers/brave.png"),
        "Opera GX" => include_bytes!("../../assets/browsers/operagx.png"),
        "Firefox" => include_bytes!("../../assets/browsers/firefox.png"),
        "LibreWolf" => include_bytes!("../../assets/browsers/librewolf.png"),
        "Zen" => include_bytes!("../../assets/browsers/zen.png"),
        "Floorp" => include_bytes!("../../assets/browsers/floorp.png"),
        _ => return None,
    })
}

fn logo(name: &str) -> slint::Image {
    let decoded = logo_bytes(name).and_then(|bytes| image::load_from_memory(bytes).ok());
    decoded.map_or_else(slint::Image::default, |picture| {
        let picture = picture.to_rgba8();
        let pixels = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(picture.as_raw(), picture.width(), picture.height());
        slint::Image::from_rgba8(pixels)
    })
}

struct Asked {
    title: &'static str,
    words: &'static str,
    icon: &'static str,
    yes: &'static str,
    also: &'static str,
}

fn asked(app: &App, question: Question) -> Asked {
    match question {
        Question::SignOut => Asked {
            title: "Sign out of YouTube Music?",
            words: if app.pins.has_lists() {
                "Your playlists and Home leave this computer until you sign in again. This account's offline pins are removed for good."
            } else {
                "Your playlists and Home leave this computer until you sign in again."
            },
            icon: icon::SIGN_OUT,
            yes: "Sign out",
            also: if app.songs.as_ref().is_some_and(|songs| !songs.nothing_to_clear()) {
                "Clear saved audio"
            } else {
                ""
            },
        },
        Question::ClearSongs => Asked {
            title: "Clear all saved audio?",
            words: if app.pins.is_empty() {
                "Every song kept on this computer is deleted. Playing one again downloads it again."
            } else {
                "Every song kept on this computer is deleted. Pinned songs are downloaded again slowly, up to 50 a day."
            },
            icon: icon::TRASH,
            yes: "Clear saved audio",
            also: "",
        },
        Question::ResetStats => Asked {
            title: "Start your stats again?",
            words: "Every play, hour and top song counted so far is forgotten for good. Your playlists and liked songs stay as they are.",
            icon: icon::ARROW_CLOCKWISE,
            yes: "Start again",
            also: "",
        },
    }
}

pub fn refresh(app: &App, ui: &MainWindow) {
    let dialog = ui.global::<Dialog>();
    let was = dialog.get_kind();
    let kind = match (&app.sign_in, &app.folder_editor, &app.tag_editor) {
        _ if app.asking.is_some() => DialogKind::Question,
        (Some(sign_in), ..) if sign_in.picking => DialogKind::Browsers,
        (Some(_), ..) => DialogKind::SignIn,
        (_, Some(_), _) => DialogKind::Folder,
        (.., Some(_)) => DialogKind::Tags,
        _ => DialogKind::None,
    };
    if let Some(question) = app.asking {
        let asked = asked(app, question);
        dialog.set_title(asked.title.into());
        dialog.set_words(asked.words.into());
        dialog.set_icon(asked.icon.into());
        dialog.set_yes(asked.yes.into());
        dialog.set_also(asked.also.into());
    } else if let Some(sign_in) = &app.sign_in {
        dialog.set_title(if sign_in.picking { "Choose a browser" } else { "Sign in" }.into());
        dialog.set_busy(sign_in.busy);
        dialog.set_status(sign_in.status.as_str().into());
        dialog.set_promise(crate::auth::SESSION_KEPT.into());
        if kind == DialogKind::Browsers && was != kind {
            let found = sign_in.browsers.iter().map(|browser| Browser {
                name: browser.name.into(),
                logo: logo(browser.name),
                last: browser.name == app.saved.browser,
            });
            dialog.set_browsers(ModelRc::from(Rc::new(VecModel::from(found.collect::<Vec<_>>()))));
        }
    } else if let Some(editor) = &app.folder_editor {
        dialog.set_title(if editor.id.is_some() { "Edit folder" } else { "New folder" }.into());
        dialog.set_name(editor.name.as_str().into());
        dialog.set_color(i32::from(editor.color));
    } else if let Some(editor) = &app.tag_editor {
        let sidebar = &app.saved.sidebar;
        let tags = sidebar.tags_of(&editor.item.browse_id);
        let mut known = sidebar.all_tags();
        known.retain(|tag| !tags.iter().any(|own| own.eq_ignore_ascii_case(tag)));
        known.truncate(KNOWN_TAGS);
        dialog.set_title("Tags".into());
        dialog.set_words(editor.item.title.as_str().into());
        dialog.set_tags(words(tags));
        dialog.set_known_tags(words(&known));
    }
    if was != kind {
        dialog.set_kind(kind);
        if kind != DialogKind::Browsers {
            dialog.set_browsers(ModelRc::default());
        }
        if kind == DialogKind::None {
            ui.invoke_release_keys();
        }
    }
}

pub fn agree(app: &App) -> Option<Action> {
    Some(match app.asking? {
        Question::SignOut => Action::SignOut,
        Question::ResetStats => Action::ResetStats,
        Question::ClearSongs => Action::ClearSongs,
    })
}

pub fn save_folder(app: &App, name: &str, color: u8) -> Option<Action> {
    app.folder_editor.as_ref().map(|editor| Action::SaveFolder {
        id: editor.id.clone(),
        name: name.to_owned(),
        color,
    })
}

pub fn tag(app: &App, name: &str, add: bool) -> Option<Action> {
    let id = app.tag_editor.as_ref()?.item.browse_id.clone();
    let name = name.trim().to_owned();
    if name.is_empty() {
        return None;
    }
    Some(if add {
        Action::AddTag(id, name)
    } else {
        Action::RemoveTag(id, name)
    })
}
