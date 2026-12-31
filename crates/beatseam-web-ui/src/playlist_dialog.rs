//! Naming a playlist of the person's own, and confirming its deletion. The host leaves both to the view.

use leptos::html;
use leptos::prelude::*;

use crate::bridge::{create_playlist, delete_playlist, rename_playlist};

#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    Create,
    /// Both carry the playlist's current name.
    Rename(String),
    Delete(String),
}

#[component]
pub fn PlaylistDialog(open: RwSignal<Option<Dialog>>) -> impl IntoView {
    view! { {move || open.get().map(|dialog| contents(dialog, open))} }
}

fn contents(dialog: Dialog, open: RwSignal<Option<Dialog>>) -> impl IntoView {
    let (title, confirm) = match dialog {
        Dialog::Create => ("New playlist", "Create"),
        Dialog::Rename(_) => ("Rename playlist", "Rename"),
        Dialog::Delete(_) => ("Delete playlist?", "Delete"),
    };
    let current = match &dialog {
        Dialog::Rename(name) => name.clone(),
        _ => String::new(),
    };
    let name = RwSignal::new(current);
    let field = NodeRef::<html::Input>::new();
    let cancel = NodeRef::<html::Button>::new();
    // The keyboard starts in the name field, or on Cancel where there is nothing to type.
    Effect::new(move |_| {
        if let Some(input) = field.get() {
            // Set here: the field's own value may not be in yet, and there would be nothing to select.
            input.set_value(&name.get_untracked());
            let _ = input.focus();
            input.select();
        } else if let Some(button) = cancel.get() {
            let _ = button.focus();
        }
    });
    let deleted = match &dialog {
        Dialog::Delete(name) => Some(format!("\"{name}\" will be deleted from your account, on every device. The songs in it are not deleted.")),
        _ => None,
    };
    let asks_name = deleted.is_none();
    let submit = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let typed = name.get();
        match dialog {
            Dialog::Delete(_) => delete_playlist(),
            _ if typed.trim().is_empty() => return,
            Dialog::Create => create_playlist(typed),
            Dialog::Rename(_) => rename_playlist(typed),
        }
        open.set(None);
    };
    view! {
        <div class="backdrop" on:keydown=move |e| if e.key() == "Escape" { open.set(None) }>
            <form class="modal" role="dialog" aria-modal="true" aria-label=title on:submit=submit>
                <strong>{title}</strong>
                {deleted.map(|text| view! { <p>{text}</p> })}
                {asks_name.then(|| view! {
                    <input node_ref=field type="text" aria-label="Playlist name" placeholder="Playlist name" prop:value=name on:input=move |e| name.set(event_target_value(&e))/>
                })}
                <div class="toolbar">
                    <button node_ref=cancel type="button" class="small" on:click=move |_| open.set(None)>"Cancel"</button>
                    <button type="submit" class=if asks_name { "small" } else { "danger" } disabled=move || asks_name && name.get().trim().is_empty()>{confirm}</button>
                </div>
            </form>
        </div>
    }
}
