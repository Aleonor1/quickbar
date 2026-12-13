# Systematic debugging

Root cause before any fix. This covers every failure nobody expected during the work: a test red for a reason other than the missing behaviour, a gate that fails, a build that breaks, a flake, a container that will not start. A bug a human reports goes through `skills/fix/SKILL.md`, which applies this rule in its Step 3.

Adapted from the `systematic-debugging` skill in Superpowers by Jesse Vincent (MIT License).

## The rule

No fix is written until the cause is named and the evidence for it was observed. A change made to see whether the failure goes away is a guess, and a guess that turns the failure green hides the cause instead of removing it.

## Phase 1: Investigate

1. **Read the whole failure.** Every line of the message and the stack trace, the exit code, the warnings before it. The file, the line, and the error code often name the cause outright.
2. **Reproduce it.** Run the one command that shows it, and run it again. A failure that does not repeat is a flake: treat it under `rules/test-quality-gate.md`, never retry it to green.
3. **Read what changed.** `git diff` against the last green head, a new dependency, a changed configuration, a different environment (host versus container, another runtime version).
4. **Instrument the boundaries.** When the failure crosses components (request to service to database, workflow to build to deploy), log what enters and leaves each boundary and run once. The run shows where it breaks. Investigate that component, not the whole path.
5. **Trace the bad value back.** From where it is observed to where it is first wrong. The fix goes where it is first wrong, not where it throws.

## Phase 2: Compare

Find working code in the repository that does the same thing, and list every difference from the failing code, however small. Read a reference implementation completely before adapting it. A difference judged "cannot matter" is checked, not assumed.

## Phase 3: One hypothesis at a time

State it in one sentence: "X is the cause because Y". Make the smallest change that tests it, one variable at a time, and run. Confirmed: go to Phase 4. Not confirmed: undo the change and form a new hypothesis. Changes are never stacked on top of an unconfirmed one.

"I do not understand X" is a finding. Say it, then read or measure X. Do not act as if you knew.

## Phase 4: Fix at the cause

1. A failing test that reproduces the cause, at the lowest layer that shows it, seen red.
2. One change, at the cause. No refactoring and no "while I am here" in the same change.
3. The test green, then the whole gate green (`rules/verification-before-claiming.md`).

## Three failed fixes: stop

When three fixes for the same failure did not hold, or each fix uncovers a new failure somewhere else, the problem is the design, not the next line. Stop fixing. Report what was tried, what each attempt showed, and the question about the approach, to the coordinator, or to the human when there is no coordinator. A fourth attempt without that conversation is not made.

## Red flags: stop and go back to Phase 1

- "Quick fix now, investigate later."
- "Just try changing X and see."
- Several changes at once, then a run.
- A fix proposed before the failure was reproduced.
- "It is probably X" without having seen X.
- Raising a timeout, adding a retry, or adding a sleep to make a test pass.
- Catching and swallowing the error that showed the failure.
- Editing the test so it accepts what the code now does, without a criterion that says so.
- "One more fix" after two that did not hold.

## Rationalizations

| Excuse | Reality |
| --- | --- |
| "The issue is simple, no process needed" | Simple failures have causes too, and the process is fast for them |
| "No time, it is urgent" | Guessing is slower than finding the cause. Thrashing costs rounds |
| "I see the problem, let me fix it" | Seeing the symptom is not knowing the cause |
| "Several fixes at once save time" | Then nobody knows which one worked, or which one broke something else |
| "The test is flaky, rerun it" | A flake has a cause: a race, an order dependency, shared state |
| "Write the test after the fix is confirmed" | A test never seen red does not prove the fix |

## Anti-patterns

- Reporting "fixed" because the failure stopped, without naming the cause.
- Fixing the symptom where it throws when the bad value comes from upstream.
- Skipping or silencing the failing test (`rules/test-quality-gate.md` forbids it).
- Leaving the diagnostic logging in the change after the cause is found.
