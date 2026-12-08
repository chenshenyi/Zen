//! 尺寸與顏色（像素，300 DPI：12 像素約 1 公釐）。手指點得到的東西至少 9 公釐見方。

pub const BLACK: u8 = 0;
pub const WHITE: u8 = 255;
/// 次要文字
pub const GRAY: u8 = 0x60;
/// 分隔線、未填的進度
pub const LIGHT_GRAY: u8 = 0xC8;

/// 上下列的高度
pub const BAR_HEIGHT: i32 = 132;
/// 列裡的圖示
pub const ICON_SIZE: i32 = 60;
pub const PADDING: i32 = 48;
/// 粗線（外框、上下列的分隔）
pub const THICK: i32 = 4;
/// 細線（清單的分隔）
pub const THIN: i32 = 2;

pub const TITLE_SIZE: f32 = 46.0;
pub const BODY_SIZE: f32 = 40.0;
pub const SMALL_SIZE: f32 = 31.0;

/// 書庫的一列
pub const ROW_HEIGHT: i32 = 170;
/// 選單的一項
pub const MENU_ROW: i32 = 120;
