use std::rc::Rc;

use dioxus::html::MountedData;
use web_sys::HtmlInputElement;

#[cfg(feature = "web")]
pub fn get_input(mounted_data: Rc<MountedData>) -> Option<HtmlInputElement> {
    use dioxus::web::WebEventExt;
    use web_sys::wasm_bindgen::JsCast;

    let element = mounted_data.as_web_event();
    element.dyn_into::<HtmlInputElement>().ok()
}

#[cfg(not(feature = "web"))]
pub fn get_input(_: Rc<MountedData>) -> Option<HtmlInputElement> {
    None
}