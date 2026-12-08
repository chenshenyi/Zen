//! 數值轉換：像素座標在 i32、u32、usize、f32 之間轉換。clippy 禁止 `as`，轉換集中在這裡，
//! 一律飽和（超出範圍取邊界）並寫清楚捨入方向。

/// i32 → f32；像素座標遠小於 2^24，不會失去精度
#[expect(clippy::as_conversions, clippy::cast_precision_loss, reason = "像素座標遠小於 2^24")]
#[must_use]
pub const fn f32_from_i32(value: i32) -> f32 {
    value as f32
}

/// usize → f32；用在長度與計數，遠小於 2^24
#[expect(clippy::as_conversions, clippy::cast_precision_loss, reason = "長度與計數遠小於 2^24")]
#[must_use]
pub const fn f32_from_usize(value: usize) -> f32 {
    value as f32
}

/// u64 → f32；用在算比例（字數、位元組數），差一點點的精度不影響百分比
#[expect(clippy::as_conversions, clippy::cast_precision_loss, reason = "只用來算比例")]
#[must_use]
pub const fn f32_from_u64(value: u64) -> f32 {
    value as f32
}

/// f64 → f32（幾何計算的結果，精度足夠）
#[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = "幾何座標在 f32 的精度內")]
#[must_use]
pub const fn f32_from_f64(value: f64) -> f32 {
    value as f32
}

/// f32 → i32，四捨五入、飽和（NaN 是 0）
#[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = "Rust 的 float→int `as` 本身就是飽和轉換")]
#[must_use]
pub const fn round(value: f32) -> i32 {
    value.round() as i32
}

/// f32 → i32，往下取整、飽和
#[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = "Rust 的 float→int `as` 本身就是飽和轉換")]
#[must_use]
pub const fn floor(value: f32) -> i32 {
    value.floor() as i32
}

/// f32 → i32，往上取整、飽和
#[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = "Rust 的 float→int `as` 本身就是飽和轉換")]
#[must_use]
pub const fn ceil(value: f32) -> i32 {
    value.ceil() as i32
}

/// f32 → u8，四捨五入、限制在 0～255
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "先限制在 0～255 再轉換"
)]
#[must_use]
pub const fn byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// i32 → usize，負數是 0
#[must_use]
pub fn index(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// usize → i32，超過上限取上限
#[must_use]
pub fn signed(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// u32 → i32，超過上限取上限
#[must_use]
pub fn signed_u32(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// 整數除法，除數是 0 時得 0（`/` 會被 `clippy::integer_division` 擋下）
#[must_use]
pub const fn quotient(dividend: i32, divisor: i32) -> i32 {
    match dividend.checked_div(divisor) {
        Some(value) => value,
        None => 0,
    }
}

/// usize 的整數除法，除數是 0 時得 0
#[must_use]
pub const fn quotient_usize(dividend: usize, divisor: usize) -> usize {
    match dividend.checked_div(divisor) {
        Some(value) => value,
        None => 0,
    }
}

/// `a × b + c`。不用 `mul_add`：Sage 的目標（ARMv7、vfp3）沒有融合乘加指令，`mul_add` 會變成軟體 fma 呼叫，
/// 在光柵化的內層迴圈慢很多
#[expect(clippy::suboptimal_flops, reason = "ARMv7 vfp3 沒有 FMA 指令，mul_add 會變成很慢的軟體呼叫")]
#[must_use]
pub const fn multiply_add(a: f32, b: f32, c: f32) -> f32 {
    a * b + c
}

/// 把 255 階的值乘上 255 階的比例（如透明度），結果仍是 255 階
#[must_use]
pub fn scale_byte(value: u8, factor: u8) -> u8 {
    let product = u16::from(value) * u16::from(factor) + 128;
    u8::try_from((product + (product >> 8)) >> 8).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_saturate_and_round() {
        assert_eq!(round(2.5), 3);
        assert_eq!(floor(-0.5), -1);
        assert_eq!(ceil(0.1), 1);
        assert_eq!(byte(300.0), 255);
        assert_eq!(byte(-3.0), 0);
        assert_eq!(index(-7), 0);
        assert_eq!(quotient(7, 0), 0);
        assert_eq!(quotient(7, 2), 3);
    }

    #[test]
    fn scaling_a_byte_by_a_byte_matches_exact_division() {
        for (value, factor) in [(255, 255), (255, 0), (128, 255), (200, 100), (1, 1)] {
            let exact = (f32::from(value) * f32::from(factor) / 255.0).round();
            assert_eq!(f32::from(scale_byte(value, factor)), exact, "{value} × {factor}");
        }
    }
}
