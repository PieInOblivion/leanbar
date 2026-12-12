// Display & bar geometry (5120x2160 at Hyprland scale 1.333333 -> 3840x27 logical, 5120x36 physical)
pub const LOGICAL_WIDTH: i32 = 3840;
pub const LOGICAL_HEIGHT: u32 = 27;
pub const BUFFER_WIDTH: usize = 5120;
pub const BUFFER_HEIGHT: usize = 36;

pub const FONT_PATH: &str = "/usr/share/fonts/noto/NotoSans-Regular.ttf";
pub const FONT_SIZE: u32 = (BUFFER_HEIGHT * 5 / 9) as u32;

// Layout metrics derived from BUFFER_HEIGHT
pub const PADDING: usize = BUFFER_HEIGHT / 3;
pub const CENTER_GAP: usize = BUFFER_HEIGHT;
pub const BATTERY_SLOT_MAX_WIDTH: usize = BUFFER_HEIGHT * 7;

// Colors (0xAARRGGBB)
pub const COLOR_WS_FOCUSED: u32 = 0xffffffff;
pub const COLOR_WS_OPEN: u32 = 0xffcba6f7;
pub const COLOR_TIME: u32 = 0xffcba6f7;
pub const COLOR_DATE: u32 = 0xff74c7ec;
pub const COLOR_BAT: u32 = 0xffa6e3a1;
