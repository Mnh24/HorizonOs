//! Line icons, drawn on a 24x24 grid with a 2px stroke. They are tinted at
//! draw time, so the colour in the source does not matter.

use iced::widget::svg::{self, Svg};
use iced::Color;

macro_rules! icon {
    ($name:ident, $body:literal) => {
        pub const $name: &str = concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"##,
            $body,
            "</svg>"
        );
    };
}

icon!(
    SEARCH,
    r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>"#
);
icon!(
    START,
    r#"<path d="M2.5 15.5h19"/><path d="M6 15.5a6 6 0 0 1 12 0"/><path d="M7 19.5h10"/>"#
);
icon!(
    WIFI,
    r#"<path d="M2.5 9a14 14 0 0 1 19 0"/><path d="M6 12.8a9 9 0 0 1 12 0"/><path d="M9.3 16.3a4 4 0 0 1 5.4 0"/><circle cx="12" cy="19.5" r="0.6"/>"#
);
icon!(
    WIFI_OFF,
    r#"<path d="M6 12.8a9 9 0 0 1 3-1.9"/><path d="M15.5 11.2a9 9 0 0 1 2.5 1.6"/><path d="M9.3 16.3a4 4 0 0 1 5.4 0"/><circle cx="12" cy="19.5" r="0.6"/><path d="M3 3l18 18"/>"#
);
icon!(BLUETOOTH, r#"<path d="M7 7.5l10 9-5 4.5V3l5 4.5-10 9"/>"#);
icon!(
    MOON,
    r#"<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5z"/>"#
);
icon!(
    CONTRAST,
    r#"<circle cx="12" cy="12" r="9"/><path d="M12 3v18"/><path d="M12 7.5l6.2-2"/><path d="M12 12h9"/><path d="M12 16.5l6.2 2"/>"#
);
icon!(
    VOLUME,
    r#"<path d="M4 9.5h3l5-4v13l-5-4H4z"/><path d="M15.5 9a4.5 4.5 0 0 1 0 6"/><path d="M18.3 6.5a8 8 0 0 1 0 11"/>"#
);
icon!(
    SUN,
    r#"<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4"/>"#
);

icon!(
    POWER,
    r#"<path d="M12 3v9"/><path d="M6.6 6.9a8 8 0 1 0 10.8 0"/>"#
);
icon!(
    RESTART,
    r#"<path d="M20 12a8 8 0 1 1-2.6-5.9"/><path d="M20 4v5h-5"/>"#
);

/// An icon of `size` logical pixels, tinted with `color`.
pub fn icon<'a>(source: &'static str, size: f32, color: Color) -> Svg<'a> {
    iced::widget::svg(svg::Handle::from_memory(source.as_bytes()))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
}
