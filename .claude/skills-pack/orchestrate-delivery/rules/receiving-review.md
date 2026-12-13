# Receiving review

How an implementer takes a finding from QA, the UI tester, the reviewer, the automated reviewer, or a human: technical evaluation, not agreement for its own sake. A finding is a claim about the code. It is checked against the code before anything changes.

Adapted from the `receiving-code-review` skill in Superpowers by Jesse Vincent (MIT License).

## The order

1. **Read every finding** in the batch before changing anything. Findings are often related.
2. **Restate each one** as a technical requirement, in one sentence. One you cannot restate is unclear.
3. **Verify it** against the repository: does the code actually do what the finding says? Run it, read the caller, check the test.
4. **Judge it for this codebase:** correct here, breaks nothing that exists, fits the criteria and the decisions already made.
5. **Answer:** fix it, or reply with the reason it does not hold.
6. **Fix one at a time,** test-first, and run the affected tests after each.

## An unclear item blocks the batch

When one finding of a batch is unclear, ask about it before implementing any of the related ones. A partial understanding produces a wrong fix that the next round reopens. Ask on the thread, naming the items you understood and the exact question on the others. Unrelated findings that are clear are fixed meanwhile.

## Verify before implementing

Before changing code for a finding, check:

- Is it correct for this codebase, this runtime, and every platform the project supports?
- Does it break existing behaviour or another caller?
- Is there a reason the current code is the way it is (`git log -L`, `git blame`, a test that pins it)?
- Did the reviewer see the full context?

When a finding cannot be verified without something you do not have, say so on the thread and say what would settle it. Do not implement it on trust.

## Push back with a reason

A finding that does not hold gets a reply with the technical reason: the test that shows the behaviour is correct, the caller that needs it, the criterion that requires it. Pushing back is correct when the suggestion breaks something, lacks context, adds what no criterion needs (`rules/smallest-change.md`), is wrong for this stack, or contradicts a decision the human made. A finding that contradicts a human decision or a criterion goes to the coordinator, not into the code.

**The YAGNI check:** when a finding asks to make something more complete (more options, more cases, "do it properly"), first search whether anything calls it. Nothing calls it: propose removing it instead.

## How a reply reads

State the fix or the reason. "Fixed: the guard now rejects an empty id, test `rejects_empty_id`." "Not changed: the second query is the tenant check the criterion requires; removing it fails `test_cross_tenant_denied`."

No performative agreement: no "you are absolutely right", "great point", "thanks for catching that", and no "let me implement that now" before the finding was verified. The fix in the code is the acknowledgment. When a pushback of yours turns out wrong, say so in one line, with what you checked, and fix it.

## Rationalizations

| Excuse | Reality |
| --- | --- |
| "The reviewer is senior, just do it" | Seniority is not verification. Check it against the code |
| "Implementing it is faster than arguing" | A wrong fix costs another round in four sessions |
| "I will fix the clear ones and ask about the rest later" | Related items share a cause. Ask first |
| "It is the automated reviewer, it is noise" | Its threads are findings like any other (`skills/resolve-review-threads/SKILL.md`) |
| "Disagreeing will slow things down" | A reasoned reply closes the thread faster than a wrong fix |

## Anti-patterns

- Implementing a batch before reading all of it.
- Fixing a finding without first reproducing what it claims.
- Resolving a thread with neither a fix nor a reason.
- Adding the "proper" feature a finding asks for when nothing uses it.
- Silently doing something different from what the finding asked, without saying why.
