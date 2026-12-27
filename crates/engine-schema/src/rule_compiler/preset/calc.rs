// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

// Compile arithmetic before substituting arguments. No caller text is reparsed as an operator.
use super::super::parse::call;
use super::{BTreeMap, Fixed, Index, Parse, Section, get};
const ONE: i128 = 1 << 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Number {
    Scalar(i128),
    Vector([i64; 3]),
    Offset([i64; 3]),
}
impl Number {
    pub(crate) fn scalar(self) -> Result<i128, String> {
        match self {
            Self::Scalar(n) => Ok(n),
            _ => Err("expected scalar calculation".into()),
        }
    }
}

enum Expr<'a> {
    Literal(i128),
    Parameter(&'a str),
    Op(&'a str, Vec<Self>),
}
impl<'a> Expr<'a> {
    fn parse(
        text: &'a str,
        def: &Section,
        depth: usize,
        nodes: &mut usize,
    ) -> Result<Self, String> {
        *nodes += 1;
        if depth > 16 || *nodes > 128 {
            return Err("Calc exceeds depth 16 or 128 nodes".into());
        }
        if let Some(key) = text.strip_prefix("${").and_then(|s| s.strip_suffix('}')) {
            if !matches!(get(def, &format!("Type.{key}")), Some("Int" | "Fixed"))
                || !super::super::parse::list(get(def, "Arguments").unwrap_or(""))?.contains(&key)
            {
                return Err(format!("Calc requires declared numeric parameter {key}"));
            }
            return Ok(Self::Parameter(key));
        }
        if !text.contains('(') {
            return literal(text).map(Self::Literal);
        }
        let (op, children) = call(text)?;
        let count = match op {
            "Add" | "Sub" | "Mul" | "Div" | "Min" | "Max" => 2,
            "Clamp" => 3,
            "Neg" | "Trunc" => 1,
            _ => return Err(format!("unknown Calc operator {op}")),
        };
        if children.len() != count {
            return Err(format!("invalid Calc arity for {op}"));
        }
        Ok(Self::Op(
            op,
            children
                .into_iter()
                .map(|s| Self::parse(s, def, depth + 1, nodes))
                .collect::<Result<_, _>>()?,
        ))
    }
    fn eval(&self, args: &BTreeMap<String, String>) -> Result<i128, String> {
        match self {
            Self::Literal(n) => Ok(*n),
            Self::Parameter(name) => literal(
                args.get(*name)
                    .ok_or_else(|| format!("missing Calc parameter {name}"))?,
            ),
            Self::Op(op, children) => {
                let a = children[0].eval(args)?;
                if *op == "Neg" {
                    return a.checked_neg().ok_or_else(|| "Calc overflow".into());
                }
                if *op == "Trunc" {
                    return a
                        .checked_div(ONE)
                        .and_then(|v| v.checked_mul(ONE))
                        .ok_or_else(|| "Calc overflow".into());
                }
                let b = children[1].eval(args)?;
                match *op {
                    "Add" => a.checked_add(b),
                    "Sub" => a.checked_sub(b),
                    "Mul" => a.checked_mul(b).map(|v| v / ONE),
                    "Div" if b == 0 => return Err("Calc division by zero".into()),
                    "Div" => a.checked_mul(ONE).and_then(|v| v.checked_div(b)),
                    "Min" => Some(a.min(b)),
                    "Max" => Some(a.max(b)),
                    "Clamp" => {
                        let high = children[2].eval(args)?;
                        if high < b {
                            return Err("invalid Calc clamp interval".into());
                        }
                        Some(a.clamp(b, high))
                    }
                    _ => unreachable!(),
                }
                .ok_or_else(|| "Calc overflow".into())
            }
        }
    }
}
fn literal(s: &str) -> Result<i128, String> {
    if let Ok(v) = s.parse::<i64>() {
        Ok(i128::from(v) * ONE)
    } else {
        Fixed::parse(s, &mut Index::default()).map(|n| i128::from(n.0))
    }
}
fn expression<'a>(s: &'a str, def: &Section) -> Result<Expr<'a>, String> {
    let inner = s
        .strip_prefix("Calc(")
        .and_then(|v| v.strip_suffix(')'))
        .ok_or("expected Calc(expression)")?;
    Expr::parse(inner.trim(), def, 1, &mut 0)
}
pub(super) fn binding(
    text: &str,
    def: &Section,
    vars: Option<&BTreeMap<String, String>>,
) -> Result<Option<Number>, String> {
    if !text.contains("Calc(") {
        return Ok(None);
    }
    if text.starts_with("Vector3(") || text.starts_with("Offset3(") {
        let (_, parts) = call(text)?;
        if parts.len() != 3 {
            return Err("expected three vector components".into());
        }
        let mut vector = [0; 3];
        for (out, part) in vector.iter_mut().zip(parts) {
            let expr = if part.starts_with("Calc(") {
                expression(part, def)?
            } else {
                Expr::parse(part, def, 1, &mut 0)?
            };
            if let Some(args) = vars {
                *out = i64::try_from(expr.eval(args)?).map_err(|_| "Calc vector overflow")?;
            }
        }
        Ok(Some(if text.starts_with("Offset3(") {
            Number::Offset(vector)
        } else {
            Number::Vector(vector)
        }))
    } else {
        let expr = expression(text, def)?;
        vars.map(|args| expr.eval(args).map(Number::Scalar))
            .transpose()
    }
}
