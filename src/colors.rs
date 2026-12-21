use iced::{Color, Theme};
pub(crate) struct Colors {
    pub bg: Color,
    pub panel: Color,
    pub muted: Color,
    pub hint: Color,
    pub faded: Color,
    pub text: Color,
    pub accent: Color,
    pub success: Color,
    pub error: Color,
    pub sidebar: Color,
    pub selected: Color,
    pub busy: Color,
    pub hover: Color,
    pub line: Color,
    pub border: Color,
    pub disabled: Color,
    pub hot: Color,
    pub pending: Color,
    pub idle: Color,
}
pub(crate) const LIGHT: Colors = Colors {
    bg: iced::color!(0xfafafa),
    panel: iced::color!(0xffffff),
    muted: iced::color!(0x555b61),
    hint: iced::color!(0x60666b),
    faded: iced::color!(0x707070),
    text: iced::color!(0x171717),
    accent: iced::color!(0xa03c0c),
    success: iced::color!(0x096941),
    error: iced::color!(0xb53222),
    sidebar: iced::color!(0xf3f4f5),
    selected: iced::color!(0xffe8d9),
    busy: iced::color!(0xffe8d9),
    hover: iced::color!(0xeceef0),
    line: iced::color!(0xd9dcdf),
    border: iced::color!(0xb7bbc0),
    disabled: iced::color!(0xe4e6e9),
    hot: iced::color!(0x842f09),
    pending: iced::color!(0xc0c5ca),
    idle: iced::color!(0x72777c),
};
pub(crate) const DARK: Colors = Colors {
    bg: iced::color!(0x0d0d0d),
    panel: iced::color!(0x161616),
    muted: iced::color!(0xacaeaf),
    hint: iced::color!(0x8c8e8f),
    faded: iced::color!(0x767879),
    text: iced::color!(0xededea),
    accent: iced::color!(0xe0763f),
    success: iced::color!(0x4fc48f),
    error: iced::color!(0xf2735c),
    sidebar: iced::color!(0x111111),
    selected: iced::color!(0x2f1e15),
    busy: iced::color!(0x422414),
    hover: iced::color!(0x282828),
    line: iced::color!(0x262626),
    border: iced::color!(0x3c3c3c),
    disabled: iced::color!(0x303030),
    hot: iced::color!(0xf89259),
    pending: iced::color!(0x343434),
    idle: iced::color!(0x767676),
};
pub(crate) fn of(theme: &Theme) -> &'static Colors {
    if theme.extended_palette().is_dark {
        &DARK
    } else {
        &LIGHT
    }
}
