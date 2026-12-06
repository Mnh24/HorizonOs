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
    TASK_VIEW,
    r#"<rect x="3" y="5" width="8" height="14" rx="2"/><rect x="13" y="5" width="8" height="9" rx="2"/><path d="M13 18.5h8"/>"#
);
icon!(PLUS, r#"<path d="M12 5v14"/><path d="M5 12h14"/>"#);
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
    MOON,
    r#"<path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z"/>"#
);
icon!(
    SIGN_OUT,
    r#"<path d="M9 20H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h4"/><path d="M16 16l4-4-4-4"/><path d="M20 12H9"/>"#
);
icon!(
    BELL,
    r#"<path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15z"/><path d="M10 20.5a2 2 0 0 0 4 0"/>"#
);
icon!(
    BELL_OFF,
    r#"<path d="M8.5 5.6A6 6 0 0 1 18 11v4"/><path d="M6 11v5l-1.5 2H17"/><path d="M10 20.5a2 2 0 0 0 4 0"/><path d="M3 3l18 18"/>"#
);
icon!(CLOSE, r#"<path d="M6 6l12 12"/><path d="M18 6L6 18"/>"#);
icon!(
    RESTART,
    r#"<path d="M20 12a8 8 0 1 1-2.6-5.9"/><path d="M20 4v5h-5"/>"#
);

icon!(
    ETHERNET,
    r#"<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/><path d="M8 12V9M12 12V9M16 12V9"/>"#
);
icon!(
    VOLUME_MUTE,
    r#"<path d="M4 9.5h3l5-4v13l-5-4H4z"/><path d="M16 9.5l5 5M21 9.5l-5 5"/>"#
);
icon!(
    BATTERY,
    r#"<rect x="2.5" y="7" width="17" height="10" rx="2"/><path d="M22 10.5v3"/>"#
);
icon!(
    CHARGING,
    r#"<rect x="2.5" y="7" width="17" height="10" rx="2"/><path d="M22 10.5v3"/><path d="M11.5 8.5l-2.5 4h4l-2.5 3"/>"#
);
icon!(
    LOCK,
    r#"<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>"#
);
icon!(CHEVRON_RIGHT, r#"<path d="M9 6l6 6-6 6"/>"#);
icon!(CHEVRON_LEFT, r#"<path d="M15 6l-6 6 6 6"/>"#);
icon!(CHECK, r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#);

/// An icon of `size` logical pixels, tinted with `color`.
pub fn icon<'a>(source: &'static str, size: f32, color: Color) -> Svg<'a> {
    iced::widget::svg(svg::Handle::from_memory(source.as_bytes()))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
}
icon!(
    FOLDER,
    r#"<path d="M3 6.5a1.5 1.5 0 0 1 1.5-1.5h4.6l2 2.2h8.4a1.5 1.5 0 0 1 1.5 1.5v9.8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5z"/><path d="M3 10h18"/>"#
);
icon!(
    FILE,
    r#"<path d="M6 2.5h8l4.5 4.5v14.5H6z"/><path d="M14 2.5V7h4.5"/><path d="M9 12h6"/><path d="M9 15.5h6"/>"#
);
