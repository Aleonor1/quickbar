---
id: QB-3
title: Calculator
status: Done
effort: SMALL
epic: EPIC-1
depends_on: [QB-1]
shared_files: [src-tauri/src/providers.rs, crates/quickbar-core/src/lib.rs, CHANGELOG.md]
track: fast
models: {implementer: standard, qa: none, ui: none, review: standard}
---

# QB-3 Calculator

Design: `docs/design/EPIC-1-quickbar-v1.md` (J3).

## Summary

Typing an arithmetic expression shows its value as the first result; Enter copies the value.

## User Story

As a user, I type "12*7+3" and see "= 87" immediately, and Enter puts 87 on my clipboard.

## Scope

**In:**
- Core module `calc`: `evaluate(&str) -> Result<f64, CalcError>`, a recursive descent parser: numbers (`.` or `,` as the decimal separator; a space is not a thousands separator), `+ - * / ^ %` (`%` is modulo; `50%` alone or `x%` at the end of a term means x/100), unary minus, parentheses, functions `sqrt abs round floor ceil ln log sin cos tan` (radians), constants `pi`, `e`; an optional leading `=`.
- `looks_like_math(&str) -> bool`: true when the text has a digit or a constant or function name and at least one operator or function call, or starts with `=`; a bare number is not math.
- `format(f64) -> String`: up to 12 significant digits, no trailing zeros, no exponent between 1e-6 and 1e15, `-0` shown as `0`.
- `CalcProvider`: when `looks_like_math` and `evaluate` succeeds with a finite result, one pinned candidate: id `calc`, title `= <value>`, subtitle "Calculator · Enter to copy", kind `Calculator`, `Action::CopyText { text: <value> }`, `remember: false`. Errors produce no candidate.
- One line in `providers.rs`.

**Out:** units, currencies, variables, history.

## Acceptance Criteria

1. `evaluate`: "12*7+3" = 87; "2^10" = 1024; "(1+2)*3" = 9; "-3+5" = 2; "10/4" = 2.5; "10,5*2" = 21; "sqrt(16)+1" = 5; "2*pi" = 6.283185307179586 (to 1e-12); "200*15%" = 30; "7 % 3" = 1; "=1+1" = 2.
2. Errors: "1/0" is an error (not infinity); "2+" , "(1", "abc", "" are errors; no input panics (property-style loop over a list of malformed strings).
3. `looks_like_math`: true for "1+1", "sqrt(2)", "=5"; false for "42", "chrome", "v2", "c++".
4. `format`: 87.0 -> "87"; 2.5 -> "2.5"; 1/3 -> "0.333333333333"; 1e20 -> "1e20"; -0.0 -> "0".
5. Through the engine, "12*7+3" returns the calculator result first, above an app match; executing it returns `CopyText { text: "87" }` and does not record usage.
6. Gates and test quality gate green.

## Delivery log

- impl-QB-3: pull request #4 opened against epic/EPIC-1-quickbar-v1, all gates green on 8d4aace; status In Review (routine write under the standing approval).
- 2026-12-13 review-QB-3: PASS on ac4dae8 (fast track, acceptance verified, 20 of 23 mutants red, one Minor test gap: constant-only operand in looks_like_math).
- 2026-12-13 coordinator: merged into epic/EPIC-1-quickbar-v1 as 0258a69 (PR #4, review PASS on ac4dae8; coverage gate re-run PASS). Done.
