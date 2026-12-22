//! The part of a URDF robot description that keep-out zones need (D102):
//! the joints, their frames, axes, kinds and limits, ordered as the chain
//! from the base link to the tool. std only.
//!
//! The reader refuses what it does not understand rather than skipping it,
//! because a skipped joint would make the arm the zone check sees differ
//! from the real one: xacro (expand it first), DOCTYPE and entities, CDATA,
//! `floating` and `planar` joints, `<mimic>`, and a tree whose movable
//! joints do not all lie on one chain.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Revolute,
    Continuous,
    Prismatic,
    Fixed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub name: String,
    pub kind: Kind,
    pub parent: String,
    pub child: String,
    pub xyz: [f64; 3],
    pub rpy: [f64; 3],
    pub axis: [f64; 3],
    /// `<limit lower upper>`; required for revolute and prismatic joints.
    pub limit: Option<(f64, f64)>,
}

struct Tag {
    name: String,
    attrs: Vec<(String, String)>,
    closing: bool,
    empty: bool,
}

impl Tag {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

fn unescape(v: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = v;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let end = tail.find(';').ok_or_else(|| format!("bad '&' in the attribute value {v:?}"))?;
        out.push(match &tail[..=end] {
            "&lt;" => '<',
            "&gt;" => '>',
            "&amp;" => '&',
            "&quot;" => '"',
            "&apos;" => '\'',
            other => return Err(format!("the reference {other} is not supported")),
        });
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Every tag of the document, comments and `<?...?>` skipped.
fn tags(text: &str) -> Result<Vec<Tag>, String> {
    for bad in ["<!DOCTYPE", "<!ENTITY", "<![CDATA["] {
        if text.contains(bad) {
            return Err(format!("the robot description uses {bad}, which this reader does not support"));
        }
    }
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(off) = text[i..].find('<') {
        i += off;
        if text[i..].starts_with("<!--") {
            let end = text[i..].find("-->").ok_or("a comment has no end (-->)")?;
            i += end + 3;
            continue;
        }
        if text[i..].starts_with("<?") {
            let end = text[i..].find("?>").ok_or("a <? ... ?> has no end")?;
            i += end + 2;
            continue;
        }
        // Find the closing '>' outside quotes.
        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < b.len() {
            match (quote, b[j]) {
                (None, b'"' | b'\'') => quote = Some(b[j]),
                (Some(q), c) if c == q => quote = None,
                (None, b'>') => break,
                _ => {}
            }
            j += 1;
        }
        if j >= b.len() {
            return Err("a tag has no closing '>'".into());
        }
        let inner = &text[i + 1..j];
        i = j + 1;
        let closing = inner.starts_with('/');
        let empty = inner.ends_with('/');
        let body = inner.trim_start_matches('/').trim_end_matches('/');
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let name = body[..name_end].to_string();
        if name.is_empty() {
            return Err("a tag has no name".into());
        }
        if name.starts_with("xacro:") {
            return Err("the robot description is xacro; expand it to plain URDF first (xacro robot.urdf.xacro > robot.urdf)".into());
        }
        let mut attrs = Vec::new();
        let mut rest = body[name_end..].trim_start();
        while !rest.is_empty() {
            let eq = rest.find('=').ok_or_else(|| format!("<{name}>: an attribute without '='"))?;
            let key = rest[..eq].trim().to_string();
            let after = rest[eq + 1..].trim_start();
            let q = after.chars().next().filter(|c| *c == '"' || *c == '\'').ok_or_else(|| format!("<{name}>: the value of {key} needs quotes"))?;
            let close = after[1..].find(q).ok_or_else(|| format!("<{name}>: the value of {key} has no closing quote"))?;
            if attrs.iter().any(|(k, _): &(String, String)| *k == key) {
                return Err(format!("<{name}>: the attribute {key} is given twice"));
            }
            attrs.push((key, unescape(&after[1..1 + close])?));
            rest = after[close + 2..].trim_start();
        }
        out.push(Tag { name, attrs, closing, empty });
    }
    Ok(out)
}

fn nums(s: &str, n: usize, what: &str) -> Result<Vec<f64>, String> {
    let v: Vec<f64> = s
        .split_whitespace()
        .map(|x| x.parse::<f64>().map_err(|_| format!("{what}: {x:?} is not a number")))
        .collect::<Result<_, _>>()?;
    if v.len() != n {
        return Err(format!("{what}: needs {n} numbers, found {:?}", s));
    }
    if v.iter().any(|x| !x.is_finite()) {
        return Err(format!("{what}: every number must be finite"));
    }
    Ok(v)
}

/// All joints of the robot, in document order.
pub fn joints(text: &str) -> Result<Vec<Joint>, String> {
    let tags = tags(text)?;
    let mut stack: Vec<String> = Vec::new();
    let mut out: Vec<Joint> = Vec::new();
    // The joint being read, when its parent element is <robot>.
    let mut cur: Option<(Joint, bool, bool)> = None; // (joint, has parent tag, has child tag)
    let mut cur_depth: usize = 0;
    // The <origin>, <axis> and <limit> elements of the joint being read.
    let mut seen: Vec<String> = Vec::new();
    let mut saw_robot = false;
    for t in &tags {
        if t.closing {
            let open = stack.pop().ok_or_else(|| format!("</{}> closes nothing", t.name))?;
            if open != t.name {
                return Err(format!("<{open}> is closed by </{}>", t.name));
            }
            if t.name == "joint" && stack.len() == cur_depth.saturating_sub(1) {
                if let Some((j, p, c)) = cur.take() {
                    if !p || !c {
                        return Err(format!("joint {}: needs <parent link> and <child link>", j.name));
                    }
                    out.push(j);
                }
            }
            continue;
        }
        let parent = stack.last().map(String::as_str);
        if t.name == "robot" && parent.is_none() {
            saw_robot = true;
        }
        if t.name == "joint" && parent == Some("robot") {
            let name = t.attr("name").ok_or("a <joint> has no name")?.to_string();
            let kind = match t.attr("type") {
                Some("revolute") => Kind::Revolute,
                Some("continuous") => Kind::Continuous,
                Some("prismatic") => Kind::Prismatic,
                Some("fixed") => Kind::Fixed,
                other => return Err(format!("joint {name}: the type {other:?} is not supported (revolute, continuous, prismatic and fixed are)")),
            };
            if t.empty {
                return Err(format!("joint {name}: needs <parent link> and <child link>"));
            }
            let j = Joint { name, kind, parent: String::new(), child: String::new(), xyz: [0.0; 3], rpy: [0.0; 3], axis: [1.0, 0.0, 0.0], limit: None };
            cur = Some((j, false, false));
            cur_depth = stack.len() + 1;
            seen.clear();
        } else if let Some((j, has_p, has_c)) = cur.as_mut().filter(|_| stack.len() == cur_depth && parent == Some("joint")) {
            let what = |x: &str| format!("joint {}: <{}> {x}", j.name, t.name);
            // A second <origin>, <axis> or <limit> is ambiguous: another
            // tool may read the first one, and then the arm HUN checks is
            // not the arm that moves.
            if ["origin", "axis", "limit"].contains(&t.name.as_str()) {
                if seen.contains(&t.name) {
                    return Err(what("is given twice"));
                }
                seen.push(t.name.clone());
            }
            match t.name.as_str() {
                "parent" | "child" => {
                    let link = t.attr("link").ok_or_else(|| what("needs link=\"...\""))?.to_string();
                    let (slot, seen) = if t.name == "parent" { (&mut j.parent, &mut *has_p) } else { (&mut j.child, &mut *has_c) };
                    if *seen {
                        return Err(what("is given twice"));
                    }
                    *slot = link;
                    *seen = true;
                }
                "origin" => {
                    if let Some(v) = t.attr("xyz") {
                        let v = nums(v, 3, &what("xyz"))?;
                        j.xyz = [v[0], v[1], v[2]];
                    }
                    if let Some(v) = t.attr("rpy") {
                        let v = nums(v, 3, &what("rpy"))?;
                        j.rpy = [v[0], v[1], v[2]];
                    }
                }
                "axis" => {
                    let v = nums(t.attr("xyz").ok_or_else(|| what("needs xyz"))?, 3, &what("xyz"))?;
                    j.axis = [v[0], v[1], v[2]];
                }
                "limit" => {
                    let get = |k: &str| -> Result<f64, String> {
                        match t.attr(k) {
                            None => Ok(0.0),
                            Some(v) => nums(v, 1, &what(k)).map(|v| v[0]),
                        }
                    };
                    j.limit = Some((get("lower")?, get("upper")?));
                }
                "mimic" => return Err(format!("joint {}: <mimic> is not supported: the joint's value would come from another joint", j.name)),
                _ => {}
            }
        }
        if !t.empty {
            stack.push(t.name.clone());
        }
    }
    if let Some(open) = stack.last() {
        return Err(format!("<{open}> is never closed"));
    }
    if !saw_robot {
        return Err("no <robot> element".into());
    }
    if out.is_empty() {
        return Err("the robot has no joints".into());
    }
    let mut names: Vec<&str> = Vec::new();
    for j in &out {
        if names.contains(&j.name.as_str()) {
            return Err(format!("joint {} is declared twice", j.name));
        }
        names.push(&j.name);
        if matches!(j.kind, Kind::Revolute | Kind::Prismatic) {
            match j.limit {
                None => return Err(format!("joint {}: a {} joint needs <limit lower upper>", j.name, if j.kind == Kind::Revolute { "revolute" } else { "prismatic" })),
                Some((lo, hi)) if lo > hi => return Err(format!("joint {}: limit lower {lo} is above upper {hi}", j.name)),
                _ => {}
            }
        }
        if j.kind != Kind::Fixed && j.axis.iter().all(|x| *x == 0.0) {
            return Err(format!("joint {}: the axis is zero", j.name));
        }
    }
    Ok(out)
}

/// The joints from the root link to `tip` (or, without a tip, the whole
/// tree, which must then be one chain), in order from the root.
pub fn chain(all: &[Joint], tip: Option<&str>) -> Result<Vec<Joint>, String> {
    let mut by_child: HashMap<&str, &Joint> = HashMap::new();
    for j in all {
        if by_child.insert(&j.child, j).is_some() {
            return Err(format!("link {} has two parent joints", j.child));
        }
    }
    let roots: Vec<&str> = all.iter().map(|j| j.parent.as_str()).filter(|p| !by_child.contains_key(p)).collect();
    let Some(&root) = roots.first() else { return Err("the joints form a loop: every link has a parent".into()) };
    if roots.iter().any(|r| *r != root) {
        return Err(format!("the robot has more than one root link ({})", {
            let mut r = roots.clone();
            r.sort();
            r.dedup();
            r.join(", ")
        }));
    }
    let tip = match tip {
        Some(t) => t.to_string(),
        None => {
            let mut leaves: Vec<&str> = all.iter().map(|j| j.child.as_str()).filter(|c| !all.iter().any(|j| j.parent == *c)).collect();
            leaves.sort();
            if leaves.len() != 1 {
                return Err(format!("the robot branches (it ends in the links {}); name the tool link with tip = \"...\" in [workspace]", leaves.join(", ")));
            }
            leaves[0].to_string()
        }
    };
    let mut path: Vec<Joint> = Vec::new();
    let mut link = tip.as_str();
    while let Some(j) = by_child.get(link) {
        if path.len() > all.len() {
            return Err("the joints form a loop".into());
        }
        path.push((*j).clone());
        link = &j.parent;
    }
    if path.is_empty() {
        return Err(format!("no joint leads to the link {tip:?}"));
    }
    path.reverse();
    for j in all {
        if j.kind != Kind::Fixed && !path.iter().any(|p| p.name == j.name) {
            return Err(format!("joint {} moves but is not on the chain from {root} to {tip}; HUN could not tell where it puts the arm", j.name));
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARM: &str = r#"<?xml version="1.0"?>
<!-- a comment with <joint name="ghost" type="revolute"> inside -->
<robot name="r">
  <link name="base"/><link name="a"/><link name="b"/><link name="tool"/>
  <joint name="j1" type="revolute"><parent link="base"/><child link="a"/>
    <origin xyz="0 0 0.3" rpy="0 0 0"/><axis xyz="0 0 1"/><limit lower="-3.0" upper="3.0" effort="1" velocity="1"/></joint>
  <joint name="j2" type='prismatic'><parent link="a"/><child link="b"/>
    <origin xyz="0.1 0 0"/><axis xyz="1 0 0"/><limit lower="0" upper="0.2"/></joint>
  <joint name="t" type="fixed"><parent link="b"/><child link="tool"/><origin xyz="0 0 0.1"/></joint>
  <transmission name="tr"><joint name="j1"><hardwareInterface>x</hardwareInterface></joint></transmission>
</robot>"#;

    #[test]
    fn reads_a_chain_and_skips_comments_and_transmissions() {
        let js = joints(ARM).unwrap();
        let names: Vec<&str> = js.iter().map(|j| j.name.as_str()).collect();
        assert_eq!(names, ["j1", "j2", "t"]);
        assert_eq!(js[0].xyz, [0.0, 0.0, 0.3]);
        assert_eq!(js[1].kind, Kind::Prismatic);
        assert_eq!(js[1].limit, Some((0.0, 0.2)));
        assert_eq!(js[2].axis, [1.0, 0.0, 0.0]);
        let c = chain(&js, None).unwrap();
        assert_eq!(c.len(), 3);
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        let cases = [
            (ARM.replace("type='prismatic'", "type='floating'"), "floating"),
            (ARM.replace("<limit lower=\"0\" upper=\"0.2\"/>", "<mimic joint=\"j1\"/>"), "mimic"),
            (ARM.replace("<limit lower=\"-3.0\" upper=\"3.0\" effort=\"1\" velocity=\"1\"/>", ""), "limit"),
            (ARM.replace("0 0 0.3", "0 0 nan"), "finite"),
            (ARM.replace("0 0 0.3", "0 0"), "3 numbers"),
            (ARM.replace("<robot name=\"r\">", "<!DOCTYPE x><robot name=\"r\">"), "DOCTYPE"),
            (ARM.replace("<link name=\"base\"/>", "<xacro:include filename=\"x\"/><link name=\"base\"/>"), "xacro"),
            (ARM.replace("</robot>", ""), "never closed"),
            (ARM.replace("name=\"t\"", "name=\"j1\""), "twice"),
            (ARM.replace("<axis xyz=\"0 0 1\"/>", "<axis xyz=\"0 0 0\"/>"), "axis"),
            (ARM.replace("<axis xyz=\"0 0 1\"/>", "<axis xyz=\"0 0 1\"/><origin xyz=\"0 0 0.4\"/>"), "given twice"),
        ];
        for (text, want) in cases {
            let e = joints(&text).err().unwrap_or_else(|| panic!("must refuse ({want})"));
            assert!(e.contains(want), "want {want:?} in {e}");
        }
    }

    #[test]
    fn branches_need_a_tip_and_moving_side_branches_are_refused() {
        let fixed_branch = ARM.replace("</robot>", "<link name=\"cam\"/><joint name=\"c\" type=\"fixed\"><parent link=\"a\"/><child link=\"cam\"/></joint></robot>");
        let js = joints(&fixed_branch).unwrap();
        assert!(chain(&js, None).unwrap_err().contains("tip"));
        let c = chain(&js, Some("tool")).unwrap();
        assert_eq!(c.iter().map(|j| j.name.as_str()).collect::<Vec<_>>(), ["j1", "j2", "t"]);

        let moving_branch = fixed_branch.replace("name=\"c\" type=\"fixed\"", "name=\"c\" type=\"continuous\"");
        let js = joints(&moving_branch).unwrap();
        assert!(chain(&js, Some("tool")).unwrap_err().contains("joint c moves"));
    }
}
