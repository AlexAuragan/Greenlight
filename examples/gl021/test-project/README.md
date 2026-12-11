# Checkout test project

This intentionally broken, dependency-free Python project exercises Greenlight's
bounded child workflows. It contains no customer data or credentials.

`pricing.py` should calculate `unit_cents * quantity`, apply a percentage discount,
and round the final total down to integer cents. Reject negative price/quantity
and discounts outside 0..100 with ValueError. Inputs are integers. No additional
features, dependencies, file deletion or external services are needed.

Run `python3 -m unittest -v` in this directory. The initial implementation is
intentionally wrong: only `test_no_discount` passes; the other five test methods
fail. A correct implementation passes all six methods. The invalid-input method
contains four subtests.

The `gl021-fix-discount` workflow creates two independent alternative proposals.
Both must read the source/tests, propose the whole fix, and add their own note in
`notes/`. They cannot run tests or modify the live project. The user imports one
chosen `pricing.py`, then runs tests manually. Do not combine proposals by
blindly importing both versions of the same file.

Use `gl021-audit` to exercise read permissions, human checkpoints and a literal
question/reply. Tell it which checks you actually ran; this starts with known
failures. Source edits and checks performed manually during a paused attempt can
invalidate its saved inputs, so use a separate fresh test directory for each run.
