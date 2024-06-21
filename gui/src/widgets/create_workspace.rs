use std::path::PathBuf;

use iced::{alignment::Vertical, widget::{button, column, row, text, text_input}, Alignment, Element, Length};
use crate::{vcguimessage::VCGUIMessage, VCGUI};

pub fn new_workspace(vcgui: &VCGUI) -> Element<'static, VCGUIMessage> {
    let name_input: Element<_>  = text_input("Workspace Name", vcgui.new_workspace_name.as_ref().unwrap_or(&"".to_owned()))
        .on_input(VCGUIMessage::NewWorkspaceNameChanged)
        .into();

    let path_text: Element<_> = text(vcgui.new_workspace_path.as_ref().unwrap_or(&PathBuf::new()).to_str().unwrap())
        .width(Length::Fill)
        .into();

    let path_button = button(
        text("Choose Workspace Directory")
            .vertical_alignment(Vertical::Center),
    )
    .on_press(VCGUIMessage::NewWorkspacePathChange);

    let mut create_button = button(
        text("Create New Workspace")
            .vertical_alignment(Vertical::Center),
    );

    if let (Some(name), Some(path)) = (&vcgui.new_workspace_name, &vcgui.new_workspace_path) {
        create_button = create_button.on_press(VCGUIMessage::CreateNewWorkspace((name.clone(), path.clone())));
    }

    column![
        row![path_text, path_button]
            .align_items(Alignment::Center)
            .padding(10),
        row![name_input, create_button]
            .align_items(Alignment::Center)
            .padding(10) 
    ]
    .into()
}