---
id: summarize
kind: agent
inputs:
  required: [critiques.md]
  from:
    - source: critique
outputs:
  required: [report.md]
---
Follow the task's requested interaction policy. If it requires external check
results, ask_user before issuing the final task report; treat the reply as literal
user-supplied evidence. Otherwise summarize the approved critiques and uncertainty.
Register report.md, then finish. This stage has no tools and cannot run checks.
