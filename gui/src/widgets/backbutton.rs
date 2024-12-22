use iced::widget::{button, container, row, text, Container};
use iced_fonts::Bootstrap;

pub fn back_button<'a, T: Clone + 'a>(on_press: T) -> Container<'a, T>  {
    container(
        button(
            row![
                text("Back"),
                text(Bootstrap::XCircle.to_string()).font(iced_fonts::BOOTSTRAP_FONT),
            ].spacing(5)
        ).on_press(on_press)
    )
}