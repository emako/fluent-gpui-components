use super::{NumberBoxValidation, nb_format_value, nb_parse_value};
use std::rc::Rc;

/// A formatter and its inverse travel together, including during spin and Escape.
pub trait NumberFormatter: 'static {
    fn format(&self, value: f64) -> String;
    fn parse(&self, text: &str) -> Option<f64>;
}

#[derive(Clone, Default)]
pub(super) struct NumberFormat {
    pub formatter: Option<Rc<dyn NumberFormatter>>,
    pub expression: bool,
}

#[derive(Clone, Debug)]
pub struct NumberBoxEdit {
    pub value: f64,
    pub text: String,
    pub changed: bool,
    pub valid: bool,
}

pub(super) fn same(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

pub(super) fn coerce(n: f64, min: f64, max: f64, validation: NumberBoxValidation) -> f64 {
    if validation == NumberBoxValidation::Disabled || n.is_nan() {
        return n;
    }
    n.max(min).min(max)
}

impl NumberFormat {
    pub fn print(&self, n: f64, precision: Option<usize>) -> String {
        if n.is_nan() {
            return String::new();
        }
        match &self.formatter {
            Some(f) => f.format(n),
            None => nb_format_value(n, precision),
        }
    }

    fn literal(&self, text: &str) -> Option<f64> {
        match &self.formatter {
            Some(f) => f.parse(text),
            None => nb_parse_value(text),
        }
        .filter(|n| n.is_finite())
    }

    fn parse(&self, text: &str) -> Option<f64> {
        if !self.expression {
            return self.literal(text);
        }
        let mut input = Expression { text, format: self };
        let n = input.evaluate(0, 0)?;
        input.text.trim().is_empty().then_some(n)
    }

    pub fn validate(
        &self,
        text: &str,
        old: f64,
        min: f64,
        max: f64,
        precision: Option<usize>,
        validation: NumberBoxValidation,
    ) -> NumberBoxEdit {
        let parsed = if text.trim().is_empty() {
            Some(f64::NAN)
        } else {
            self.parse(text.trim())
        };
        let value = coerce(parsed.unwrap_or(old), min, max, validation);
        let text = if parsed.is_none() && validation == NumberBoxValidation::Disabled {
            text.to_string()
        } else {
            self.print(value, precision)
        };
        NumberBoxEdit {
            value,
            changed: !same(old, value),
            text,
            valid: parsed.is_some(),
        }
    }
}

// Like WinUI NumberBoxParser, all five operators are left associative.
// Limit nesting independently of the input size to protect the UI thread.
struct Expression<'a> {
    text: &'a str,
    format: &'a NumberFormat,
}
impl Expression<'_> {
    fn evaluate(&mut self, min_prec: u8, depth: u8) -> Option<f64> {
        if depth > 64 {
            return None;
        }
        self.text = self.text.trim_start();
        let mut value = if let Some(rest) = self.text.strip_prefix('(') {
            self.text = rest;
            let v = self.evaluate(0, depth + 1)?;
            self.text = self.text.trim_start().strip_prefix(')')?;
            v
        } else {
            let len = self
                .text
                .char_indices()
                .find(|&(i, ch)| {
                    if matches!(ch, '+' | '-') && (i == 0 || self.text[..i].ends_with(['e', 'E'])) {
                        return false;
                    }
                    ch.is_whitespace() || "+-*/^()".contains(ch)
                })
                .map_or(self.text.len(), |(i, _)| i);
            if len == 0 {
                return None;
            }
            let (literal, rest) = self.text.split_at(len);
            self.text = rest;
            self.format.literal(literal)?
        };
        loop {
            self.text = self.text.trim_start();
            let Some(op) = self.text.as_bytes().first().copied() else {
                break;
            };
            let prec = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                b'^' => 3,
                b')' => break,
                _ => return None,
            };
            if prec < min_prec {
                break;
            }
            self.text = &self.text[1..];
            let rhs = self.evaluate(prec + 1, depth + 1)?;
            value = match op {
                b'+' => value + rhs,
                b'-' => value - rhs,
                b'*' => value * rhs,
                b'/' => value / rhs,
                _ => value.powf(rhs),
            };
            if !value.is_finite() {
                return None;
            }
        }
        Some(value)
    }
}
