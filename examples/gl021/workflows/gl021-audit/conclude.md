---
id: conclude
kind: agent
inputs:
  required: [correctness.md, safety.md]
  from:
    - source: previous
outputs:
  required: [audit-summary.md]
---
Synthesize both returned child reports into audit-summary.md. Separate recorded
source evidence, user-supplied checks, model advice, and remaining uncertainty.
Policy acceptance alone does not establish that checks ran or a goal was achieved.
