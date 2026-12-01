//! **One operation's help, and nothing else** (#444, a wish from the style study).
//!
//! `blueprint/operation_list` answers with every operation and every schema, which is tens of kilobytes. An agent that wants
//! to know what `data_set` takes had to scan all of it. `{"operation": "data_set"}` answers with [`help`] for that one
//! operation: each parameter and one example call, which for most operations is a few hundred bytes.
//!
//! # Where the words come from
//!
//! **The registry's own schema, and nothing written beside it.** A parameter's description, its type and its limits are the
//! schema's, word for word, so the help cannot say something the list does not. The example is **built from the schema's required
//! parameters** (a default, the first value of an enum, a placeholder in angle brackets for a name or a path): it shows the shape
//! the operation reads, in the form `blueprint_apply_operation` takes it, and its placeholders are the agent's to fill.

use serde_json::{Map, Value, json};

use crate::ops::{self, Operation};

/// **How deep an example descends** into nested objects and arrays before it stops with a placeholder.
const SAMPLE_DEPTH: usize = 4;

/// **The edit distance up to which an unknown name has a closest operation**: a typo or two, not another word.
const CLOSE: usize = 2;

/// **How many closest operations a refusal names.**
const CLOSEST_SHOWN: usize = 3;

/// **How many characters an operation's one-line summary may use** (NS-10, #722), past which it is cut at a
/// word and ends with [`CUT`]. The number is the issue's, and the same one the MCP tool description states.
pub const SUMMARY_CHARS: usize = 120;

/// **The mark a summary carries when it was cut**: one character, so a reader can tell a whole sentence from a
/// shortened one.
const CUT: char = '…';

/// **One sentence of what an operation does** (NS-10, #722): the first sentence of the schema's top-level
/// `description`, cut at a word to at most [`SUMMARY_CHARS`] characters with [`CUT`].
///
/// **The schema's own words, and the only source.** A description is where an operation says what it is, so the
/// index cannot narrate the operation differently from its help. **An operation with no description is an
/// error, never an empty summary**: a row that said nothing would read as "this operation does nothing", which
/// is worse than the whole list it replaced. The director's decision of 2026-11-30 is that no fallback narrates
/// it — every operation carries a description, or the index refuses and names the one that does not.
pub fn summary(op: &dyn Operation) -> Result<String, String> {
    let schema = op.schema();
    let Some(description) = schema.get("description").and_then(Value::as_str) else {
        return Err(format!(
            "`{}` has no top-level `description` in its schema, so the operation index has no sentence to \
             say what it does. Every operation's `schema()` carries one, as `placement_add`'s does.",
            op.name()
        ));
    };
    Ok(summarized(description))
}

/// **One compact row of the operation index** (NS-10, #722; #725 review, item 5): the name, one sentence of
/// what it does and how it is undone, and **no parameters**, which is the whole point of an index. `Err` when the
/// operation has no `description` to summarise, which [`summary`] states and which every registered operation
/// passes; a caller decides whether to carry the error or stop — the editor's `blueprint/operation_list` stops,
/// and a note's brief stops too, because a row that quietly vanished is an operation an agent was never told
/// about.
pub fn row(op: &dyn Operation) -> Result<Value, String> {
    Ok(json!({
        "operation": op.name(),
        "summary": summary(op)?,
        "undo": match op.undo() {
            crate::ops::Undo::None => "none",
            crate::ops::Undo::Inverse => "inverse",
            crate::ops::Undo::Snapshot => "snapshot",
        },
    }))
}

/// **The first sentence of `description`, at most [`SUMMARY_CHARS`] characters.** Public so the rule can be
/// read and tested without a schema around it.
pub fn summarized(description: &str) -> String {
    let whole = first_sentence(description);
    if whole.chars().count() <= SUMMARY_CHARS {
        return whole;
    }
    // **Cut at a word, not in one**: the last space that fits, so the summary ends where a word does and the
    // `…` takes the place of the rest of that sentence rather than of a letter.
    let budget = SUMMARY_CHARS.saturating_sub(1);
    let kept: String = whole.chars().take(budget).collect();
    let at_word = kept.rsplit_once(char::is_whitespace).map_or(kept.as_str(), |(head, _)| head).trim_end();
    format!("{at_word}{CUT}")
}

/// **The first sentence of a text, on one line.** The sentence ends at its first `.`, `!` or `?` that is followed
/// by a space or the end — so a decimal point (`0.5 m`), an ellipsis or an abbreviation mid-word is not the end.
/// Newlines and runs of whitespace fold to one space.
fn first_sentence(text: &str) -> String {
    let folded: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut end = folded.len();
    let bytes = folded.as_bytes();
    for (i, c) in folded.char_indices() {
        if matches!(c, '.' | '!' | '?') {
            let after = bytes.get(i + c.len_utf8()).copied();
            if after.is_none() || after == Some(b' ') {
                // A decimal point sits between two digits and does not end a sentence.
                let before = folded[..i].chars().next_back();
                if c == '.' && before.is_some_and(|b| b.is_ascii_digit()) && after.is_some_and(|a| a.is_ascii_digit()) {
                    continue;
                }
                end = i + c.len_utf8();
                break;
            }
        }
    }
    folded[..end].trim().to_owned()
}

/// **The help for one operation**: its name, how it is undone, each parameter (name, whether it is required, its description and
/// the rest of its schema) and one example call.
pub fn help(op: &dyn Operation) -> Value {
    let schema = op.schema();
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut parameters = Vec::new();
    let mut example = Map::new();
    if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
        for (name, property) in properties {
            let mut row = Map::new();
            row.insert("name".to_owned(), json!(name));
            row.insert("required".to_owned(), json!(required.contains(&name.as_str())));
            let mut rest = property.as_object().cloned().unwrap_or_default();
            if let Some(description) = rest.remove("description") {
                row.insert("description".to_owned(), description);
            }
            if !rest.is_empty() {
                row.insert("schema".to_owned(), Value::Object(rest));
            }
            parameters.push(Value::Object(row));
            if required.contains(&name.as_str()) {
                example.insert(name.clone(), sample(name, property, SAMPLE_DEPTH));
            }
        }
    }
    let mut out = Map::new();
    out.insert("operation".to_owned(), json!(op.name()));
    out.insert(
        "undo".to_owned(),
        json!(match op.undo() {
            ops::Undo::None => "none",
            ops::Undo::Inverse => "inverse",
            ops::Undo::Snapshot => "snapshot",
        }),
    );
    if let Some(description) = schema.get("description") {
        out.insert("description".to_owned(), description.clone());
    }
    out.insert("parameters".to_owned(), Value::Array(parameters));
    out.insert("example".to_owned(), json!({"operation": op.name(), "parameters": Value::Object(example)}));
    Value::Object(out)
}

/// **The refusal for a name that is not an operation**, naming the closest ones (a typo or two away) and the search.
pub fn unknown(name: &str) -> String {
    let mut near: Vec<(usize, &'static str)> = ops::registry()
        .iter()
        .map(|op| op.name())
        .map(|candidate| (distance(name, candidate), candidate))
        .filter(|(d, _)| *d <= CLOSE)
        .collect();
    near.sort();
    let closest = if near.is_empty() {
        String::new()
    } else {
        let named: Vec<String> = near.iter().take(CLOSEST_SHOWN).map(|(_, n)| format!("`{n}`")).collect();
        format!("; the closest is {}", named.join(", "))
    };
    format!("`{name}` is not an operation this editor knows{closest}. Ask with `query` to search the operations by words.")
}

/// **A value of the shape a schema describes**, for an example. A default, a constant or the first value of an enum when the schema
/// gives one; otherwise by type, with `<name>` standing for a string the caller must choose.
fn sample(name: &str, schema: &Value, depth: usize) -> Value {
    if let Some(constant) = schema.get("const") {
        return constant.clone();
    }
    if let Some(default) = schema.get("default").filter(|d| !d.is_null()) {
        return default.clone();
    }
    if let Some(first) = schema.get("enum").and_then(Value::as_array).and_then(|values| values.iter().find(|v| !v.is_null())) {
        return first.clone();
    }
    if let Some(first) = ["oneOf", "anyOf"].iter().find_map(|key| schema.get(key).and_then(Value::as_array).and_then(|alternatives| alternatives.first())) {
        return sample(name, first, depth);
    }
    let kind = match schema.get("type") {
        Some(Value::String(kind)) => Some(kind.as_str()),
        Some(Value::Array(kinds)) => kinds.iter().filter_map(Value::as_str).find(|k| *k != "null"),
        _ => None,
    };
    match kind {
        Some("integer" | "number") => {
            let low = schema.get("minimum").and_then(Value::as_i64).unwrap_or(1);
            json!(schema.get("maximum").and_then(Value::as_i64).map_or(low, |high| low.min(high)))
        }
        Some("boolean") => json!(false),
        Some("array") if depth > 0 => {
            let wanted = schema.get("minItems").and_then(Value::as_u64).map_or(1, |n| n.min(4)) as usize;
            let items = schema.get("items").cloned().unwrap_or_else(|| json!({}));
            Value::Array((0..wanted).map(|_| sample(name, &items, depth - 1)).collect())
        }
        Some("array") => json!([]),
        Some("object") if depth > 0 => {
            let required: Vec<&str> = schema
                .get("required")
                .and_then(Value::as_array)
                .map(|names| names.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let mut fields = Map::new();
            if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
                for (field, property) in properties.iter().filter(|(field, _)| required.contains(&field.as_str())) {
                    fields.insert(field.clone(), sample(field, property, depth - 1));
                }
            }
            Value::Object(fields)
        }
        Some("object") => json!({}),
        _ => json!(format!("<{name}>")),
    }
}

/// **The edit distance between two names** (insert, delete or replace one character), which is what a typo is.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (row[j + 1] + 1).min(row[j] + 1).min(diagonal + usize::from(ca != cb));
            diagonal = above;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typo_is_one_or_two_edits_from_its_operation() {
        assert_eq!(distance("dta_set", "data_set"), 1);
        assert_eq!(distance("data_set", "data_set"), 0);
        assert_eq!(distance("", "ab"), 2);
        assert!(distance("placement", "data_set") > CLOSE);
    }

    #[test]
    fn an_example_is_built_from_the_required_parameters_only() {
        let schema = json!({
            "type": "object",
            "required": ["id", "at", "mode", "count", "on"],
            "properties": {
                "id": {"type": "string"},
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                "mode": {"type": "string", "enum": ["a", "b"]},
                "count": {"type": "integer", "minimum": 3},
                "on": {"type": "boolean", "default": true},
                "other": {"type": "string"}
            }
        });
        let required = ["id", "at", "mode", "count", "on"];
        let built: Map<String, Value> = schema["properties"]
            .as_object()
            .map(|p| p.iter().filter(|(k, _)| required.contains(&k.as_str())).map(|(k, v)| (k.clone(), sample(k, v, SAMPLE_DEPTH))).collect())
            .unwrap_or_default();
        assert_eq!(Value::Object(built), json!({"id": "<id>", "at": [1, 1], "mode": "a", "count": 3, "on": true}));
    }

    /// **The first sentence, and only it**: a second sentence is left off, a decimal point is not the end, and a
    /// line break folds to one space.
    #[test]
    fn a_summary_is_the_first_sentence_on_one_line() {
        assert_eq!(super::summarized("Place one piece. A footprint that overlaps is refused."), "Place one piece.");
        assert_eq!(super::summarized("Lower the ground by 0.5 m at a point."), "Lower the ground by 0.5 m at a point.");
        assert_eq!(super::summarized("One line\nthat wraps.\nSecond."), "One line that wraps.");
        assert_eq!(super::summarized("No sentence end at all"), "No sentence end at all");
    }

    /// **A long first sentence is cut at a word, to the cap, with `…`**: never in the middle of a word, never over
    /// the character budget, and a sentence already short is left whole.
    #[test]
    fn a_long_summary_is_cut_at_a_word_to_the_cap() {
        let long = "This operation does a great many things across the whole project and its files and its \
                    maps and everything else besides, so it must be shortened.";
        let cut = super::summarized(long);
        assert!(cut.chars().count() <= super::SUMMARY_CHARS, "{} chars: {cut}", cut.chars().count());
        assert!(cut.ends_with('…'), "a cut sentence says so: {cut}");
        assert!(cut.chars().count() >= super::SUMMARY_CHARS - 15, "the cut fills most of the budget: {cut}");
        let kept = cut.trim_end_matches('…').trim_end();
        // **Cut at a word**: every word the summary keeps is a whole word of the sentence, and the next word of the
        // sentence is not half-kept.
        let folded: String = long.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(folded.starts_with(kept), "{kept:?} is not the start of the sentence");
        let next = folded[kept.len()..].chars().next();
        assert!(next == Some(' '), "the cut ends mid-word at {next:?}: {cut}");
    }

    /// **Every operation the build registers says what it does** (NS-10, #722): a top-level `description` on its
    /// schema, so the index has a sentence for every row and `summary` never has to refuse.
    ///
    /// **Walks the compiled registry, not the source**, so an operation behind a feature this build turns on is
    /// covered — `crowd_preview` (bevy_orca + bevy_stigmergy) slipped past a source scan that never compiled it,
    /// and only this caught it. A new operation with no sentence fails here, naming itself.
    #[test]
    fn every_registered_operation_says_what_it_does() {
        let missing: Vec<String> = crate::ops::registry()
            .iter()
            .filter(|op| super::summary(op.as_ref()).is_err())
            .map(|op| op.name().to_owned())
            .collect();
        assert!(
            missing.is_empty(),
            "these operations carry no top-level `description`, so the operation index cannot say what they do: {missing:?}"
        );
    }
}
