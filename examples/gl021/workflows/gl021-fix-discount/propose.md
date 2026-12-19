---
id: propose
kind: parallel_review
review:
  tasks:
    - id: integer
      prompt: Read README.md, pricing.py and test_pricing.py using native read. Fix the complete total_cents contract in your private pricing.py using integer multiplication and floor division. Raise ValueError for each specified invalid input. Do not edit tests. Add notes/integer.md explaining the proposal and that tests have not run. Return your declared report after writing both files. Do not run shell commands; this profile has none.
      output: integer-report.md
      agent: {tools: [read, write]}
    - id: alternative
      prompt: Independently read README.md, pricing.py and test_pricing.py using native read. Fix the complete total_cents contract in your private pricing.py with an equivalent integer calculation arranged differently, such as subtracting a rounded-up discount from the subtotal. Raise ValueError for each specified invalid input. Do not edit tests. Add notes/alternative.md explaining the alternative and that tests have not run. Return your declared report after writing both files. Do not run shell commands; this profile has none.
      output: alternative-report.md
      agent: {tools: [read, write]}
---
Two independent proposals for the same bug. The user prepares and binds each
private copy explicitly, compares the resulting pricing.py alternatives, imports
one chosen version, then runs tests manually. Completion never applies proposals
or means tests passed. Each task must fix the whole contract on its own.
