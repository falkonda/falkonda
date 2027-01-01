//! Transfer functions (LAPLACE): expressions of `s` as one polynomial over another.

use crate::expr::{Binary, Expr};
use crate::scope::Scopes;

/// `above / below * exp(-delay * s)`. The factors begin with that of `s^0`.
#[derive(Clone, Debug, PartialEq)]
pub struct Transfer {
    pub above: Vec<f64>,
    pub below: Vec<f64>,
    pub delay: f64,
}

/// Names that stand for something that contains `s`.
type Args<'e> = &'e [(&'e str, Transfer)];

/// More than this would be numbers of no meaning.
const MOST: usize = 60;

impl Transfer {
    fn number(value: f64) -> Transfer {
        Transfer { above: vec![value], below: vec![1.0], delay: 0.0 }
    }

    fn fixed(&self) -> Option<f64> {
        let is_fixed = self.above.len() == 1 && self.below.len() == 1 && self.delay == 0.0;
        is_fixed.then(|| self.above[0] / self.below[0])
    }

    fn times(self, other: Transfer) -> Transfer {
        Transfer {
            above: product(&self.above, &other.above),
            below: product(&self.below, &other.below),
            delay: self.delay + other.delay,
        }
    }

    fn inverse(self) -> Transfer {
        Transfer { above: self.below, below: self.above, delay: -self.delay }
    }

    fn plus(self, other: Transfer) -> Result<Transfer, String> {
        if self.fixed() == Some(0.0) {
            return Ok(other);
        }
        if other.fixed() == Some(0.0) {
            return Ok(self);
        }
        if self.delay != other.delay {
            return Err("the sum of parts with different delays is not supported".to_string());
        }
        if self.below == other.below {
            let above = sum(&self.above, &other.above);
            return Ok(Transfer { above, ..self });
        }
        Ok(Transfer {
            above: sum(&product(&self.above, &other.below), &product(&other.above, &self.below)),
            below: product(&self.below, &other.below),
            delay: self.delay,
        })
    }

    fn power(self, exponent: f64) -> Result<Transfer, String> {
        if let Some(base) = self.fixed() {
            return Ok(Transfer::number(base.powf(exponent)));
        }
        if exponent.fract() != 0.0 || exponent.abs() > MOST as f64 {
            return Err(format!("`s` to the power of {exponent} is no ratio of polynomials"));
        }
        let base = if exponent < 0.0 { self.inverse() } else { self };
        let times = (0..exponent.abs() as usize).map(|_| base.clone());
        Ok(times.fold(Transfer::number(1.0), Transfer::times))
    }

    /// Reads an expression as seen from a frame.
    pub(crate) fn read(scopes: &Scopes, frame: usize, expr: &Expr) -> Result<Transfer, String> {
        let mut read = read(scopes, frame, &[], expr, 0)?;
        for part in [&mut read.above, &mut read.below] {
            while part.len() > 1 && part.last() == Some(&0.0) {
                part.pop();
            }
            if part.len() > MOST {
                return Err(format!("a polynomial of the order {} is too high", part.len() - 1));
            }
        }
        if read.below == [0.0] {
            return Err("the transfer function divides by zero".to_string());
        }
        if read.delay < 0.0 {
            return Err("the transfer function looks into the future".to_string());
        }
        Ok(read)
    }
}

fn product(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut all = vec![0.0; a.len() + b.len() - 1];
    for (i, a) in a.iter().enumerate() {
        for (j, b) in b.iter().enumerate() {
            all[i + j] += a * b;
        }
    }
    all
}

fn sum(a: &[f64], b: &[f64]) -> Vec<f64> {
    let at = |part: &[f64], at: usize| part.get(at).copied().unwrap_or(0.0);
    (0..a.len().max(b.len())).map(|i| at(a, i) + at(b, i)).collect()
}

/// Whether `s`, or a name that contains it, is in an expression.
fn contains(args: Args, expr: &Expr) -> bool {
    let inner = |expr: &Expr| contains(args, expr);
    match expr {
        Expr::Name(name) => name == "s" || args.iter().any(|(arg, _)| arg == name),
        Expr::Negate(a) | Expr::Not(a) => inner(a),
        Expr::Binary(_, a, b) => inner(a) || inner(b),
        Expr::Choice(parts) => parts.iter().any(inner),
        Expr::Call(_, values) => values.iter().any(inner),
        _ => false,
    }
}

fn read(
    scopes: &Scopes,
    frame: usize,
    args: Args,
    expr: &Expr,
    depth: usize,
) -> Result<Transfer, String> {
    if !contains(args, expr) {
        return Ok(Transfer::number(scopes.number(frame, expr)?));
    }
    if depth > 100 {
        return Err("the functions refer to themselves".to_string());
    }
    let inner = |expr: &Expr| read(scopes, frame, args, expr, depth + 1);
    match expr {
        Expr::Name(name) => Ok(match args.iter().find(|(arg, _)| arg == name) {
            Some((_, value)) => value.clone(),
            None => Transfer { above: vec![0.0, 1.0], below: vec![1.0], delay: 0.0 },
        }),
        Expr::Negate(a) => Ok(inner(a)?.times(Transfer::number(-1.0))),
        Expr::Binary(op, a, b) => {
            let (a, b) = (inner(a)?, inner(b)?);
            match op {
                Binary::Add => a.plus(b),
                Binary::Subtract => a.plus(b.times(Transfer::number(-1.0))),
                Binary::Multiply => Ok(a.times(b)),
                Binary::Divide => Ok(a.times(b.inverse())),
                Binary::Power => match b.fixed() {
                    Some(exponent) => a.power(exponent),
                    None => Err("`s` is in an exponent".to_string()),
                },
                _ => Err("`s` is compared with something".to_string()),
            }
        }
        Expr::Call(name, values) => {
            if let Some(function) = scopes.function(frame, name) {
                let known = function.args.iter().map(String::as_str);
                let given: Vec<_> = values.iter().map(inner).collect::<Result<_, _>>()?;
                let args: Vec<_> = known.zip(given).collect();
                return read(scopes, frame, &args, &function.body, depth + 1);
            }
            match (name.as_str(), &values[..]) {
                ("exp", [value]) => {
                    let Transfer { above, below, delay } = inner(value)?;
                    match (&above[..], &below[..]) {
                        ([start, slope], [below]) if delay == 0.0 => Ok(Transfer {
                            above: vec![(start / below).exp()],
                            below: vec![1.0],
                            delay: -slope / below,
                        }),
                        _ => Err("only `exp` of a multiple of `s` is a delay".to_string()),
                    }
                }
                ("pwr" | "pow", [base, exponent]) => {
                    inner(base)?.power(scopes.number(frame, exponent)?)
                }
                _ => Err(format!("`{name}` of `s` is no ratio of polynomials")),
            }
        }
        _ => Err("this is no transfer function".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratios() {
        let s = Transfer { above: vec![0.0, 1.0], below: vec![1.0], delay: 0.0 };
        // 1 / (1 + 2 s) + s
        let lag = s.clone().times(Transfer::number(2.0)).plus(Transfer::number(1.0)).unwrap();
        let all = lag.inverse().plus(s.clone()).unwrap();
        assert_eq!((all.above, all.below), (vec![1.0, 1.0, 2.0], vec![1.0, 2.0]));
        assert_eq!(s.clone().power(-2.0).unwrap().below, [0.0, 0.0, 1.0]);
        assert!(s.power(0.5).is_err());
    }
}
