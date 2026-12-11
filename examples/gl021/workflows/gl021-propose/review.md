---
id: review
kind: parallel_review
review:
  tasks:
    - id: correctness
      prompt: Read the relevant source in your private copy. Propose a small correctness improvement for the user's goal and explain the evidence and uncertainty in your report.
      output: correctness.md
      agent: {tools: [read, write]}
    - id: risks
      prompt: Independently read the relevant source in your private copy. Propose a small safety improvement for the user's goal and explain the evidence and uncertainty in your report.
      output: risks.md
      agent: {tools: [read, write]}
---
Prepare independent private proposals. A user must explicitly prepare and bind each
copy before its child can run. Children cannot edit live source or run commands.
Reports and workflow completion do not import files or establish measured validation.
