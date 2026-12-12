# Manual GL-021 test with local Ollama

This is a disposable checkout calculator, configured for **qwen3.5:9b** at
**http://localhost:11434/v1**. No API key, paid provider or Python packages are
needed. This project uses native tools only; shell and web are denied.

## 1. Check the setup

Use the Greenlight build that includes keyless provider support. On the machine
running Ollama, in this project's directory:

```sh
ollama list
greenlight models
greenlight validate gl021-audit
greenlight validate gl021-fix-discount
python3 -m unittest -v
```

Expected: model listing includes `qwen3.5:9b`, both workflows validate, and the
initial calculator tests **fail intentionally** (one passing method and five
failing methods; invalid inputs include four subtests). Do not fix them yet.
`models` lists installed models; it performs no inference. Do not select the 27b
model in workflow/model controls; every test workflow inherits the configured 9b.

Local inference still takes time and memory. Live output is a preview, not proof
that an action succeeded. Missing usage stays unknown; no dollar price is guessed
for local computation. Thinking is explicitly disabled with `reasoning_effort:
none`; remove that field if your Ollama/model version rejects it. A model's native
context window and JSON/YAML compliance can still limit a run.

## 2. Try approvals, human gates and a question

Open `greenlight`, use **[f] Sessions → [n] New session**, and select
**gl021-audit**. Goal:

> Audit README.md and the calculator contract. Ask me which checks I ran before
> concluding. Do not change files. Report the known failures truthfully.

- Allow each requested native read once. The request names its child; approving
  one must not settle the other's request. Esc hides a request and keeps it
  pending; reopen it through the displayed review control.
- Open **More → Reviewers**. Use arrows to choose a child and **[v] Conversation**
  to inspect its saved requests/results. **[R] Refresh** deliberately recaptures.
- At each human gate, read the saved evidence, then use its displayed approval
  key. Enter opens evidence, never approves the gate.
- When a child asks a question, a persistent amber banner and answer count appear,
  even while its sibling runs. Press **[a] Answer question** to open its conversation
  modal directly. For a particular child, select it in Reviewers and Enter/click
  also opens its reply conversation. Esc postpones without answering and keeps a
  draft; pressing 4 reopens it. To correctness, reply:
  `I ran python3 -m unittest -v. Only the no-discount test passed; five methods failed.`
- Idle Reply continues that child. A reply sent while other work runs queues;
  use the displayed Continue action once the worker stops.
- Expected: two child reports and an audit summary. They must not be presented
  as independently verified passing tests. The live pricing.py remains broken.

Optional: give a selected unfinished child guidance, or stop just that child with
its displayed Stop action. **[k]** stops the whole running workflow. Continue
explicitly and check that completed sibling work is retained. Quit while idle,
reopen, and inspect the same conversation/reports. Never edit source during this
paused audit: changed saved inputs should refuse continuation.

## 3. Try private proposals and conflicts

Use a **fresh prepared project directory** for this part. Start
**gl021-fix-discount** with:

> Fix total_cents so all six test methods pass. Both children should independently
> fix the full contract, edit pricing.py and add their own note in notes/. Do not
> edit test_pricing.py or claim that you ran tests. I will run them after import.

1. It initially blocks before writer inference: each writer needs a private copy.
   In **More → Reviewers**, select **integer**, open **[w] Workspaces**, then
   **[p] Prepare copy**. Review and confirm with **[y]**. **[b] Bind copy** requires
   another confirmation. Enter must not apply either action.
2. Return to Reviewers and repeat for **alternative**. Prepare/bind each copy
   in that order; binding advances the checkpoint. Then explicitly Continue
   the saved workflow/group. Or continue one bound child from Workspaces, then
   the other. Allow requested native read/write permissions for the private copies.
3. While children work, inspect their conversations. Each must use `read`/`write`
   through the action protocol, not invent shell access. If the run blocks, read
   the exact diagnostic before retrying. Model compliance is not guaranteed.
4. Even after workflow completion, run `python3 -m unittest -v` outside Greenlight:
   it should still fail. The live calculator has not been imported.
5. Open **More → [w] Workspaces**, select a copy, Enter opens its file list, and
   Enter on `pricing.py` opens the captured diff. Compare both copies; they should
   offer different but equivalent fixes. Report artifacts are separate from edits.
6. Space selects only the files you want. **[i] Review import** opens confirmation.
   `pricing.py` should show the competing child. **[o] Choose this copy**, then
   **[y] Confirm** (or a fresh click) applies that selected alternative. Enter is
   inert; **[h] Help** takes input above the confirmation. Esc cancels it.
   If both children produced identical bytes, they agree and no conflicting-copy
   choice is needed; that is expected behavior.
7. Import the chosen child's `notes/*.md` too if desired. Only selected files
   change. Inspect **[u] Import status** and **[3] Edits**. Run the tests manually:
   a correct proposal passes all six methods. Review actual code even if it passes.
8. The other child's `pricing.py` now has an obsolete live preimage. Attempting
   to import it must refuse, even with an explicit competing-copy choice. You can
   still import its distinct note if its preimage matches. Refresh clears selected
   files; it never silently accepts a new proposal head mid-confirmation.
9. Review **[x] Discard copy** and cancel once. Confirm it only when done: this
   removes private files, keeps import history and never undoes live edits. Use
   native Edits' guarded revert if you want to undo the live import.

For a deterministic live-drift check, in a *separate fresh run* after opening a
proposal and before confirming import, append `# manual user edit` to live
`pricing.py`. Confirming that import must refuse and preserve your comment.
Imports commit per file: inspect status after an error; no batch rollback is promised.

## If something fails

- Connection refused: start Ollama on this machine and check
  `curl http://localhost:11434/api/tags`. Greenlight uses `/v1`, not `/api/chat`.
  The cloud development machine cannot reach your laptop's localhost.
- Model not found: check the exact installed tag with `ollama list`. The default
  here is `qwen3.5:9b`; Greenlight does not download models automatically.
- Truncated/invalid actions or context errors: save **More → Conversation dump**
  and the exact Provider/Request diagnostic. Do not mistake model protocol
  failures for tool rejection. For a larger context, create an Ollama alias with
  `FROM qwen3.5:9b` and `PARAMETER num_ctx 16384`, then prepare another project with
  `--model YOUR_ALIAS`. This uses more memory; do not switch to 27b for this test.
- Restart Greenlight after changing provider settings. A saved request retains its
  configuration; use a fresh session/project for a deliberate settings change.

Useful feedback: model/Ollama version, which step failed, the conversation dump,
exact diagnostic, whether the live source changed before import, and test output
before/after. Dumps can contain project text; inspect before sharing.

### Completed UX pass checks

Use **[4] Inbox** to find every pending request in this session; **p** toggles project scope. Open a question with Enter, answer in the Assistant/You modal, or Esc to postpone. The draft stays intact. History **b**, Copy code **c**, and Save text **w** are visible controls (Tab focuses them while typing). Copying never executes a command. Activity now groups recorded stages/children: Space expands records, Enter opens evidence, More → Raw events preserves technical diagnostics. Initial Needs attention focus belongs to Inspect evidence; Esc dismisses it in one press.

### Screenshot feedback follow-up

Existing paused sessions can exercise these changes; no model run is required. In **4 Inbox**, choose a paused agent and press Enter: its chat opens ready for guidance, showing the latest reason; Esc returns to the same request and preserves the draft. Repeat with the other agent to check independent identities. In **1 Activity**, select an agent: Enter chats; Right drills into boxed responses/tools/errors; Left returns. Open a response with Enter, let the UI refresh, then Esc back to the same activity level. Counters distinguish tool failures from rejected model responses. **B Agents** has Enter/Right/Back/More; report/status, full transcript and continuation are in More. The location banner and selected main tab should agree throughout these paths.

From a paused agent chat or an opened activity record, click **[D] Conversation details** (or Tab to it). Check the original messages and each recorded request's expanded inputs/error feedback. Esc must return to the same draft and scroll position; this inspection should not start Ollama. Copy code remains in the top chat controls.
