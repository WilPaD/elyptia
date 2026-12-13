//! Cálculo de la siguiente fecha de una tarea recurrente.

use chrono::{Datelike, Duration, NaiveDate};

use crate::models::{Freq, Recurrence};

/// Siguiente fecha según la regla. Los meses cortos se ajustan al último día
/// (31 de enero + 1 mes = 28/29 de febrero).
pub fn next_date(date: NaiveDate, rule: Recurrence) -> NaiveDate {
    let n = rule.interval.max(1) as i64;
    match rule.freq {
        Freq::Daily => date + Duration::days(n),
        Freq::Weekly => date + Duration::weeks(n),
        Freq::Monthly => add_months(date, n),
        Freq::Yearly => add_months(date, 12 * n),
    }
}

fn add_months(date: NaiveDate, months: i64) -> NaiveDate {
    let total = date.year() as i64 * 12 + date.month0() as i64 + months;
    let (year, month0) = (total.div_euclid(12) as i32, total.rem_euclid(12) as u32);
    let mut day = date.day();
    loop {
        if let Some(d) = NaiveDate::from_ymd_opt(year, month0 + 1, day) {
            return d;
        }
        day -= 1;
    }
}

/// Avanza una fecha AAAA-MM-DD; si no es válida, parte de `fallback`.
pub fn advance(date: Option<&str>, fallback: NaiveDate, rule: Recurrence) -> String {
    let base = date
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .unwrap_or(fallback);
    next_date(base, rule).format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn rule(freq: Freq, interval: u32) -> Recurrence {
        Recurrence { freq, interval, mode: Default::default() }
    }

    #[test]
    fn frecuencias() {
        assert_eq!(next_date(d("2026-12-30"), rule(Freq::Daily, 3)), d("2027-01-02"));
        assert_eq!(next_date(d("2026-12-11"), rule(Freq::Weekly, 2)), d("2026-12-25"));
        assert_eq!(next_date(d("2026-11-15"), rule(Freq::Monthly, 1)), d("2026-12-15"));
        assert_eq!(next_date(d("2026-12-15"), rule(Freq::Monthly, 1)), d("2027-01-15"));
        assert_eq!(next_date(d("2024-02-29"), rule(Freq::Yearly, 1)), d("2025-02-28"));
    }

    #[test]
    fn fin_de_mes() {
        assert_eq!(next_date(d("2027-01-31"), rule(Freq::Monthly, 1)), d("2027-02-28"));
        assert_eq!(next_date(d("2028-01-31"), rule(Freq::Monthly, 1)), d("2028-02-29"));
        assert_eq!(next_date(d("2026-08-31"), rule(Freq::Monthly, 3)), d("2026-11-30"));
    }

    #[test]
    fn intervalo_cero_cuenta_como_uno() {
        assert_eq!(next_date(d("2026-12-11"), rule(Freq::Daily, 0)), d("2026-12-12"));
    }

    #[test]
    fn avanzar_sin_fecha_usa_la_de_respaldo() {
        assert_eq!(advance(None, d("2026-12-11"), rule(Freq::Weekly, 1)), "2026-12-18");
        assert_eq!(advance(Some("mal"), d("2026-12-11"), rule(Freq::Daily, 1)), "2026-12-12");
        assert_eq!(advance(Some("2026-12-01"), d("2026-12-11"), rule(Freq::Daily, 1)), "2026-12-02");
    }
}
