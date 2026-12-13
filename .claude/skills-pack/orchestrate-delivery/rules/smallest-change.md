# Smallest complete change

The implementer writes the least new code that fully meets the criteria. Every line written is read again by QA, the UI tester, and the reviewer, and again in every review round, so code nobody asked for costs tokens in four sessions, not one (`rules/token-budget.md`). Small because it is necessary, not because it is golfed.

Adapted from the `ponytail` skill by DietrichGebert (github.com/dietrichgebert/ponytail, MIT License, Copyright (c) 2026 DietrichGebert).

## Before writing

List every place the change must reach: callers, tests, fixtures, configuration, exports, and the obligations in `bindings/PROJECT.md`. That is the scope. Features, options, and flexibility no criterion asks for are not.

## The ladder

Take the first step that fully works:

1. **Does it need to exist?** Skip what no criterion asks for, and name it in one line of the pull-request body under Deviations.
2. **Already in this repository?** A helper, component, service, or pattern. Use it the way the surrounding code does.
3. **The standard library or the platform?** Use it, unless the project has its own. A house component beats a native widget.
4. **An installed dependency?** Use it. Never add a dependency for a few lines.
5. **One line a reader understands at a glance?** One line.
6. **Otherwise:** the minimum code that works.

## Rules

- Be economical about the solution, never about the change: finish every caller, test, and fixture the change breaks.
- No abstraction, wrapper, option, configuration, type conversion, boilerplate, or code "for later" that no criterion needs. Keep values in the form the platform gives them. Deleting beats adding. Keep the structure the repository already has: its layers, interfaces, and conventions.
- The shortest working diff wins, once the scope is known. A one-liner that needs decoding is not short.
- A bug fix changes the shared code once at the root cause, after searching every caller of the function it touches.
- Code that is moved or merged keeps its error handling and validation.
- Between options of equal size, take the one that is correct on the edge cases.
- A comment says only the why the code cannot show, in one line.
- A shortcut with a known limit gets a comment in the form `shortcut: <the limit>, <when to upgrade>`, and a line in the pull-request body.

**Never cut:** validation at trust boundaries, error handling that prevents data loss, security, accessibility, anything a criterion or `bindings/PROJECT.md` → Obligations requires.

## What this rule does not change

- **Tests.** `rules/test-quality-gate.md` holds in full. Less production code means fewer lines to cover, never fewer tests for the lines that exist.
- **The criteria.** The ticket decides what is built. This rule decides only how much code builds it. A criterion this rule seems to argue against goes back to the human; it is not dropped.

## In review

`rules/review-protocol.md` → 1: code that no criterion needs (an option, a layer, a wrapper, a new dependency where the repository, the standard library, or an installed dependency already does the job) is a **Minor**. It does not gate and does not open a round on its own (`rules/throughput.md`). It is a Major only when it also produces a concrete failure, graded by `rules/severity-and-gates.md` like any other finding.

## Rationalizations

| Excuse | Reality |
| --- | --- |
| "We will need it later" | Then a ticket asks for it later. Every line now is read in four sessions |
| "It is more professional to make it configurable" | An option with one caller is a branch nobody tests |
| "Writing it is faster than searching for it" | A second copy costs every reader and every future fix |
| "A small diff, so the test can go" | `rules/test-quality-gate.md` wins. Fewer lines, never fewer tests |

## Anti-patterns

- Adding a library for what a few lines or an installed dependency do.
- A configuration option or interface with a single caller.
- Writing a component the repository already has under another name, because searching felt slower.
- Cutting a test, a validation, or an error path to make the diff smaller.
- Leaving callers broken because "the change itself is small".
