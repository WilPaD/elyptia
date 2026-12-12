//! Creación rápida con una línea, igual que en la paleta de la interfaz (`web/src/lib/quickParse.ts`):
//!
//! `Revisar PR vence:viernes !alta #backend @yo lista:Sprint repite:semanal`
//!
//! Lo que no se reconoce queda en el título.

use chrono::{Datelike, Duration, NaiveDate};

#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub title: String,
    pub due_date: Option<String>,
    pub start_date: Option<String>,
    /// "urgent" | "high" | "normal" | "low"
    pub priority: Option<&'static str>,
    pub tags: Vec<String>,
    /// "me" o nombres de usuario.
    pub assignees: Vec<String>,
    pub list: Option<String>,
    /// "daily" | "weekly" | "monthly" | "yearly"
    pub recurrence: Option<&'static str>,
}

fn weekday(w: &str) -> Option<u32> {
    Some(match w {
        "domingo" | "sunday" | "dom" => 0,
        "lunes" | "monday" | "lun" => 1,
        "martes" | "tuesday" | "mar" => 2,
        "miercoles" | "miércoles" | "wednesday" | "mie" | "mié" => 3,
        "jueves" | "thursday" | "jue" => 4,
        "viernes" | "friday" | "vie" => 5,
        "sabado" | "sábado" | "saturday" | "sab" | "sáb" => 6,
        _ => return None,
    })
}

fn priority(w: &str) -> Option<&'static str> {
    Some(match w {
        "urgente" | "urgent" | "1" => "urgent",
        "alta" | "high" | "2" => "high",
        "normal" | "media" | "medium" | "3" => "normal",
        "baja" | "low" | "4" => "low",
        _ => return None,
    })
}

fn freq(w: &str) -> Option<&'static str> {
    Some(match w {
        "diaria" | "diario" | "dia" | "día" | "daily" => "daily",
        "semanal" | "semana" | "weekly" => "weekly",
        "mensual" | "mes" | "monthly" => "monthly",
        "anual" | "año" | "ano" | "yearly" => "yearly",
        _ => return None,
    })
}

/// "hoy", "mañana", "viernes", "+3d", "+2s", "2026-12-20", "20/12", "20/12/2027" → AAAA-MM-DD.
pub fn parse_date(word: &str, today: NaiveDate) -> Option<String> {
    let w = word.trim().to_lowercase();
    let fmt = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
    match w.as_str() {
        "hoy" | "today" => return Some(fmt(today)),
        "mañana" | "manana" | "tomorrow" => return Some(fmt(today + Duration::days(1))),
        "pasado" | "pasadomañana" | "pasado-mañana" => return Some(fmt(today + Duration::days(2))),
        _ => {}
    }
    if let Some(target) = weekday(&w) {
        // Próximo día con ese nombre (si es hoy, el de la semana que viene).
        let now = today.weekday().num_days_from_sunday();
        let ahead = match (target + 7 - now) % 7 {
            0 => 7,
            n => n,
        };
        return Some(fmt(today + Duration::days(ahead as i64)));
    }
    if let Some(rest) = w.strip_prefix('+') {
        let (num, unit) = rest.split_at(rest.len().saturating_sub(1));
        if let (Ok(n), "d" | "s" | "w") = (num.parse::<i64>(), unit) {
            if (0..=999).contains(&n) {
                return Some(fmt(today + Duration::days(if unit == "d" { n } else { n * 7 })));
            }
        }
        return None;
    }
    if let Ok(d) = NaiveDate::parse_from_str(&w, "%Y-%m-%d") {
        return (w.len() == 10).then(|| fmt(d));
    }
    let parts: Vec<&str> = w.split('/').collect();
    if (2..=3).contains(&parts.len()) && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        let (d, m): (u32, u32) = (parts[0].parse().ok()?, parts[1].parse().ok()?);
        if parts.len() == 3 {
            return NaiveDate::from_ymd_opt(parts[2].parse().ok()?, m, d).map(fmt);
        }
        // Sin año y ya pasada: el año que viene.
        let this = NaiveDate::from_ymd_opt(today.year(), m, d)?;
        return if this < today { NaiveDate::from_ymd_opt(today.year() + 1, m, d).map(fmt) } else { Some(fmt(this)) };
    }
    None
}

/// `members`: nombres de usuario y nombres visibles conocidos, para reconocer `@ana`.
pub fn parse(text: &str, today: NaiveDate, members: &[(String, String)]) -> Parsed {
    let mut out = Parsed::default();
    let mut rest: Vec<String> = Vec::new();
    for raw in tokens(text) {
        let token = raw.clone();
        let lower = token.to_lowercase();
        let (key, value) = match token.split_once(':') {
            Some((k, v)) if !v.is_empty() => (k.to_lowercase(), v.trim_matches('"').to_string()),
            _ => (String::new(), String::new()),
        };
        let v_lower = value.to_lowercase();

        if matches!(key.as_str(), "vence" | "due" | "para" | "fecha") {
            if let Some(d) = parse_date(&value, today) {
                out.due_date = Some(d);
                continue;
            }
        }
        if matches!(key.as_str(), "inicio" | "start" | "empieza" | "desde") {
            if let Some(d) = parse_date(&value, today) {
                out.start_date = Some(d);
                continue;
            }
        }
        if matches!(key.as_str(), "prioridad" | "priority" | "p") {
            if let Some(p) = priority(&v_lower) {
                out.priority = Some(p);
                continue;
            }
        }
        if let Some(p) = lower.strip_prefix('!').and_then(priority) {
            out.priority = Some(p);
            continue;
        }
        if matches!(key.as_str(), "lista" | "list" | "en") {
            out.list = Some(value);
            continue;
        }
        if matches!(key.as_str(), "repite" | "cada" | "repeat" | "every") {
            if let Some(f) = freq(&v_lower) {
                out.recurrence = Some(f);
                continue;
            }
        }
        if token.len() > 1 && token.starts_with('#') {
            let tag = token[1..].to_string();
            if !out.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                out.tags.push(tag);
            }
            continue;
        }
        if token.len() > 1 && token.starts_with('@') {
            let who = &lower[1..];
            let found = if matches!(who, "yo" | "me") {
                Some("me".to_string())
            } else {
                members
                    .iter()
                    .find(|(u, n)| u.to_lowercase() == who || n.to_lowercase() == who)
                    .map(|(u, _)| u.clone())
            };
            if let Some(u) = found {
                if !out.assignees.contains(&u) {
                    out.assignees.push(u);
                }
                continue;
            }
        }
        rest.push(raw);
    }
    out.title = rest.join(" ").trim().to_string();
    out
}

/// Palabras separadas por espacios; admite valores entre comillas: `lista:"Mi lista"`.
fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' if cur.contains(':') => {
                quoted = !quoted;
                cur.push(c);
            }
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn fechas() {
        let today = day("2026-12-11"); // viernes
        assert_eq!(parse_date("hoy", today).as_deref(), Some("2026-12-11"));
        assert_eq!(parse_date("mañana", today).as_deref(), Some("2026-12-12"));
        assert_eq!(parse_date("viernes", today).as_deref(), Some("2026-12-18"), "si es hoy, el de la semana que viene");
        assert_eq!(parse_date("lunes", today).as_deref(), Some("2026-12-14"));
        assert_eq!(parse_date("+3d", today).as_deref(), Some("2026-12-14"));
        assert_eq!(parse_date("+2s", today).as_deref(), Some("2026-12-25"));
        assert_eq!(parse_date("2027-01-05", today).as_deref(), Some("2027-01-05"));
        assert_eq!(parse_date("20/12", today).as_deref(), Some("2026-12-20"));
        assert_eq!(parse_date("5/1", today).as_deref(), Some("2027-01-05"), "ya pasó: el año que viene");
        assert_eq!(parse_date("31/02", today), None);
        assert_eq!(parse_date("ayer?", today), None);
    }

    #[test]
    fn linea_completa() {
        let members = vec![("ana".to_string(), "Ana López".to_string())];
        let p = parse(
            "Revisar PR vence:viernes inicio:hoy !alta #backend #Backend @yo @ana lista:\"Sprint 3\" repite:semanal a@b.com",
            day("2026-12-11"),
            &members,
        );
        assert_eq!(p.title, "Revisar PR a@b.com");
        assert_eq!(p.due_date.as_deref(), Some("2026-12-18"));
        assert_eq!(p.start_date.as_deref(), Some("2026-12-11"));
        assert_eq!(p.priority, Some("high"));
        assert_eq!(p.tags, ["backend"]);
        assert_eq!(p.assignees, ["me", "ana"]);
        assert_eq!(p.list.as_deref(), Some("Sprint 3"));
        assert_eq!(p.recurrence, Some("weekly"));
    }

    #[test]
    fn lo_desconocido_queda_en_el_titulo() {
        let p = parse("Llamar a @desconocido vence:nunca", day("2026-12-11"), &[]);
        assert_eq!(p.title, "Llamar a @desconocido vence:nunca");
        assert_eq!(p.due_date, None);
    }
}
