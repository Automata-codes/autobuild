/// Mean of `values`, scaled by 1000 and rounded to nearest integer.
/// Empty input returns 0.
pub fn average_milli(values: &[i32]) -> i32 {
    if values.is_empty() {
        return 0;
    }
    let sum: i64 = values.iter().map(|v| *v as i64).sum();
    // BUG: truncates instead of rounding to nearest.
    ((sum as f64 / values.len() as f64) * 1000.0) as i32
}

/// Percentage of `part` in `whole`, integer division.
/// A zero `whole` returns 0 instead of panicking.
pub fn percentage(part: i32, whole: i32) -> i32 {
    // BUG: panics on whole == 0.
    part * 100 / whole
}

/// Clamp a percentage into 0..=100.
pub fn clamp_percent(x: i32) -> i32 {
    // BUG: never clamps the upper bound.
    if x < 0 {
        0
    } else {
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn average_scales_and_rounds() {
        assert_eq!(average_milli(&[10, 20, 30]), 20000);
        assert_eq!(average_milli(&[1, 2]), 1500);
        assert_eq!(average_milli(&[1, 1, 2]), 1333);
        assert_eq!(average_milli(&[1, 2, 2]), 1667);
        assert_eq!(average_milli(&[]), 0);
    }

    #[test]
    fn percentage_handles_zero_whole() {
        assert_eq!(percentage(1, 4), 25);
        assert_eq!(percentage(5, 0), 0);
    }

    #[test]
    fn clamp_percent_bounds() {
        assert_eq!(clamp_percent(50), 50);
        assert_eq!(clamp_percent(150), 100);
        assert_eq!(clamp_percent(-5), 0);
    }
}
