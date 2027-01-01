//! Parameters and sums. Every parameter of the file that something else uses becomes a parameter of the part; the others
//! become the number of the step they belong to. A sum is only kept if it gives the number stored in the file.
use ecad_say::plain;
use app_doc::steps::Num;
use app_doc::{Param, Part, Values};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::dimension::{Dimension, ParameterRef, RefTarget};
use cadmpeg_ir::design::expr::{AddOp, BinaryOp, Constant, Expression, ExpressionToken, Function, MulOp, Neutral, Node, UnaryOp};
use cadmpeg_ir::design::ids::ParameterId;
use cadmpeg_ir::design::parameter::{DesignParameter, ParameterDefinition, ParameterValue};
use cadmpeg_ir::design::units::{Unit, UnitSymbol, ValueKind};
use std::collections::{HashMap, HashSet};

/// A number as a step of the part takes it: in mm or degrees, with the sum behind it where there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct Said { pub v: f64, pub sum: Option<String> }
impl Said {
    pub fn plain(v: f64) -> Self { Self { v, sum: None } }
    pub fn num(&self) -> Num { Num(self.sum.clone().unwrap_or_else(|| exact(self.v))) }
    /// The same number the other way round.
    pub fn minus(&self) -> Self { Self { v: -self.v, sum: self.sum.as_ref().map(|s| if s.chars().all(|c| c.is_alphanumeric() || c == '_') { format!("-{s}") } else { format!("-({s})") }) } }
    pub fn plus(&self, o: &Said) -> Self {
        let sum = (self.sum.is_some() || o.sum.is_some()).then(|| { let t = |s: &Said| s.sum.clone().unwrap_or_else(|| exact(s.v)); format!("{} + ({})", t(self), t(o)) });
        Self { v: self.v + o.v, sum }
    }
    /// Two numbers together, `*` or `/`.
    pub fn by(&self, o: &Said, how: char) -> Self {
        let sum = (self.sum.is_some() || o.sum.is_some()).then(|| { let t = |s: &Said| s.sum.as_ref().map_or_else(|| exact(s.v), |t| if t.chars().all(|c| c.is_alphanumeric() || c == '_') { t.clone() } else { format!("({t})") }); format!("{} {how} {}", t(self), t(o)) });
        Self { v: if how == '/' { self.v / o.v } else { self.v * o.v }, sum }
    }
    /// What a function makes of it.
    pub fn map(&self, f: impl Fn(f64) -> f64, name: &str) -> Self { Self { v: f(self.v), sum: self.sum.as_ref().map(|s| format!("{name}({s})")) } }
    pub fn times(&self, k: f64) -> Self { Self { v: self.v * k, sum: self.sum.as_ref().map(|s| format!("({s}) * {}", exact(k))) } }
}

/// All digits of a number, without the dust that calculating in cm leaves behind.
pub fn exact(v: f64) -> String { let r = (v * 1e9).round() / 1e9; format!("{}", if (r - v).abs() <= 1e-12 * v.abs().max(1.0) { r + 0.0 } else { v }) }
pub fn near(a: f64, b: f64) -> bool { (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0) }

fn is_angle(p: &DesignParameter) -> bool { matches!(&p.kind, Some(ValueKind::Quantity(q)) if q.angle == 1 && q.length == 0) }
/// The stored number, in mm or degrees.
fn stored(p: &DesignParameter) -> Option<f64> { match p.value.as_ref()? { ParameterValue::Number(v) => Some(if is_angle(p) { v.get().to_degrees() } else { v.get() }), ParameterValue::Integer(n) => Some(*n as f64), _ => None } }

pub struct Sums {
    names: HashMap<ParameterId, String>,
    all: HashMap<ParameterId, DesignParameter>,
    values: Values,
    /// The parameters of the part.
    pub params: Vec<Param>,
    /// Sums that could not be taken over: the number stands in their place.
    pub lost: Vec<String>,
}

impl Sums {
    pub fn new(ir: &CadIr) -> Self {
        let all: HashMap<ParameterId, DesignParameter> = ir.design.parameters.iter().map(|p| (p.id.clone(), p.clone())).collect();
        let mut used: HashSet<ParameterId> = HashSet::new();
        for p in &ir.design.parameters { if let ParameterDefinition::Expression(e) = &p.definition { refs(e, &mut |r| if let Some(q) = local(r) { used.insert(q.clone()); }); } }
        let mut s = Self { names: HashMap::new(), all, values: Values::default(), params: vec![], lost: vec![] };
        // Those of the user first, then the sizes of features that others use.
        let mut wanted: Vec<&DesignParameter> = ir.design.parameters.iter().filter(|p| stored(p).is_some() && (p.owner.is_none() || used.contains(&p.id))).collect();
        wanted.sort_by_key(|p| (p.owner.is_some(), p.position, digits(p.name.as_ref().map_or("", |n| n.as_str()))));
        for p in &wanted { let n = s.free(p.name.as_ref().map_or("size", |n| n.as_str())); s.names.insert(p.id.clone(), n); }
        for p in &wanted { let q = Param { id: s.names[&p.id].clone(), v: s.text(p).map_or_else(|| Num(exact(stored(p).unwrap_or(0.0))), Num), note: p.comment.clone().unwrap_or_default() }; s.params.push(q); }
        // A sum that gives another number than the file says is replaced by the number, until all agree.
        for _ in 0..=wanted.len() {
            s.values = Part { params: s.params.clone(), ..Part::default() }.values();
            let Some(i) = (0..wanted.len()).find(|&i| s.params[i].v.0.parse::<f64>().is_err() && s.values.get(&s.params[i].id).is_none_or(|v| s.values.bad.contains_key(&s.params[i].id) || !near(v, stored(wanted[i]).unwrap_or(0.0))) && s.first_wrong(&wanted, i)) else { break };
            s.lost.push(s.params[i].id.clone());
            s.params[i].v = Num(exact(stored(wanted[i]).unwrap_or(0.0)));
        }
        s
    }
    /// Whether all that a sum uses is right, so that the fault is its own.
    fn first_wrong(&self, wanted: &[&DesignParameter], i: usize) -> bool {
        let uses = app_doc::sums::names_in(&self.params[i].v.0);
        let wrong = |j: usize| uses.contains(&self.params[j].id) && self.values.get(&self.params[j].id).is_none_or(|v| !near(v, stored(wanted[j]).unwrap_or(0.0)));
        self.values.bad.contains_key(&self.params[i].id) || !(0..wanted.len()).any(wrong)
    }
    fn free(&self, name: &str) -> String {
        let mut n: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect();
        if app_doc::sums::good_name(&n).is_err() { n = format!("p_{n}"); }
        let taken = |n: &str| self.names.values().any(|m| m == n);
        if taken(&n) { (2..).map(|i| format!("{n}_{i}")).find(|m| !taken(m)).unwrap_or(n) } else { n }
    }
    /// The sum of a parameter in the words of the part.
    fn text(&self, p: &DesignParameter) -> Option<String> {
        let ParameterDefinition::Expression(e) = &p.definition else { return None };
        match e {
            Expression::Neutral(Neutral(n)) => self.say(n, 0),
            Expression::Source { tokens, .. } => tokens.iter().map(|t| match t { ExpressionToken::Text(t) => Some(t.clone()), ExpressionToken::Reference(r) => self.names.get(local(r)?).cloned() }).collect(),
        }
    }
    /// `tight` tells how strongly the neighbours pull: 1 inside of a product, 2 inside of a power.
    fn say(&self, n: &Node<ParameterRef>, tight: u8) -> Option<String> {
        let wrap = |s: String, own: u8| if own < tight { format!("({s})") } else { s };
        Some(match n {
            Node::Number { value, unit } => number(value.get(), unit)?,
            Node::Constant(Constant::Pi) => "pi".into(),
            Node::Constant(Constant::E) => exact(std::f64::consts::E),
            Node::Reference(r) => self.names.get(local(r)?)?.clone(),
            Node::Unary { op: UnaryOp::Negate, operand } => wrap(format!("-{}", self.say(operand, 2)?), 0),
            Node::Sum { first, rest } => {
                let mut s = self.say(first, 0)?;
                for (o, n) in rest { s += if *o == AddOp::Add { " + " } else { " - " }; s += &self.say(n, 1)?; }
                wrap(s, 0)
            }
            Node::Product { first, rest } => {
                let mut s = self.say(first, 1)?;
                for (o, n) in rest { s += if *o == MulOp::Multiply { " * " } else { " / " }; s += &self.say(n, 2)?; }
                wrap(s, 1)
            }
            Node::Binary { op: BinaryOp::Power, left, right } => wrap(format!("{} ^ {}", self.say(left, 3)?, self.say(right, 3)?), 2),
            Node::Call { function, args } => {
                let f = match function {
                    Function::Sin => "sin", Function::Cos => "cos", Function::Tan => "tan", Function::Asin => "asin", Function::Acos => "acos", Function::Atan => "atan", Function::Sqrt => "sqrt",
                    Function::Abs => "abs", Function::Min => "min", Function::Max => "max", Function::Floor => "floor", Function::Ceil => "ceil", Function::Round => "round", _ => return None,
                };
                format!("{f}({})", args.iter().map(|a| self.say(a, 0)).collect::<Option<Vec<_>>>()?.join("; "))
            }
            _ => return None,
        })
    }
    fn said(&self, id: &ParameterId) -> Option<Said> {
        let p = self.all.get(id)?;
        let v = stored(p)?;
        if let Some(n) = self.names.get(id) { return Some(Said { v, sum: Some(n.clone()) }); }
        Some(Said { v, sum: self.text(p).filter(|t| !app_doc::sums::plain(t) && self.values.of(t).is_ok_and(|x| near(x, v))) })
    }
    fn take<T: Copy + Into<f64>>(&self, d: &Dimension<T>, unit: f64) -> Option<Said> {
        match d { Dimension::Literal(v) => Some(Said::plain((*v).into() * unit)), Dimension::Parameter(p) => self.said(p), Dimension::Negated(p) => self.said(p).map(|s| s.minus()) }
    }
    /// A number and what it is: 0 a count, 1 a length, 2 an angle.
    pub fn with_unit(&self, id: &ParameterId) -> Option<(Said, u8)> {
        let unit = match &self.all.get(id)?.kind { Some(ValueKind::Quantity(q)) if q.length == 1 => 1, Some(ValueKind::Quantity(q)) if q.angle == 1 => 2, Some(ValueKind::Quantity(q)) if q.length == 0 && q.angle == 0 => 0, _ => return None };
        Some((self.said(id)?, unit))
    }
    pub fn len<T: Copy + Into<f64>>(&self, d: &Dimension<T>) -> Option<Said> { self.take(d, 1.0) }
    pub fn angle<T: Copy + Into<f64>>(&self, d: &Dimension<T>) -> Option<Said> { self.take(d, 180.0 / std::f64::consts::PI) }
    pub fn take_count(&self, d: &Dimension<i64>) -> Option<Said> { match d { Dimension::Literal(v) => Some(Said::plain(*v as f64)), Dimension::Parameter(p) => self.said(p), Dimension::Negated(_) => None } }
    pub fn count_of<T: Copy + Into<f64>>(&self, d: &Dimension<T>) -> Option<Said> { self.take(d, 1.0) }
    pub fn count(&self, d: &Dimension<u32>) -> Option<Said> { self.take(d, 1.0) }
    pub fn is(&self, d: &Dimension<bool>) -> bool {
        let of = |p: &ParameterId| matches!(self.all.get(p).and_then(|p| p.value.as_ref()), Some(ParameterValue::Boolean(true)));
        match d { Dimension::Literal(b) => *b, Dimension::Parameter(p) => of(p), Dimension::Negated(p) => !of(p) }
    }
}

fn digits(n: &str) -> (String, u64) { let t = n.trim_end_matches(|c: char| c.is_ascii_digit()); (t.into(), n[t.len()..].parse().unwrap_or(0)) }
fn local(r: &ParameterRef) -> Option<&ParameterId> { match &r.target { RefTarget::Parameter(p) => Some(p), RefTarget::External { .. } => None } }
fn number(v: f64, u: &Unit) -> Option<String> {
    let one = match &u.0[..] { [] => return Some(exact(v)), [f] if f.power.get() == 1 => f.symbol, _ => return None };
    Some(match one {
        UnitSymbol::Mm | UnitSymbol::Deg => exact(v), UnitSymbol::Rad => exact(v.to_degrees()), UnitSymbol::Um => exact(v * 1e-3), UnitSymbol::Yd => exact(v * 914.4),
        UnitSymbol::Cm => plain!("{} cm", exact(v)), UnitSymbol::M => format!("{} m", exact(v)), UnitSymbol::In => plain!("{} in", exact(v)), UnitSymbol::Ft => plain!("{} ft", exact(v)),
        _ => return None,
    })
}
fn refs(e: &Expression, f: &mut dyn FnMut(&ParameterRef)) {
    fn walk(n: &Node<ParameterRef>, f: &mut dyn FnMut(&ParameterRef)) {
        match n {
            Node::Reference(r) => f(r),
            Node::Unary { operand, .. } => walk(operand, f),
            Node::Binary { left, right, .. } => { walk(left, f); walk(right, f); }
            Node::Sum { first, rest } => { walk(first, f); rest.iter().for_each(|r| walk(&r.1, f)); }
            Node::Product { first, rest } => { walk(first, f); rest.iter().for_each(|r| walk(&r.1, f)); }
            Node::All(v) | Node::Any(v) | Node::Call { args: v, .. } => v.iter().for_each(|n| walk(n, f)),
            Node::If { cases, otherwise } => { cases.iter().for_each(|c| { walk(&c.0, f); walk(&c.1, f); }); walk(otherwise, f); }
            _ => {}
        }
    }
    match e { Expression::Neutral(Neutral(n)) => walk(n, f), Expression::Source { tokens, unplaced, .. } => { for t in tokens { if let ExpressionToken::Reference(r) = t { f(r); } } unplaced.iter().for_each(f); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keep_their_digits() {
        assert_eq!((exact(3.6000000000000005), exact(-0.0), exact(1.0 / 3.0)), ("3.6".into(), "0".into(), "0.3333333333333333".into()));
        let s = Said { v: 4.0, sum: Some("wall + 1".into()) };
        assert_eq!(s.minus().num().0, "-(wall + 1)");
        assert_eq!(Said { v: 3.0, sum: Some("wall".into()) }.minus().num().0, "-wall");
        assert_eq!((s.plus(&Said::plain(2.0)).v, s.plus(&Said::plain(2.0)).num().0), (6.0, "wall + 1 + (2)".into()));
        assert_eq!(digits("d12"), ("d".into(), 12));
    }
}
