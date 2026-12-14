//! Validation des données reçues, avec les mêmes règles et le même format
//! d'erreur 422 que l'ancien serveur (FastAPI / Pydantic).

use serde_json::{json, Map, Value};

use crate::api::ApiError;

pub type Obj = Map<String, Value>;

/// Valeur d'un champ optionnel : absent, `null` explicite, ou valeur.
pub enum Opt<T> {
    Absent,
    Null,
    Set(T),
}

pub struct Checker {
    pub errors: Vec<Value>,
}

fn loc(path: &[Value]) -> Value {
    Value::Array(path.to_vec())
}

impl Checker {
    pub fn new() -> Self {
        Checker { errors: Vec::new() }
    }

    pub fn push(&mut self, kind: &str, path: &[Value], msg: impl Into<String>, input: Value, ctx: Option<Value>) {
        let mut e = Map::new();
        e.insert("type".into(), kind.into());
        e.insert("loc".into(), loc(path));
        e.insert("msg".into(), Value::String(msg.into()));
        e.insert("input".into(), input);
        if let Some(c) = ctx {
            e.insert("ctx".into(), c);
        }
        self.errors.push(Value::Object(e));
    }

    pub fn finish(self) -> Result<(), ApiError> {
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(ApiError::validation(self.errors))
        }
    }

    fn missing(&mut self, path: &[Value], obj: &Obj) {
        self.push("missing", path, "Field required", Value::Object(obj.clone()), None);
    }

    // --- chaînes ----------------------------------------------------------

    fn check_str(&mut self, path: &[Value], v: &Value, min: usize, max: usize) -> Option<String> {
        let Value::String(s) = v else {
            self.push("string_type", path, "Input should be a valid string", v.clone(), None);
            return None;
        };
        let n = s.chars().count();
        if n < min {
            let unit = if min == 1 { "character" } else { "characters" };
            self.push(
                "string_too_short",
                path,
                format!("String should have at least {min} {unit}"),
                v.clone(),
                Some(json!({ "min_length": min })),
            );
            return None;
        }
        if n > max {
            let unit = if max == 1 { "character" } else { "characters" };
            self.push(
                "string_too_long",
                path,
                format!("String should have at most {max} {unit}"),
                v.clone(),
                Some(json!({ "max_length": max })),
            );
            return None;
        }
        Some(s.clone())
    }

    pub fn req_str(&mut self, obj: &Obj, base: &[Value], key: &str, min: usize, max: usize) -> Option<String> {
        let path = [base, &[Value::from(key)]].concat();
        match obj.get(key) {
            None => {
                self.missing(&path, obj);
                None
            }
            Some(v) => self.check_str(&path, v, min, max),
        }
    }

    /// Champ texte optionnel (null accepté) avec valeur par défaut `None`.
    pub fn opt_str(&mut self, obj: &Obj, base: &[Value], key: &str, min: usize, max: usize) -> Opt<String> {
        let path = [base, &[Value::from(key)]].concat();
        match obj.get(key) {
            None => Opt::Absent,
            Some(Value::Null) => Opt::Null,
            Some(v) => match self.check_str(&path, v, min, max) {
                Some(s) => Opt::Set(s),
                None => Opt::Absent,
            },
        }
    }

    // --- entiers ------------------------------------------------------------

    fn check_int(&mut self, path: &[Value], v: &Value) -> Option<i64> {
        match v {
            Value::Bool(b) => Some(*b as i64),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Some(i)
                } else {
                    let f = n.as_f64().unwrap_or(f64::NAN);
                    if f.is_finite() && f.fract() == 0.0 && f.abs() < 9.2e18 {
                        Some(f as i64)
                    } else {
                        self.push(
                            "int_from_float",
                            path,
                            "Input should be a valid integer, got a number with a fractional part",
                            v.clone(),
                            None,
                        );
                        None
                    }
                }
            }
            Value::String(s) => match s.trim().parse::<i64>() {
                Ok(i) => Some(i),
                Err(_) => {
                    self.push(
                        "int_parsing",
                        path,
                        "Input should be a valid integer, unable to parse string as an integer",
                        v.clone(),
                        None,
                    );
                    None
                }
            },
            _ => {
                self.push("int_type", path, "Input should be a valid integer", v.clone(), None);
                None
            }
        }
    }

    fn bounds(&mut self, path: &[Value], v: &Value, i: i64, gt: Option<i64>, ge: Option<i64>, le: Option<i64>) -> Option<i64> {
        if let Some(g) = gt {
            if i <= g {
                self.push("greater_than", path, format!("Input should be greater than {g}"), v.clone(), Some(json!({ "gt": g })));
                return None;
            }
        }
        if let Some(g) = ge {
            if i < g {
                self.push(
                    "greater_than_equal",
                    path,
                    format!("Input should be greater than or equal to {g}"),
                    v.clone(),
                    Some(json!({ "ge": g })),
                );
                return None;
            }
        }
        if let Some(l) = le {
            if i > l {
                self.push(
                    "less_than_equal",
                    path,
                    format!("Input should be less than or equal to {l}"),
                    v.clone(),
                    Some(json!({ "le": l })),
                );
                return None;
            }
        }
        Some(i)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn req_int(&mut self, obj: &Obj, base: &[Value], key: &str, gt: Option<i64>, ge: Option<i64>, le: Option<i64>) -> Option<i64> {
        let path = [base, &[Value::from(key)]].concat();
        match obj.get(key) {
            None => {
                self.missing(&path, obj);
                None
            }
            Some(v) => {
                let i = self.check_int(&path, v)?;
                self.bounds(&path, v, i, gt, ge, le)
            }
        }
    }

    pub fn opt_int(&mut self, obj: &Obj, base: &[Value], key: &str, gt: Option<i64>, ge: Option<i64>, le: Option<i64>) -> Opt<i64> {
        let path = [base, &[Value::from(key)]].concat();
        match obj.get(key) {
            None => Opt::Absent,
            Some(Value::Null) => Opt::Null,
            Some(v) => match self.check_int(&path, v).and_then(|i| self.bounds(&path, v, i, gt, ge, le)) {
                Some(i) => Opt::Set(i),
                None => Opt::Absent,
            },
        }
    }

    // --- booléens -----------------------------------------------------------

    fn check_bool(&mut self, path: &[Value], v: &Value) -> Option<bool> {
        let parsed = match v {
            Value::Bool(b) => Some(*b),
            Value::Number(n) => match n.as_f64() {
                Some(f) if f == 0.0 => Some(false),
                Some(f) if f == 1.0 => Some(true),
                _ => None,
            },
            Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                "0" | "off" | "f" | "false" | "n" | "no" => Some(false),
                "1" | "on" | "t" | "true" | "y" | "yes" => Some(true),
                _ => None,
            },
            _ => {
                self.push("bool_type", path, "Input should be a valid boolean", v.clone(), None);
                return None;
            }
        };
        if parsed.is_none() {
            self.push(
                "bool_parsing",
                path,
                "Input should be a valid boolean, unable to interpret input",
                v.clone(),
                None,
            );
        }
        parsed
    }

    pub fn bool_or(&mut self, obj: &Obj, base: &[Value], key: &str, default: bool) -> bool {
        let path = [base, &[Value::from(key)]].concat();
        match obj.get(key) {
            None => default,
            Some(v) => self.check_bool(&path, v).unwrap_or(default),
        }
    }

    pub fn opt_bool(&mut self, obj: &Obj, base: &[Value], key: &str) -> Opt<bool> {
        let path = [base, &[Value::from(key)]].concat();
        match obj.get(key) {
            None => Opt::Absent,
            Some(Value::Null) => Opt::Null,
            Some(v) => match self.check_bool(&path, v) {
                Some(b) => Opt::Set(b),
                None => Opt::Absent,
            },
        }
    }

    // --- montants (Decimal > 0, 10 chiffres, 2 décimales) -------------------

    fn check_price(&mut self, path: &[Value], v: &Value) -> Option<i64> {
        let text = match v {
            Value::Number(n) => n.to_string(),
            Value::String(s) => s.trim().to_string(),
            _ => {
                self.push("decimal_type", path, "Decimal input should be an integer, float, string or Decimal object", v.clone(), None);
                return None;
            }
        };
        let Some((negative, digits, exponent)) = parse_decimal(&text) else {
            self.push("decimal_parsing", path, "Input should be a valid decimal", v.clone(), None);
            return None;
        };
        // Forme normalisée (sans zéros superflus à droite).
        let mut digits = digits.trim_start_matches('0').to_string();
        let mut exponent = exponent;
        while digits.ends_with('0') {
            digits.pop();
            exponent += 1;
        }
        let places = if exponent < 0 { (-exponent) as usize } else { 0 };
        let whole = if exponent >= 0 {
            digits.len() + exponent as usize
        } else {
            digits.len().saturating_sub(places)
        };
        let total_digits = if digits.is_empty() { 1 } else { whole.max(0) + places };
        if total_digits > 10 {
            self.push(
                "decimal_max_digits",
                path,
                "Decimal input should have no more than 10 digits in total",
                v.clone(),
                Some(json!({ "max_digits": 10 })),
            );
            return None;
        }
        if places > 2 {
            self.push(
                "decimal_max_places",
                path,
                "Decimal input should have no more than 2 decimal places",
                v.clone(),
                Some(json!({ "decimal_places": 2 })),
            );
            return None;
        }
        let mut cents: i64 = if digits.is_empty() { 0 } else { digits.parse().unwrap_or(0) };
        let shift = exponent + 2;
        for _ in 0..shift.max(0) {
            cents *= 10;
        }
        if negative {
            cents = -cents;
        }
        if cents <= 0 {
            self.push("greater_than", path, "Input should be greater than 0", v.clone(), Some(json!({ "gt": 0 })));
            return None;
        }
        Some(cents)
    }

    pub fn req_price(&mut self, obj: &Obj, base: &[Value], key: &str) -> Option<i64> {
        let path = [base, &[Value::from(key)]].concat();
        match obj.get(key) {
            None => {
                self.missing(&path, obj);
                None
            }
            Some(v) => self.check_price(&path, v),
        }
    }

    pub fn opt_price(&mut self, obj: &Obj, base: &[Value], key: &str) -> Opt<i64> {
        let path = [base, &[Value::from(key)]].concat();
        match obj.get(key) {
            None => Opt::Absent,
            Some(Value::Null) => Opt::Null,
            Some(v) => match self.check_price(&path, v) {
                Some(c) => Opt::Set(c),
                None => Opt::Absent,
            },
        }
    }
}

/// Analyse un nombre décimal : (négatif, chiffres, exposant base 10).
fn parse_decimal(s: &str) -> Option<(bool, String, i64)> {
    let s = s.replace('_', "");
    let (negative, s) = match s.strip_prefix('-') {
        Some(r) => (true, r.to_string()),
        None => (false, s.strip_prefix('+').unwrap_or(&s).to_string()),
    };
    let (mantissa, exp) = match s.split_once(['e', 'E']) {
        Some((m, e)) => (m.to_string(), e.parse::<i64>().ok()?),
        None => (s.clone(), 0),
    };
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((i, f)) => (i.to_string(), f.to_string()),
        None => (mantissa.clone(), String::new()),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    if !int_part.bytes().all(|b| b.is_ascii_digit()) || !frac_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((negative, format!("{int_part}{frac_part}"), exp - frac_part.len() as i64))
}

/// Corps JSON attendu sous forme d'objet.
pub fn body_object(body: &[u8]) -> Result<Obj, ApiError> {
    let mut c = Checker::new();
    if body.iter().all(|b| b.is_ascii_whitespace()) {
        c.push("missing", &[Value::from("body")], "Field required", Value::Null, None);
        return Err(c.finish().unwrap_err());
    }
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(other) => {
            c.push(
                "model_attributes_type",
                &[Value::from("body")],
                "Input should be a valid dictionary or object to extract fields from",
                other,
                None,
            );
            Err(c.finish().unwrap_err())
        }
        Err(e) => {
            let pos = byte_offset(body, e.line(), e.column());
            c.push(
                "json_invalid",
                &[Value::from("body"), Value::from(pos)],
                "JSON decode error",
                json!({}),
                Some(json!({ "error": json_error_reason(&e) })),
            );
            Err(c.finish().unwrap_err())
        }
    }
}

/// Message d'erreur JSON proche de celui de Python.
fn json_error_reason(e: &serde_json::Error) -> &'static str {
    let msg = e.to_string();
    if msg.starts_with("key must be a string") {
        "Expecting property name enclosed in double quotes"
    } else if msg.starts_with("expected `:`") {
        "Expecting ':' delimiter"
    } else if msg.starts_with("expected `,` or `}`") {
        "Expecting ',' delimiter"
    } else if msg.starts_with("trailing characters") {
        "Extra data"
    } else {
        "Expecting value"
    }
}

fn byte_offset(body: &[u8], line: usize, column: usize) -> usize {
    let mut cur = 1;
    let mut start = 0;
    for (i, b) in body.iter().enumerate() {
        if cur == line {
            break;
        }
        if *b == b'\n' {
            cur += 1;
            start = i + 1;
        }
    }
    start + column.saturating_sub(1)
}

/// Paramètre entier dans l'URL (chemin ou requête).
pub fn int_param(kind: &str, name: &str, raw: &str) -> Result<i64, ApiError> {
    raw.trim().parse::<i64>().map_err(|_| {
        ApiError::validation(vec![json!({
            "type": "int_parsing",
            "loc": [kind, name],
            "msg": "Input should be a valid integer, unable to parse string as an integer",
            "input": raw,
        })])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn price(v: Value) -> Option<i64> {
        Checker::new().check_price(&[], &v)
    }

    #[test]
    fn prices() {
        assert_eq!(price(json!(2.5)), Some(250));
        assert_eq!(price(json!("3")), Some(300));
        assert_eq!(price(json!("2.50")), Some(250));
        assert_eq!(price(json!(2.555)), None);
        assert_eq!(price(json!(0)), None);
        assert_eq!(price(json!("abc")), None);
        assert_eq!(price(json!(99999999.99)), Some(9999999999));
        assert_eq!(price(json!(1e2)), Some(10000));
    }
}
