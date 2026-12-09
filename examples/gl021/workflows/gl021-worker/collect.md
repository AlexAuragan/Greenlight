---
id: collect
kind: child_workflow
workflow: gl021-collect
outputs:
  required: [collection.md]
transitions:
  success: critique
---
Gather cited project evidence before reviewing the task. This invocation returns
an intermediate evidence report; leave final-task questions to synthesis.
