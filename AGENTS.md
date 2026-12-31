# Documentation

Keep the README feature guide complete for the current public API. Every
shipped user-facing feature belongs in the guide, including features completed
from `TODO.md`. When adding, changing, or removing a feature, update the
crate-level rustdoc in `src/lib.rs` and the affected API reference. Explain
what the feature does, when it is useful in a game, and how to use it with a
representative example. Use runnable Rust examples where practical. Track
planned features in `TODO.md`.

The crate-level rustdoc is the source for the generated README section.
Regenerate it with `cargo rdme --intralinks-strip-links` and use
`cargo rdme --check --intralinks-strip-links` to verify it. Run doctests and
check rustdoc links before completing documentation changes.
