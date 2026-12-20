//! Whole numbers are written without a fraction (`28`, not `28.0`), the way
//! JavaScript's `JSON.stringify` writes them, so both writers give the same text.

use serde::Serializer;

const MAX_EXACT: f64 = 9_007_199_254_740_992.0; // 2^53

pub(crate) fn whole<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.fract() == 0.0 && v.abs() < MAX_EXACT {
        s.serialize_i64(*v as i64)
    } else {
        s.serialize_f64(*v)
    }
}

pub(crate) fn whole_opt<S: Serializer>(v: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some(v) => whole(v, s),
        None => s.serialize_none(),
    }
}
