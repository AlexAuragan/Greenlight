---
id: confirm
kind: human
inputs:
  required: [critiques.md]
  from:
    - source: critique
transitions:
  success: summarize
---
Review these exact critique snapshots before synthesis. Approve only if they are
an adequate basis to continue. This approves inputs, not a final conclusion,
source edit, command, or claim that checks ran.
