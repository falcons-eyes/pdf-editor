//! Keeping the key order of what is on disk.
//!
//! Typed values serialise their keys in declaration order (unknown keys last). The page writes keys in
//! the order its objects got them (`{ ...fp, name, at }`, keys added later at the end). To leave the
//! files exactly as they were when nothing changed, a save puts each object's keys back in the order
//! the same object had when it was loaded; new keys go at the end.

use serde_json::{Map, Value};
use std::collections::HashMap;

/// `new` with its objects' keys in the order of the matching objects in `old`. Objects in arrays
/// are matched by their `"id"` when they have one, otherwise by position.
pub fn reorder_like(new: Value, old: &Value) -> Value {
    match (new, old) {
        (Value::Object(mut n), Value::Object(o)) => {
            let mut out = Map::with_capacity(n.len());
            for (k, ov) in o {
                if let Some(nv) = n.shift_remove(k) {
                    out.insert(k.clone(), reorder_like(nv, ov));
                }
            }
            for (k, v) in n {
                out.insert(k, v);
            }
            Value::Object(out)
        }
        (Value::Array(n), Value::Array(o)) => {
            let id_of = |v: &Value| v.as_object().and_then(|m| m.get("id")).and_then(|id| id.as_str()).map(str::to_owned);
            let by_id: HashMap<String, &Value> = o.iter().filter_map(|v| id_of(v).map(|id| (id, v))).collect();
            Value::Array(
                n.into_iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let twin = match id_of(&v) {
                            Some(id) => by_id.get(&id).copied(),
                            None => o.get(i).filter(|t| id_of(t).is_none()),
                        };
                        match twin {
                            Some(t) => reorder_like(v, t),
                            None => v,
                        }
                    })
                    .collect(),
            )
        }
        (n, _) => n,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn follows_old_order() {
        let old = json!([{"id":"a","z":1,"y":{"q":1,"p":2}},{"id":"b","k":1,"j":2},{"x":1,"w":2}]);
        let new = json!([{"id":"b","j":3,"k":4,"new":5},{"w":0,"x":0},{"id":"a","y":{"p":0,"q":0},"z":0}]);
        let r = reorder_like(new, &old);
        assert_eq!(serde_json::to_string(&r).unwrap(), r#"[{"id":"b","k":4,"j":3,"new":5},{"w":0,"x":0},{"id":"a","z":0,"y":{"q":0,"p":0}}]"#);
    }
}
