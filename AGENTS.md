# Working on rmpv

## Checks

`make lint` runs [full-lint](https://github.com/PhillipChaffee/full-lint)'s
gates at the commit CI pins, and `make ci` runs everything CI does. The lint
rules are not loosened to make code pass: a lint that a piece of code cannot
meet is named there, in an `#[expect(lint, reason = "...")]`.

## Comment and doc-comment rules

A comment never tells what the code used to do, and it gives a reason, a
measurement or a contract, never what the code already says. Four rules are
this repository's own:

- Cite the issue, don't narrate it. A `#NNN` reference is a tag on a sentence
  that still works without it.
- Doc comments carry what the signature cannot: the C function an item stands
  for, what the C does where the port differs, defaults, and `# Errors` and
  `# Panics` sections where they apply.
- A flagged identifier is config, not a rewrite: when `clippy::doc_markdown`
  fires on a real name of the project, add it to `doc-valid-idents` in a
  `clippy.toml` (full-lint's, with the name added) rather than rewording the
  prose.
- No document shows a number that no run produced: a count, a time or a
  coverage figure comes from the command the text names.
