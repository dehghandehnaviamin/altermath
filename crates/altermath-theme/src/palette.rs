use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeName {
    Dark,
    Light,
    Nord,
    Dracula,
    TokyoNight,
    Gruvbox,
    Catppuccin,
}

impl std::str::FromStr for ThemeName {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "dark" => Ok(Self::Dark),
            "light" => Ok(Self::Light),
            "nord" => Ok(Self::Nord),
            "dracula" => Ok(Self::Dracula),
            "tokyo-night" | "tokyonight" => Ok(Self::TokyoNight),
            "gruvbox" => Ok(Self::Gruvbox),
            "catppuccin" => Ok(Self::Catppuccin),
            _ => Err(format!(
                "unknown theme `{s}` (expected dark, light, nord, dracula, tokyo-night, gruvbox \
                 or catppuccin)"
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme {
    pub name: ThemeName,
    pub bg: String,
    pub fg: String,
    pub accent: String,
    pub critical: String,
    pub high: String,
    pub medium: String,
    pub low: String,
    pub info: String,
    pub border: String,
    pub card_bg: String,
    pub success: String,
}

impl Theme {
    pub fn get(name: ThemeName) -> Self {
        match name {
            ThemeName::Dark => Theme {
                name: ThemeName::Dark,
                bg: "#0d1117".into(),
                fg: "#e6edf3".into(),
                accent: "#58a6ff".into(),
                critical: "#f85149".into(),
                high: "#f0883e".into(),
                medium: "#d29922".into(),
                low: "#58a6ff".into(),
                info: "#8b949e".into(),
                border: "#30363d".into(),
                card_bg: "#161b22".into(),
                success: "#3fb950".into(),
            },
            ThemeName::Light => Theme {
                name: ThemeName::Light,
                bg: "#ffffff".into(),
                fg: "#1f2328".into(),
                accent: "#0969da".into(),
                critical: "#cf222e".into(),
                high: "#bc4c00".into(),
                medium: "#9a6700".into(),
                low: "#0969da".into(),
                info: "#656d76".into(),
                border: "#d0d7de".into(),
                card_bg: "#f6f8fa".into(),
                success: "#1a7f37".into(),
            },
            ThemeName::Nord => Theme {
                name: ThemeName::Nord,
                bg: "#2e3440".into(),
                fg: "#eceff4".into(),
                accent: "#88c0d0".into(),
                critical: "#bf616a".into(),
                high: "#d08770".into(),
                medium: "#ebcb8b".into(),
                low: "#81a1c1".into(),
                info: "#4c566a".into(),
                border: "#3b4252".into(),
                card_bg: "#3b4252".into(),
                success: "#a3be8c".into(),
            },
            ThemeName::Dracula => Theme {
                name: ThemeName::Dracula,
                bg: "#282a36".into(),
                fg: "#f8f8f2".into(),
                accent: "#bd93f9".into(),
                critical: "#ff5555".into(),
                high: "#ffb86c".into(),
                medium: "#f1fa8c".into(),
                low: "#8be9fd".into(),
                info: "#6272a4".into(),
                border: "#44475a".into(),
                card_bg: "#44475a".into(),
                success: "#50fa7b".into(),
            },
            ThemeName::TokyoNight => Theme {
                name: ThemeName::TokyoNight,
                bg: "#1a1b26".into(),
                fg: "#c0caf5".into(),
                accent: "#7aa2f7".into(),
                critical: "#f7768e".into(),
                high: "#ff9e64".into(),
                medium: "#e0af68".into(),
                low: "#7dcfff".into(),
                info: "#565f89".into(),
                border: "#292e42".into(),
                card_bg: "#24283b".into(),
                success: "#9ece6a".into(),
            },
            ThemeName::Gruvbox => Theme {
                name: ThemeName::Gruvbox,
                bg: "#282828".into(),
                fg: "#ebdbb2".into(),
                accent: "#83a598".into(),
                critical: "#fb4934".into(),
                high: "#fe8019".into(),
                medium: "#fabd2f".into(),
                low: "#8ec07c".into(),
                info: "#928374".into(),
                border: "#3c3836".into(),
                card_bg: "#3c3836".into(),
                success: "#b8bb26".into(),
            },
            ThemeName::Catppuccin => Theme {
                name: ThemeName::Catppuccin,
                bg: "#1e1e2e".into(),
                fg: "#cdd6f4".into(),
                accent: "#89b4fa".into(),
                critical: "#f38ba8".into(),
                high: "#fab387".into(),
                medium: "#f9e2af".into(),
                low: "#89dceb".into(),
                info: "#6c7086".into(),
                border: "#313244".into(),
                card_bg: "#313244".into(),
                success: "#a6e3a1".into(),
            },
        }
    }
}
