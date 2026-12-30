//! Test support: checks a generated script against the operations its
//! harness reads, field by field.

#![expect(
    clippy::panic,
    reason = "a test that meets a surprise should fail there"
)]

use std::collections::BTreeSet;

/// Whether `word` is one field of the kind `kind`: `i` an integer, `b` 0 or
/// 1, `x` a double as 16 hex digits, `f` a float as 8, `w` any word.
fn field(kind: char, word: &str) -> bool {
    match kind {
        'i' => word.parse::<i64>().is_ok(),
        'b' => word == "0" || word == "1",
        'x' => word.len() == 16 && u64::from_str_radix(word, 16).is_ok(),
        'f' => word.len() == 8 && u32::from_str_radix(word, 16).is_ok(),
        _ => !word.is_empty(),
    }
}

/// Checks the words of one line against `spec`: field kinds separated by
/// spaces, where `#` and kinds after it are a count and then that many
/// groups of those kinds.
fn fields<'a>(spec: &str, words: &mut impl Iterator<Item = &'a str>) -> Result<(), String> {
    for token in spec.split_whitespace() {
        if let Some(group) = token.strip_prefix('#') {
            let count: usize = words
                .next()
                .and_then(|word| word.parse().ok())
                .ok_or("missing count")?;
            for _ in 0..count {
                group.chars().try_for_each(|kind| next_field(kind, words))?;
            }
        } else {
            next_field(token.chars().next().unwrap_or('w'), words)?;
        }
    }
    words
        .next()
        .map_or(Ok(()), |extra| Err(format!("extra field `{extra}`")))
}

/// Checks that the next word is a field of `kind`.
fn next_field<'a>(kind: char, words: &mut impl Iterator<Item = &'a str>) -> Result<(), String> {
    let word = words.next().ok_or("missing field")?;
    if field(kind, word) {
        Ok(())
    } else {
        Err(format!("`{word}` is not a `{kind}` field"))
    }
}

/// Checks every line of `script` against `grammar`, pairs of an operation
/// name and its field spec. Returns the operations the script uses.
pub(crate) fn check<'a>(script: &str, grammar: &[(&'a str, &str)]) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    for (row, line) in script.lines().enumerate() {
        let mut words = line.split(' ');
        let name = words.next().unwrap_or_default();
        let Some((op, spec)) = grammar.iter().find(|(op, _)| *op == name) else {
            panic!("line {row}: unknown operation in `{line}`");
        };
        if let Err(problem) = fields(spec, &mut words) {
            panic!("line {row}: {problem} in `{line}`");
        }
        seen.insert(*op);
    }
    seen
}

/// The operation names of `grammar`.
pub(crate) fn names<'a>(grammar: &[(&'a str, &str)]) -> BTreeSet<&'a str> {
    grammar.iter().map(|(op, _)| *op).collect()
}

#[test]
fn fields_are_checked_by_kind_and_count() {
    let grammar = [("a", "i b x f w"), ("c", "#ix"), ("e", "")];
    let seen = check(
        "a -3 1 3ff0000000000000 3f800000 /x\nc 2 1 0000000000000000 -1 ffffffffffffffff\ne\n",
        &grammar,
    );
    assert_eq!(seen, names(&grammar));
    for bad in ["a 1 2 3ff0000000000000 3f800000 w", "c 1 1", "e x", "a 1"] {
        let mut words = bad.split(' ').skip(1);
        let spec = grammar
            .iter()
            .find(|(op, _)| bad.starts_with(op))
            .map_or("", |(_, spec)| spec);
        assert!(fields(spec, &mut words).is_err(), "{bad}");
    }
}

#[test]
#[should_panic(expected = "unknown operation")]
fn an_unknown_operation_fails_the_check() {
    check("z 1\n", &[("a", "i")]);
}
