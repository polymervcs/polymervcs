use dioxus::prelude::*;

/// Clearing a field's signal leaves it :user-invalid, so DaisyUI's validator still shows it as an error.
/// Only a native form reset clears that state.
pub(crate) fn reset_form(form_id: &str) {
    document::eval(&format!("document.getElementById('{form_id}')?.reset()"));
}
