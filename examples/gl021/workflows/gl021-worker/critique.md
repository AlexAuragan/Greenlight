---
id: critique
kind: review
inputs:
  required: [collection.md]
  from:
    - source: collect
outputs:
  required: [critiques.md]
review:
  tasks:
    - id: evidence
      prompt: Assess what the supplied evidence supports, citing gaps and uncertainty. Do not claim access to unseen files.
      output: evidence-review.md
    - id: risks
      prompt: Identify risks or missing checks in the supplied evidence. Reports are advice; do not execute actions or claim measured verification.
      output: risk-review.md
transitions:
  success: confirm
---
Return independent supplied-evidence-only critiques. Do not treat agreement as verification.
