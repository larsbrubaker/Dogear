//! Account and import controls.
use super::{fa, note, text_button, FlexColumn, Keeping, Ui};

/// Where the library is kept, on a site with accounts; elsewhere, nothing.
pub fn keeping(ui: &Ui, column: FlexColumn) -> FlexColumn {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let column = match state.keeping() {
        Keeping::Browser => column,
        Keeping::Guest => {
            let s = state.clone();
            let label = if cfg!(feature = "native-mac") {
                "Connect to Great Friends Games"
            } else {
                "Sign in"
            };
            column
                .add(note(
                    fonts,
                    "Sign in to have your shows, your place in each and your queue on every device.",
                ))
                .add(Box::new(text_button(fonts, label, false, move || {
                    s.sign_in()
                })))
        }
        Keeping::Account if state.library().queue_too_long() => column.add(note(
            fonts,
            "Kept in your Great Friends Games account, all but your queue: it has grown too long. \
             Take some out and it will be kept again.",
        )),
        Keeping::Account => column.add(note(
            fonts,
            "Kept in your Great Friends Games account. Audio files you add stay on this device.",
        )),
    };
    if !state.can_sign_out() {
        return column;
    }
    let s = state.clone();
    column.add(Box::new(text_button(fonts, "Sign out", false, move || {
        s.sign_out()
    })))
}

pub(super) fn imports(ui: &Ui, mut column: FlexColumn) -> FlexColumn {
    let (state, fonts) = (&ui.state, &ui.fonts);
    let button = |icon: char, name: &str, click: fn(&crate::AppState)| {
        let state = state.clone();
        Box::new(text_button(
            fonts,
            &format!("{icon}   {name}"),
            false,
            move || click(&state),
        ))
    };
    if state.can_upload_books() {
        let label = if state.keeping() == Keeping::Account {
            "Upload EPUB books"
        } else {
            "Sign in to upload EPUBs"
        };
        column = column
            .add(button(fa::BOOKS, label, crate::AppState::upload_books))
            .add(Box::new(super::Painted::new(8., |_, _| {})));
    }
    column = column.add(button(
        fa::FOLDER,
        "Add audio files from this device",
        crate::AppState::pick_files,
    ));
    column
}
