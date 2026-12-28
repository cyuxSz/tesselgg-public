//! La hora del equipo frente a la universal, para saber en qué día cae un momento.

/// Segundos que hay que sumar a la hora universal para tener la del equipo. Cero si no se sabe.
#[cfg(windows)]
pub fn utc_offset() -> i64 {
    use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    // SAFETY: las dos solo devuelven una copia de la hora.
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let day = |t: &windows::Win32::Foundation::SYSTEMTIME| (t.wYear, t.wMonth, t.wDay);
    let minute = |t: &windows::Win32::Foundation::SYSTEMTIME| i64::from(t.wHour) * 60 + i64::from(t.wMinute);
    offset(day(&local).cmp(&day(&utc)) as i64, minute(&local), minute(&utc))
}

#[cfg(not(windows))]
pub fn utc_offset() -> i64 {
    0
}

/// Las zonas van de cuarto en cuarto de hora: redondear quita el minuto que pudo pasar entre las dos lecturas.
#[cfg_attr(not(windows), allow(dead_code))]
fn offset(days: i64, local: i64, utc: i64) -> i64 {
    let minutes = days * 24 * 60 + local - utc;
    (minutes + 7).div_euclid(15) * 15 * 60
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_crosses_midnight_both_ways() {
        // 20:30 del día anterior en México y 02:30 en hora universal.
        assert_eq!(offset(-1, 20 * 60 + 30, 2 * 60 + 30), -6 * 3600);
        assert_eq!(offset(1, 60, 16 * 60), 9 * 3600);
        assert_eq!(offset(0, 10 * 60 + 45, 5 * 60), 5 * 3600 + 45 * 60);
        assert_eq!(offset(0, 10 * 60, 10 * 60 + 1), 0);
        assert!(utc_offset().abs() <= 14 * 3600);
    }
}
