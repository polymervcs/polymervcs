use dioxus::prelude::*;
use validator::ValidationErrors;
use web_sys::HtmlInputElement;

pub(crate) fn set_invalidity(
    input: &Option<HtmlInputElement>,
    validation: &Result<(), ValidationErrors>,
    error_key: &str,
    custom_validity: &str,
) {
    let Some(input) = input else { return; };
    
    let has_matching_errors =  if let Err(errors) = validation
        && errors.field_errors().iter().any(|e| e.0 == error_key && !e.1.is_empty()) { true } else { false };

    if has_matching_errors {
        input.set_custom_validity(custom_validity);
    } else {
        input.set_custom_validity("");
    };   
}