---
id: review
kind: parallel_review
review:
  tasks:
    - id: correctness
      prompt: Review correctness from cited evidence. Before your final task report, ask the user which checks they ran and record the answer as user-supplied evidence.
      output: correctness.md
      agent: {workflow: gl021-worker}
    - id: safety
      prompt: Review safety risks from the supplied source evidence. Report uncertainty without requiring external checks or a user reply.
      output: safety.md
      agent: {workflow: gl021-worker}
transitions:
  success: conclude
---
Run two independent read-only child audits. Neither child may modify project files.
