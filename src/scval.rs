use serde_json::{Map, Value};
use stellar_xdr::{ScMapEntry, ScVal};

use crate::error::{Error, Result};

pub fn readable(value: &ScVal) -> Result<Value> {
    Ok(match value {
        ScVal::Bool(b) => Value::Bool(*b),
        ScVal::Void => Value::Null,
        ScVal::U32(n) => n.to_string().into(),
        ScVal::I32(n) => n.to_string().into(),
        ScVal::U64(n) => n.to_string().into(),
        ScVal::I64(n) => n.to_string().into(),
        ScVal::Timepoint(t) => t.0.to_string().into(),
        ScVal::Duration(d) => d.0.to_string().into(),
        ScVal::U128(n) => n.to_string().into(),
        ScVal::I128(n) => n.to_string().into(),
        ScVal::U256(n) => n.to_string().into(),
        ScVal::I256(n) => n.to_string().into(),
        ScVal::Bytes(b) => format!("{}", b.0).into(),
        ScVal::String(s) => s.0.to_utf8_string_lossy().into(),
        ScVal::Symbol(s) => s.0.to_utf8_string_lossy().into(),
        ScVal::Address(a) => a.to_string().into(),
        ScVal::Vec(v) => Value::Array(
            v.iter()
                .flat_map(|v| v.iter())
                .map(readable)
                .collect::<Result<_>>()?,
        ),
        ScVal::Map(m) => readable_map(m.as_ref().map_or(&[], |m| &m.0))?,
        other => serde_json::to_value(other).map_err(Error::Serialize)?,
    })
}

fn readable_map(entries: &[ScMapEntry]) -> Result<Value> {
    let text_keys = entries
        .iter()
        .all(|e| matches!(e.key, ScVal::Symbol(_) | ScVal::String(_)));
    if text_keys {
        let mut object = Map::new();
        for entry in entries {
            let Value::String(key) = readable(&entry.key)? else {
                unreachable!()
            };
            object.insert(key, readable(&entry.val)?);
        }
        Ok(Value::Object(object))
    } else {
        Ok(Value::Array(
            entries
                .iter()
                .map(|e| Ok(Value::Array(vec![readable(&e.key)?, readable(&e.val)?])))
                .collect::<Result<_>>()?,
        ))
    }
}

pub fn to_readable_json(value: &ScVal) -> Result<String> {
    serde_json::to_string(&readable(value)?).map_err(Error::Serialize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;
    use stellar_xdr::{
        Int128Parts, ScAddress, ScBytes, ScError, ScMap, ScString, ScSymbol, ScVec, UInt256Parts,
    };

    fn sym(s: &str) -> ScVal {
        ScVal::Symbol(ScSymbol(s.try_into().unwrap()))
    }

    fn json(value: &ScVal) -> String {
        to_readable_json(value).unwrap()
    }

    fn map(entries: Vec<(ScVal, ScVal)>) -> ScVal {
        let entries: Vec<_> = entries
            .into_iter()
            .map(|(key, val)| ScMapEntry { key, val })
            .collect();
        ScVal::Map(Some(ScMap(entries.try_into().unwrap())))
    }

    #[test]
    fn scalars() {
        assert_eq!(json(&ScVal::Bool(true)), "true");
        assert_eq!(json(&ScVal::Void), "null");
        assert_eq!(json(&ScVal::U32(5)), r#""5""#);
        assert_eq!(json(&ScVal::I64(-7)), r#""-7""#);
        assert_eq!(json(&sym("transfer")), r#""transfer""#);
        assert_eq!(
            json(&ScVal::String(ScString("native".try_into().unwrap()))),
            r#""native""#
        );
        assert_eq!(
            json(&ScVal::Bytes(ScBytes(vec![0xab, 0x01].try_into().unwrap()))),
            r#""ab01""#
        );
    }

    #[test]
    fn big_numbers_are_exact_strings() {
        let i128_min = ScVal::I128(Int128Parts {
            hi: i64::MIN,
            lo: 0,
        });
        assert_eq!(json(&i128_min), format!(r#""{}""#, i128::MIN));
        let u256_max = ScVal::U256(UInt256Parts {
            hi_hi: u64::MAX,
            hi_lo: u64::MAX,
            lo_hi: u64::MAX,
            lo_lo: u64::MAX,
        });
        assert_eq!(
            json(&u256_max),
            r#""115792089237316195423570985008687907853269984665640564039457584007913129639935""#
        );
    }

    #[test]
    fn addresses_are_strkeys() {
        let account = "GC5RKBYCJELS3G7G5NIQE5PHFGCHAN2BEAVDN4VX77WDJMNQH2K2QM6P";
        let address = ScVal::Address(ScAddress::from_str(account).unwrap());
        assert_eq!(json(&address), format!(r#""{account}""#));
    }

    #[test]
    fn vecs_are_arrays() {
        let vec = ScVal::Vec(Some(ScVec(
            vec![sym("Balance"), ScVal::U32(1)].try_into().unwrap(),
        )));
        assert_eq!(json(&vec), r#"["Balance","1"]"#);
        assert_eq!(json(&ScVal::Vec(None)), "[]");
    }

    #[test]
    fn maps_with_text_keys_are_objects() {
        let m = map(vec![
            (sym("amount"), ScVal::U32(100)),
            (sym("to"), ScVal::Void),
        ]);
        assert_eq!(json(&m), r#"{"amount":"100","to":null}"#);
    }

    #[test]
    fn other_maps_are_pairs() {
        let m = map(vec![(ScVal::U32(1), sym("a")), (ScVal::U32(2), sym("b"))]);
        assert_eq!(json(&m), r#"[["1","a"],["2","b"]]"#);
    }

    #[test]
    fn rare_values_keep_their_type() {
        assert_eq!(
            json(&ScVal::Error(ScError::Contract(3))),
            r#"{"error":{"contract":3}}"#
        );
        assert_eq!(
            json(&ScVal::LedgerKeyContractInstance),
            r#""ledger_key_contract_instance""#
        );
    }
}
