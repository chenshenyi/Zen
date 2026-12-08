//! 螢幕：Allwinner sunxi disp2 的電子紙。畫面緩衝區從 ion 配置、mmap 進來，
//! 每次把有變的列複製過去，再請驅動更新那個矩形。結構與編號見 `docs/hardware.md`「螢幕」。

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::ptr;
use std::{io, slice};

use libc::{MAP_FAILED, MAP_SHARED, PROT_READ, PROT_WRITE, c_ulong};

use crate::app::Refresh;
use crate::base::geometry::Rect;
use crate::base::log::warn;
use crate::base::numeric::index;
use crate::render::graphics::Canvas;

const FBIOGET_VSCREENINFO: u32 = 0x4600;
const ION_IOC_ALLOC: u32 = 0xC014_4900;
const ION_IOC_FREE: u32 = 0xC004_4901;
const ION_IOC_MAP: u32 = 0xC008_4902;
const DISP_EINK_UPDATE2: u32 = 0x0406;
const DISP_EINK_WAIT_FRAME_SYNC_COMPLETE: u32 = 0x4014;
/// 驅動的手寫模式：只對 DU、A2 有效，開著時更新拿不到有意義的 frame id（見 docs/hardware.md「手寫模式」）
const DISP_EINK_SET_NTX_HANDWRITE_ONOFF: u32 = 0x4015;
const ION_HEAP_CARVEOUT: u32 = 4;
const PAGE: usize = 4096;
const FORMAT_8BIT_GRAY: u32 = 0x50;
const COLOR_SPACE_GBR_F: u32 = 0x200;
const EOTF_GAMMA22: u32 = 4;

const WAVEFORM_DU: c_ulong = 0x02;
const WAVEFORM_GC16: c_ulong = 0x04;
const WAVEFORM_GL16: c_ulong = 0x20;
const FLAG_PARTIAL: c_ulong = 0x400;
const FLAG_NO_MERGE: c_ulong = 0x8000_0000;

#[expect(clippy::as_conversions, reason = "ioctl 請求碼的型別依 C 函式庫而定（musl 是 i32），位元原樣轉過去")]
const fn request(code: u32) -> libc::Ioctl {
    code as libc::Ioctl
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct IonAllocation {
    length: usize,
    align: usize,
    heap_mask: u32,
    flags: u32,
    handle: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct IonFd {
    handle: i32,
    fd: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct AreaInfo {
    x_top: u32,
    y_top: u32,
    x_bottom: u32,
    y_bottom: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct DispRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct RectSize {
    width: u32,
    height: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct Rect64 {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct FbInfo2 {
    fd: i32,
    y8_fd: i32,
    size: [RectSize; 3],
    align: [u32; 3],
    format: u32,
    color_space: u32,
    trd_right_fd: i32,
    pre_multiply: bool,
    crop: Rect64,
    flags: u32,
    scan: u32,
    eotf: u32,
    depth: i32,
    fbd_en: u32,
    metadata_fd: i32,
    metadata_size: u32,
    metadata_flag: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct Atw {
    used: bool,
    mode: i32,
    b_row: u32,
    b_col: u32,
    colf_fd: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct LayerInfo2 {
    mode: u32,
    zorder: u8,
    alpha_mode: u8,
    alpha_value: u8,
    screen_win: DispRect,
    b_trd_out: bool,
    out_trd_mode: u32,
    fb: FbInfo2,
    id: u32,
    atw: Atw,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct LayerConfig2 {
    info: LayerInfo2,
    enable: bool,
    channel: u32,
    layer_id: u32,
}

#[repr(C)]
#[derive(Debug)]
struct Update2 {
    area: *const AreaInfo,
    layer_num: c_ulong,
    update_mode: c_ulong,
    layer: *const LayerConfig2,
    frame_id: *mut u32,
    rotate: *const u32,
    cfa_use: c_ulong,
}

#[derive(Debug)]
pub struct Display {
    disp: File,
    ion: File,
    handle: i32,
    buffer_fd: OwnedFd,
    buffer: *mut u8,
    length: usize,
    /// 直式的寬高
    pub width: usize,
    pub height: usize,
}

fn open(path: &str) -> Result<File, String> {
    OpenOptions::new().read(true).write(true).open(path).map_err(|error| format!("打不開 {path}：{error}"))
}

/// 呼叫 ioctl，`argument` 是結構的指標
#[expect(unsafe_code, reason = "ioctl 是驅動的 C 介面；結構照 docs/hardware.md 的格式以 repr(C) 定義")]
fn control<T>(file: &File, code: u32, argument: &mut T) -> Result<(), String> {
    // SAFETY: 檔案描述元有效；argument 是活著的、格式符合驅動預期的結構
    let result = unsafe { libc::ioctl(file.as_raw_fd(), request(code), ptr::from_mut(argument).cast::<c_void>()) };
    if result < 0 { Err(format!("ioctl {code:#x} 失敗：{}", io::Error::last_os_error())) } else { Ok(()) }
}

impl Display {
    /// # Errors
    /// 打不開裝置或配置不了緩衝區時回傳原因
    #[expect(unsafe_code, reason = "mmap ion 配置的緩衝區")]
    pub fn open() -> Result<Self, String> {
        let framebuffer = open("/dev/fb0")?;
        let mut info = [0_u32; 40];
        control(&framebuffer, FBIOGET_VSCREENINFO, &mut info)?;
        let (first, second) = (usize::try_from(info[0]).unwrap_or(0), usize::try_from(info[1]).unwrap_or(0));
        let (width, height) = (first.min(second), first.max(second));
        if width == 0 {
            return Err("讀不到螢幕解析度".to_owned());
        }
        let ion = open("/dev/ion")?;
        let length = (width * height).div_ceil(PAGE) * PAGE;
        let mut allocation = IonAllocation { length, align: PAGE, heap_mask: ION_HEAP_CARVEOUT, flags: 0, handle: 0 };
        control(&ion, ION_IOC_ALLOC, &mut allocation)?;
        let mut mapping = IonFd { handle: allocation.handle, fd: -1 };
        control(&ion, ION_IOC_MAP, &mut mapping)?;
        // SAFETY: ION_IOC_MAP 成功時 fd 是新開的、歸我們所有的檔案描述元
        let buffer_fd = unsafe { OwnedFd::from_raw_fd(mapping.fd) };
        // SAFETY: 對剛拿到的 dmabuf 做共享讀寫映射，長度等於配置的大小
        let address = unsafe {
            libc::mmap(ptr::null_mut(), length, PROT_READ | PROT_WRITE, MAP_SHARED, buffer_fd.as_raw_fd(), 0)
        };
        if address == MAP_FAILED {
            return Err(format!("mmap 失敗：{}", io::Error::last_os_error()));
        }
        let disp = open("/dev/disp")?;
        Ok(Self {
            disp,
            ion,
            handle: allocation.handle,
            buffer_fd,
            buffer: address.cast::<u8>(),
            length,
            width,
            height,
        })
    }

    /// 緩衝區（mmap 進來的那一塊）
    #[expect(unsafe_code, reason = "把 mmap 的位址包成 slice")]
    const fn memory(&mut self) -> &mut [u8] {
        // SAFETY: buffer 指向長度 length 的有效映射，只在這個結構活著時使用，且只有這裡建立參照
        unsafe { slice::from_raw_parts_mut(self.buffer, self.length) }
    }

    /// 開關驅動的手寫模式；參數跟其他 disp 命令一樣是 7 個 ulong，第一個是開關
    pub fn set_handwriting(&self, on: bool) {
        let mut arguments: [c_ulong; 7] = [c_ulong::from(on), 0, 0, 0, 0, 0, 0];
        if let Err(error) = control(&self.disp, DISP_EINK_SET_NTX_HANDWRITE_ONOFF, &mut arguments) {
            warn(&error);
        }
    }

    /// 把畫布的 `rect` 送到螢幕；`rotation` 是驅動的旋轉值（直式 1）。`wait` 時等灰階更新畫完才返回
    pub fn present(&mut self, canvas: &Canvas, rect: Rect, refresh: Refresh, rotation: u8, wait: bool) {
        let Some(rect) = rect.intersection(canvas.rect()) else { return };
        let stride = canvas.width();
        if stride * canvas.height() > self.length {
            return;
        }
        let (left, right) = (index(rect.left), index(rect.right));
        let memory = self.memory();
        for y in index(rect.top)..index(rect.bottom) {
            let from = canvas.row(y).get(left..right).unwrap_or_default();
            if let Some(into) = memory.get_mut(y * stride + left..y * stride + right) {
                into.copy_from_slice(from);
            }
        }
        if let Err(error) = self.update(canvas, rect, refresh, rotation, wait) {
            warn(&error);
        }
    }

    fn update(&self, canvas: &Canvas, rect: Rect, refresh: Refresh, rotation: u8, wait: bool) -> Result<(), String> {
        let (width, height) = (u32::try_from(canvas.width()).unwrap_or(0), u32::try_from(canvas.height()).unwrap_or(0));
        let corner = |value: i32| u32::try_from(value).unwrap_or(0);
        let area = AreaInfo {
            x_top: corner(rect.left),
            y_top: corner(rect.top),
            x_bottom: corner(rect.right - 1),
            y_bottom: corner(rect.bottom - 1),
        };
        let fb = FbInfo2 {
            y8_fd: self.buffer_fd.as_raw_fd(),
            size: [RectSize { width, height }, RectSize::default(), RectSize::default()],
            format: FORMAT_8BIT_GRAY,
            color_space: COLOR_SPACE_GBR_F,
            pre_multiply: true,
            crop: Rect64 { x: 0, y: 0, width: i64::from(width) << 32, height: i64::from(height) << 32 },
            eotf: EOTF_GAMMA22,
            ..FbInfo2::default()
        };
        let info = LayerInfo2 {
            alpha_mode: 1,
            alpha_value: 0xFF,
            screen_win: DispRect { x: 0, y: 0, width, height },
            fb,
            ..LayerInfo2::default()
        };
        let layer = LayerConfig2 { info, enable: true, channel: 0, layer_id: 1 };
        let mode = match refresh {
            Refresh::Fast => WAVEFORM_DU | FLAG_PARTIAL,
            Refresh::Partial => WAVEFORM_GL16 | FLAG_PARTIAL,
            Refresh::Full => WAVEFORM_GC16 | FLAG_NO_MERGE,
        };
        let mut frame_id = 0_u32;
        let rotate = 90 * u32::from(rotation % 4);
        let mut update = Update2 {
            area: &raw const area,
            layer_num: 1,
            update_mode: mode,
            layer: &raw const layer,
            frame_id: &raw mut frame_id,
            rotate: &raw const rotate,
            cfa_use: 0,
        };
        control(&self.disp, DISP_EINK_UPDATE2, &mut update)?;
        if wait && refresh != Refresh::Fast {
            let mut frame: [c_ulong; 4] = [c_ulong::from(frame_id), 0, 0, 0];
            control(&self.disp, DISP_EINK_WAIT_FRAME_SYNC_COMPLETE, &mut frame)?;
        }
        Ok(())
    }
}

impl Drop for Display {
    #[expect(unsafe_code, reason = "解除 mmap")]
    fn drop(&mut self) {
        // 離開時一定關掉手寫模式，回到 Kobo 原本的系統時驅動是一般狀態
        self.set_handwriting(false);
        // SAFETY: buffer 與 length 是 open 時 mmap 的結果，之後不再使用
        unsafe {
            libc::munmap(self.buffer.cast::<c_void>(), self.length);
        }
        let mut handle = self.handle;
        let _ignored: Result<(), String> = control(&self.ion, ION_IOC_FREE, &mut handle);
    }
}
