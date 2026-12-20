//! D85: one strict reading of host inputs for the C ABI and the CLI.
//!
//! Before D85 the C ABI dropped an entry it could not read, dropped a
//! whole string with one invalid UTF-8 byte, kept the last of two entries
//! with one key and said nothing of a name that matched no joint or
//! sensor; the CLI kept the last duplicate and said nothing of unknown
//! names. Each of these turned a host mistake, or an AI value outside the
//! limits, into a run that looked normal. Now an entry that cannot be
//! read, or a name given twice, is an error that names the entry, and no
//! round runs; a name the program does not declare is reported (the
//! `unknown_inputs` list on the C ABI, a warning on the CLI), as the
//! typed API and the ROS 2 bridge already report it.
//!
//! What a value may be is unchanged: on the C ABI any spelling that
//! Rust's `f64` parser reads (so every non-finite spelling reaches guard
//! as an AI proposal, A-27, and is Missing as a sensor reading, D76); on
//! the CLI the bare-number rule of B72.

/// One `name=value` list: empty entries (`a=1,,b=2`, or an empty string)
/// are no input. Every other entry must be `name=<number>` with a
/// non-empty name, and a name may appear once.
pub fn parse_kv_strict(s: &str) -> Result<Vec<(String, f64)>, String> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((k, v)) = part.split_once('=') else {
            return Err(format!("malformed entry '{part}' (expected name=value)"));
        };
        let k = k.trim();
        if k.is_empty() {
            return Err(format!("malformed entry '{part}' (empty name)"));
        }
        let v = v.trim();
        let x: f64 = v.parse().map_err(|_| format!("bad number in '{part}' (expected a bare number such as 0.5, -1e-3 or nan)"))?;
        if out.iter().any(|(m, _)| m == k) {
            return Err(format!("'{k}' given twice"));
        }
        out.push((k.to_string(), x));
    }
    Ok(out)
}

/// A C string that may be NULL: NULL is no input, invalid UTF-8 is an
/// error (before D85 it was silently no input).
pub fn kv_text(bytes: Option<&std::ffi::CStr>, what: &str) -> Result<Option<String>, String> {
    match bytes {
        None => Ok(None),
        Some(c) => c.to_str().map(|s| Some(s.to_string())).map_err(|_| format!("{what} is not valid UTF-8")),
    }
}

/// Which names an input list may use.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum InputKind {
    /// AI proposals and seeds: joint names.
    Joints,
    /// Sensor readings: sensor names, plus the legacy `ai:<joint>` key
    /// (D17), which is a proposal for that joint.
    Sensors,
}

/// Whether `kind` allows the name `k`.
pub fn name_known(k: &str, kind: InputKind, joints: &[String], sensors: &[String]) -> bool {
    match kind {
        InputKind::Joints => joints.iter().any(|j| j == k),
        InputKind::Sensors => sensors.iter().any(|s| s == k) || k.strip_prefix("ai:").is_some_and(|j| joints.iter().any(|x| x == j)),
    }
}

/// The names in `keys` that `kind` does not allow, sorted, each with the
/// prefix of the typed API's `StepReport::unknown_inputs`: `proposal:`
/// for an AI or seed name (and an `ai:<joint>` sensor key), `sensor:` for
/// a sensor name. A step reports them and runs; the program cannot read
/// a name it does not declare.
pub fn unknown_names<'a>(
    keys: impl IntoIterator<Item = &'a str>,
    kind: InputKind,
    joints: &[String],
    sensors: &[String],
) -> Vec<String> {
    let mut out: Vec<String> = keys
        .into_iter()
        .filter(|k| !name_known(k, kind, joints, sensors))
        .map(|k| match (kind, k.strip_prefix("ai:")) {
            (InputKind::Joints, _) => format!("proposal:{k}"),
            (InputKind::Sensors, Some(j)) => format!("proposal:{j}"),
            (InputKind::Sensors, None) => format!("sensor:{k}"),
        })
        .collect();
    out.sort();
    out
}

/// The first name in `keys` (sorted) that `kind` does not allow, as an
/// error. Used where no reply can carry a report: opening a session.
pub fn check_names<'a>(
    keys: impl IntoIterator<Item = &'a str>,
    kind: InputKind,
    joints: &[String],
    sensors: &[String],
) -> Result<(), String> {
    let mut keys: Vec<&str> = keys.into_iter().collect();
    keys.sort();
    for k in keys {
        if !name_known(k, kind, joints, sensors) {
            let what = match kind {
                InputKind::Joints => "joint",
                InputKind::Sensors => "sensor",
            };
            return Err(format!("unknown name '{k}': the program declares no {what} with that name"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_kv_reads_valid_lists_and_refuses_the_rest() {
        assert_eq!(parse_kv_strict("").unwrap(), vec![]);
        assert_eq!(parse_kv_strict(" a = 0.5 ,, b=-1e-3").unwrap(), vec![("a".into(), 0.5), ("b".into(), -1e-3)]);
        assert!(parse_kv_strict("a=NaN").unwrap()[0].1.is_nan());
        for bad in ["a", "=1", "a=", "a=1rad", "a=0x10", "a=1;b=2", "a=1,a=2"] {
            assert!(parse_kv_strict(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn names_are_checked_against_the_declared_lists() {
        let j = vec!["a".to_string()];
        let s = vec!["f".to_string()];
        assert!(check_names(["a"], InputKind::Joints, &j, &s).is_ok());
        assert!(check_names(["f"], InputKind::Joints, &j, &s).is_err());
        assert!(check_names(["f", "ai:a"], InputKind::Sensors, &j, &s).is_ok());
        assert!(check_names(["ai:b"], InputKind::Sensors, &j, &s).is_err());
        assert!(check_names(["a"], InputKind::Sensors, &j, &s).is_err());
    }

    #[test]
    fn unknown_names_are_listed_with_the_typed_api_prefixes() {
        let j = vec!["a".to_string()];
        let s = vec!["f".to_string()];
        assert_eq!(unknown_names(["a", "zz", "f"], InputKind::Joints, &j, &s), vec!["proposal:f", "proposal:zz"]);
        assert_eq!(unknown_names(["f", "ai:a", "ai:b", "g"], InputKind::Sensors, &j, &s), vec!["proposal:b", "sensor:g"]);
        assert!(unknown_names(["a"], InputKind::Joints, &j, &s).is_empty());
    }
}
