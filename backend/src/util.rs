//! Petits utilitaires sans dépendance : dates (UTC / heure de Paris),
//! montants en centimes, aléatoire.

use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------

/// Date-heure « naïve » (sans fuseau), précision microseconde.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DateTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub micro: u32,
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

impl DateTime {
    pub fn from_micros(us: i64) -> Self {
        let secs = us.div_euclid(1_000_000);
        let micro = us.rem_euclid(1_000_000) as u32;
        let days = secs.div_euclid(86_400);
        let sod = secs.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        DateTime {
            year,
            month,
            day,
            hour: (sod / 3600) as u32,
            minute: ((sod % 3600) / 60) as u32,
            second: (sod % 60) as u32,
            micro,
        }
    }

    pub fn to_micros(&self) -> i64 {
        let days = days_from_civil(self.year, self.month, self.day);
        let secs = days * 86_400
            + self.hour as i64 * 3600
            + self.minute as i64 * 60
            + self.second as i64;
        secs * 1_000_000 + self.micro as i64
    }

    pub fn now_utc() -> Self {
        let d = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self::from_micros(d.as_micros() as i64)
    }

    /// Format de stockage SQLite (identique à l'ancien serveur).
    pub fn to_db(&self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:06}",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.micro
        )
    }

    /// Lit une date stockée en base (« 2026-07-01 18:35:42.692289 »).
    pub fn parse_db(s: &str) -> Option<Self> {
        parse_naive(s.trim()).map(|(dt, _)| dt)
    }

    fn iso_base(&self) -> String {
        let mut out = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        );
        if self.micro != 0 {
            out.push_str(&format!(".{:06}", self.micro));
        }
        out
    }

    /// ISO 8601 sans fuseau (dates UTC « naïves » renvoyées telles quelles).
    pub fn iso_naive(&self) -> String {
        self.iso_base()
    }

    /// Convertit une date UTC en heure de Paris, au format ISO avec décalage.
    pub fn iso_paris(&self) -> String {
        let offset = paris_offset_for_utc(self.to_micros());
        let local = DateTime::from_micros(self.to_micros() + offset as i64 * 3_600_000_000);
        format!("{}+{:02}:00", local.iso_base(), offset)
    }

    /// Date en heure de Paris (pour les tickets).
    pub fn to_paris(&self) -> DateTime {
        let offset = paris_offset_for_utc(self.to_micros());
        DateTime::from_micros(self.to_micros() + offset as i64 * 3_600_000_000)
    }
}

/// Dernier dimanche du mois, à 01:00 UTC (règle européenne de l'heure d'été).
fn last_sunday_1h_utc(year: i64, month: u32) -> i64 {
    let last = days_in_month(year, month);
    let days = days_from_civil(year, month, last);
    // 1970-01-01 était un jeudi : (days + 4) % 7 == 0 => dimanche.
    let weekday = (days + 4).rem_euclid(7);
    let sunday = days - weekday;
    (sunday * 86_400 + 3600) * 1_000_000
}

/// Décalage de Paris (1 ou 2 heures) pour un instant UTC.
pub fn paris_offset_for_utc(utc_micros: i64) -> i32 {
    let year = DateTime::from_micros(utc_micros).year;
    let start = last_sunday_1h_utc(year, 3);
    let end = last_sunday_1h_utc(year, 10);
    if utc_micros >= start && utc_micros < end {
        2
    } else {
        1
    }
}

/// Convertit une heure locale de Paris (naïve) en UTC.
pub fn paris_local_to_utc(local: &DateTime) -> DateTime {
    let l = local.to_micros();
    // Heure d'été en priorité (comme `fold=0` pour l'heure ambiguë d'octobre).
    let as_summer = l - 2 * 3_600_000_000;
    if paris_offset_for_utc(as_summer) == 2 {
        return DateTime::from_micros(as_summer);
    }
    DateTime::from_micros(l - 3_600_000_000)
}

fn num(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// Analyse « AAAA-MM-JJ[(T| )HH:MM[:SS[.ffffff]]][Z|±HH:MM] ».
/// Retourne la date et le décalage éventuel en minutes.
pub fn parse_naive(s: &str) -> Option<(DateTime, Option<i32>)> {
    if s.len() < 10 {
        return None;
    }
    let (date, rest) = s.split_at(10);
    let b = date.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let year = num(&date[0..4])? as i64;
    let month = num(&date[5..7])?;
    let day = num(&date[8..10])?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    let mut dt = DateTime { year, month, day, hour: 0, minute: 0, second: 0, micro: 0 };
    if rest.is_empty() {
        return Some((dt, None));
    }
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    // Fuseau éventuel.
    let (time, tz) = if let Some(t) = rest.strip_suffix(['Z', 'z']) {
        (t, Some(0))
    } else if let Some(pos) = rest.rfind(['+', '-']) {
        let (t, z) = rest.split_at(pos);
        let sign = if z.starts_with('-') { -1 } else { 1 };
        let z = &z[1..];
        let (zh, zm) = if let Some((h, m)) = z.split_once(':') {
            (num(h)?, num(m)?)
        } else if z.len() == 4 {
            (num(&z[..2])?, num(&z[2..])?)
        } else {
            (num(z)?, 0)
        };
        (t, Some(sign * (zh as i32 * 60 + zm as i32)))
    } else {
        (rest, None)
    };
    let mut parts = time.splitn(3, ':');
    dt.hour = num(parts.next()?)?;
    dt.minute = num(parts.next()?)?;
    if let Some(sec) = parts.next() {
        let (s, frac) = match sec.split_once(['.', ',']) {
            Some((s, f)) => (s, Some(f)),
            None => (sec, None),
        };
        dt.second = num(s)?;
        if let Some(f) = frac {
            if f.is_empty() || !f.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let mut digits: String = f.chars().take(6).collect();
            while digits.len() < 6 {
                digits.push('0');
            }
            dt.micro = digits.parse().ok()?;
        }
    }
    if dt.hour > 23 || dt.minute > 59 || dt.second > 59 {
        return None;
    }
    Some((dt, tz))
}

// ---------------------------------------------------------------------------
// Montants (en centimes)
// ---------------------------------------------------------------------------

/// « 12.50 » (format renvoyé par l'API).
pub fn money_str(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let c = cents.abs();
    format!("{sign}{}.{:02}", c / 100, c % 100)
}

/// Convertit une valeur NUMERIC lue en base en centimes.
pub fn cents_from_sql(v: rusqlite::types::ValueRef<'_>) -> i64 {
    use rusqlite::types::ValueRef;
    match v {
        ValueRef::Integer(i) => i * 100,
        ValueRef::Real(f) => (f * 100.0).round() as i64,
        ValueRef::Text(t) => std::str::from_utf8(t)
            .ok()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .map(|f| (f * 100.0).round() as i64)
            .unwrap_or(0),
        _ => 0,
    }
}

/// Valeur à stocker dans une colonne NUMERIC (comme l'ancien serveur : entier
/// si le montant est rond, sinon nombre à virgule).
pub fn cents_to_sql(cents: i64) -> rusqlite::types::Value {
    if cents % 100 == 0 {
        rusqlite::types::Value::Integer(cents / 100)
    } else {
        rusqlite::types::Value::Real(cents as f64 / 100.0)
    }
}

/// Division arrondie « au pair le plus proche » (arrondi bancaire).
pub fn div_round_half_even(num: i64, den: i64) -> i64 {
    if den == 0 {
        return 0;
    }
    let q = num.div_euclid(den);
    let r = num.rem_euclid(den);
    match (2 * r).cmp(&den) {
        std::cmp::Ordering::Less => q,
        std::cmp::Ordering::Greater => q + 1,
        std::cmp::Ordering::Equal => {
            if q % 2 == 0 {
                q
            } else {
                q + 1
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Aléatoire
// ---------------------------------------------------------------------------

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    getrandom::getrandom(&mut buf).expect("générateur aléatoire indisponible");
    buf
}

pub fn uuid4() -> String {
    let mut b = random_bytes::<16>();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_dates() {
        let d = DateTime::parse_db("2026-07-01 18:35:42.692289").unwrap();
        assert_eq!(d.to_db(), "2026-07-01 18:35:42.692289");
        assert_eq!(DateTime::from_micros(d.to_micros()), d);
        assert_eq!(d.iso_paris(), "2026-07-01T20:35:42.692289+02:00");
        let w = DateTime::parse_db("2026-12-12 16:16:00.000000").unwrap();
        assert_eq!(w.iso_paris(), "2026-12-12T17:16:00+01:00");
        assert_eq!(w.iso_naive(), "2026-12-12T16:16:00");
    }

    #[test]
    fn dst_edges() {
        // 29/03/2026 : passage à l'heure d'été à 01:00 UTC.
        let before = DateTime::parse_db("2026-03-29 00:59:59.000000").unwrap();
        let after = DateTime::parse_db("2026-03-29 01:00:00.000000").unwrap();
        assert_eq!(paris_offset_for_utc(before.to_micros()), 1);
        assert_eq!(paris_offset_for_utc(after.to_micros()), 2);
        let local = DateTime::parse_db("2026-07-01 00:00:00").unwrap();
        assert_eq!(paris_local_to_utc(&local).to_db(), "2026-06-30 22:00:00.000000");
    }

    #[test]
    fn money() {
        assert_eq!(money_str(1250), "12.50");
        assert_eq!(div_round_half_even(5, 2), 2);
        assert_eq!(div_round_half_even(7, 2), 4);
        assert_eq!(div_round_half_even(1000, 3), 333);
    }
}
