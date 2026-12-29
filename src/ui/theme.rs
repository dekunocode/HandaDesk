use gpui::{Hsla, rgb, rgba};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    #[serde(rename = "dark", alias = "Dark")]
    Dark,
    #[serde(rename = "light", alias = "Light")]
    Light,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    pub fn to_theme(self) -> Theme {
        match self {
            Self::Dark => Theme::dark(),
            Self::Light => Theme::light(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub is_dark: bool,
    pub bg: Hsla,
    pub bar_bg: Hsla,
    pub panel_bg: Hsla,
    pub card_bg: Hsla,
    pub card_hover: Hsla,
    pub card_selected_bg: Hsla,
    pub input_bg: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_soft: Hsla,
    pub accent_border: Hsla,
    pub accent_text: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub success: Hsla,
    pub success_bg: Hsla,
    pub success_border: Hsla,
    pub warning: Hsla,
    pub warning_bg: Hsla,
    pub warning_border: Hsla,
    pub danger: Hsla,
    pub danger_bg: Hsla,
    pub selection_bg: Hsla,
    pub overlay_bg: Hsla,
    pub badge_neutral_bg: Hsla,
    pub schematic_bg: Hsla,
    pub schematic_grid: Hsla,
    pub wire: Hsla,
    pub copper: Hsla,
    pub pcb_green: Hsla,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg: rgb(0x11141a).into(),
            bar_bg: rgb(0x161b23).into(),
            panel_bg: rgb(0x1a202b).into(),
            card_bg: rgb(0x202735).into(),
            card_hover: rgb(0x293244).into(),
            card_selected_bg: rgba(0x38bdf826).into(),
            input_bg: rgb(0x131821).into(),
            border: rgb(0x2d3648).into(),
            border_subtle: rgb(0x3f4a60).into(),
            accent: rgb(0x38bdf8).into(),
            accent_hover: rgb(0x56ccf2).into(),
            accent_soft: rgba(0x38bdf824).into(),
            accent_border: rgba(0x38bdf888).into(),
            accent_text: rgb(0x07121c).into(),
            text_primary: rgb(0xf1f5f9).into(),
            text_secondary: rgb(0xcbd5e1).into(),
            text_muted: rgb(0x8c9ab0).into(),
            success: rgb(0x4ade80).into(),
            success_bg: rgba(0x4ade8022).into(),
            success_border: rgba(0x4ade8070).into(),
            warning: rgb(0xfbbf24).into(),
            warning_bg: rgba(0xfbbf2422).into(),
            warning_border: rgba(0xfbbf2478).into(),
            danger: rgb(0xf87171).into(),
            danger_bg: rgba(0xf8717126).into(),
            selection_bg: rgba(0x38bdf844).into(),
            overlay_bg: rgba(0x00000080).into(),
            badge_neutral_bg: rgba(0x94a3b826).into(),
            schematic_bg: rgb(0x0d1219).into(),
            schematic_grid: rgba(0x38bdf814).into(),
            wire: rgb(0x7dd3fc).into(),
            copper: rgb(0xf59e0b).into(),
            pcb_green: rgb(0x166534).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg: rgb(0xf3f5f8).into(),
            bar_bg: rgb(0xe9eef5).into(),
            panel_bg: rgb(0xf8fafc).into(),
            card_bg: rgb(0xffffff).into(),
            card_hover: rgb(0xf1f5f9).into(),
            card_selected_bg: rgba(0x0284c71e).into(),
            input_bg: rgb(0xffffff).into(),
            border: rgb(0xd4dce6).into(),
            border_subtle: rgb(0xa8b5c8).into(),
            accent: rgb(0x0284c7).into(),
            accent_hover: rgb(0x0369a1).into(),
            accent_soft: rgba(0x0284c71a).into(),
            accent_border: rgba(0x0284c778).into(),
            accent_text: rgb(0xffffff).into(),
            text_primary: rgb(0x0f172a).into(),
            text_secondary: rgb(0x334155).into(),
            text_muted: rgb(0x64748b).into(),
            success: rgb(0x15803d).into(),
            success_bg: rgba(0x15803d1a).into(),
            success_border: rgba(0x15803d66).into(),
            warning: rgb(0xb45309).into(),
            warning_bg: rgba(0xb453091a).into(),
            warning_border: rgba(0xb4530970).into(),
            danger: rgb(0xb91c1c).into(),
            danger_bg: rgba(0xdc26261a).into(),
            selection_bg: rgba(0x0284c736).into(),
            overlay_bg: rgba(0x0f172a4d).into(),
            badge_neutral_bg: rgba(0x64748b1c).into(),
            schematic_bg: rgb(0xf8fafc).into(),
            schematic_grid: rgba(0x0284c716).into(),
            wire: rgb(0x0369a1).into(),
            copper: rgb(0xd97706).into(),
            pcb_green: rgb(0x15803d).into(),
        }
    }
}
