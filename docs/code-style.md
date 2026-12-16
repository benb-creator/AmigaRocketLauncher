# Code style

The user reviews code in the style of the Parula mail app. These rules come from those reviews, adapted to Rust.

## Design

- Types express semantic concepts (a game, a disk image, a source). Behavior lives in the type it belongs to: a helper that computes from an object is a method of that object; a static helper that always gets the same instance's fields becomes a method.
- No free functions for domain logic. Free functions only for generic utilities.
- No global mutable state.
- Logic is observable: objects notify property changes, collections notify additions and removals. The UI observes the logic; the logic never knows the UI.
- Specific failure cases are specific error types (variants), checked by the caller, not flags passed through layers.
- Inheritance-like "more specific type" relations: a trait with a default implementation and specific implementors, created by a factory, not a type flag with `match` everywhere.
- Don't share code between unrelated protocols or sources just because it looks similar. Each online source has its own client; share only generic utilities (HTTP, rate limiting, caching).
- Caches and indexes update step by step when the underlying collection changes; never throw the whole cache away.
- Reuse existing code instead of adding a parallel copy. A little new code is fine; duplicated code is not.

## Code

- Few variables, direct code. No two variables that mean nearly the same thing. Compute a value once and reuse it.
- No small functions with only one caller, unless they are long or are an overridden method. Write such code inline.
- Functions return a usable value, not an `Option` that every caller has to fix with a default.
- Cheap checks first. Normal case first, edge cases at the end (also in conditions and `if`/`else`).
- Avoid regular expressions where simple string functions do.
- Constants used by one function go inside that function.
- In loops, read properties or call argument-less methods once before the loop.
- Name functions by what they do: `set_x()` replaces, `add_x()` appends. No vague verbs like "put" or "handle".
- Short names without type suffixes; our own terms in code, the external term only where talking to that system.
- Don't rename existing things without need.
- Sanitize all input from servers and files (parse into typed values with fallbacks), never trust it.

## Comments

- Comments carry reasoning the code can't say (a wire format, an external quirk, why not the obvious way). No comments that restate the code.
- One line wherever one line is enough.
- Doc comments say what something is, briefly.
- Don't add a comment with every change.

## UI text

- Never all caps in UI text (abbreviations like "AGA" or "ROM" stay as they are).
- Never "Click here". Say what is, not what to click.

## Tests

- Test what must hold (contains, is some), not exact strings, unless the exact string is the point.
- No tests for display details.
- Unit tests are fast and need no network: use recorded fixtures for online sources and generated files for disk images and archives.
