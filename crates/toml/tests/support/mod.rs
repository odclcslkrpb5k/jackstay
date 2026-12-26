//! What must hold of every text, held against the `toml` crate: shared by the tests, the replay of
//! the corpus and the fuzz target (TS-16), so all test the same thing.

use jackstay_toml::{MAX_DEPTH, Table, Value, parse};

/// Whether `ours` and `theirs` say the same.
fn same(ours: &Table, theirs: &toml::Table) -> bool {
    ours.iter().count() == theirs.len()
        && ours.iter().zip(theirs).all(|((k, v), (tk, tv))| {
            k == tk
                && match (v, tv) {
                    (Value::String(a), toml::Value::String(b)) => a == b,
                    (Value::Integer(a), toml::Value::Integer(b)) => a == b,
                    (Value::Boolean(a), toml::Value::Boolean(b)) => a == b,
                    (Value::Table(a), toml::Value::Table(b)) => same(a, b),
                    _ => false,
                }
        })
}

/// Whether `t`, `depth` deep, holds what ours refuses though it is TOML.
fn unsupported(t: &toml::Table, depth: usize) -> bool {
    depth > MAX_DEPTH
        || t.values().any(|v| match v {
            toml::Value::Table(t) => unsupported(t, depth + 1),
            toml::Value::String(_) | toml::Value::Integer(_) | toml::Value::Boolean(_) => false,
            _ => true,
        })
}

/// What ours reads, `toml` reads the same; what ours refuses, `toml` refuses, or it holds a kind
/// of value ours says it does not take; and an error's place is in the text. Returns whether ours
/// read it.
///
/// # Errors
/// What failed, for the fuzzer's report.
pub fn check(text: &str) -> Result<bool, String> {
    let theirs = text.parse::<toml::Table>();
    match (parse(text), theirs) {
        (Ok(a), Ok(b)) if same(&a, &b) => Ok(true),
        (Ok(a), Ok(b)) => Err(format!("ours reads {a:?}, toml {b:?}")),
        (Ok(a), Err(e)) => Err(format!("ours reads {a:?}, toml refuses it: {e}")),
        (Err(e), Ok(b)) if !e.unsupported || !unsupported(&b, 1) => {
            Err(format!("ours refuses it ({e}), toml reads {b:?}"))
        }
        (Err(e), _) => {
            // One past the last character: where something is missing.
            let line = text.split('\n').nth(e.line.wrapping_sub(1));
            match line {
                Some(l) if (1..=l.chars().count() + 1).contains(&e.column) => Ok(false),
                _ => Err(format!("the error is outside the text: {e}")),
            }
        }
    }
}
