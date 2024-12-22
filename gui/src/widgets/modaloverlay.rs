use iced::{border, widget::{container, mouse_area, opaque}, Element, Padding, Theme};

pub fn modal_overlay<'a, T: Clone + 'a>(overlay: Element<'a, T>, dismiss_message: T) -> Element<'a, T> {
    opaque(
        mouse_area(opaque(
            container(
                container(
                    overlay
                )
                .style(overlay_style)
            )
            .style(background_style)
            .padding(Padding::new(50.0))
        ))
        .on_press(dismiss_message)
    )
}

fn background_style(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    let mut background = palette.background.weak.color;
    background.a = 0.67;

    container::Style {
        background: Some(background.into()),
        ..container::Style::default()
    }
}

fn overlay_style(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(theme.extended_palette().background.strong.color.into()),
        border: border::rounded(10),
        ..container::Style::default()
    }
}