# GL-021 runnable examples

For a ready-made local Ollama test project, run `python3 examples/gl021/prepare-test.py /tmp/greenlight-gl021-test` from the Greenlight checkout. The script refuses existing destinations, makes no inference requests and configures `qwen3.5:9b`. Follow the generated `MANUAL-TEST.md` or [read the walkthrough here](MANUAL-TEST.md). It supplies real buggy source/tests and the dedicated **gl021-fix-discount** workflow.

## Read-only audit example

This opt-in example combines nested native reads, two independent review requests per child, pinned human gates, a user-question pause and final parent consumption. It does not modify project source or run shell commands. These exact workflow files also drive the automated acceptance test; there is no separate YAML fixture to drift away from this example.

For the audit, copy `gl021-audit`, `gl021-worker` and `gl021-collect` under `workflows/` into an initialized project's workflow directory: `.greenlight/workflows/` for the current layout, or `workflows/` for a legacy project. Keep the project's configuration, environment and source files. The example is not added to every project's default templates.

Validate the entry point:

```sh
greenlight validate gl021-audit
```

Open `greenlight` in that project, open Sessions (`f`), choose New session (`n`) and select **gl021-audit**. The other two directories are reusable child definitions. The live TUI uses your configured provider; the automated tests below use scripted completions without API credentials or paid inference.

Expected flow:

1. Two named children (`correctness` and `safety`) collect project README evidence through `collect--gather`. If native-read policy asks, decide each child's request using its displayed permission controls.
2. Each child runs independent evidence/risk reviewers and bundles their advice. More → Reviewers shows the current child, profile and saved progress; `v` opens its complete captured conversation and `R` refreshes explicitly.
3. Each child pauses at a human gate showing its exact saved critique bundle. Approval permits synthesis from those inputs; it is not approval of a source edit or a certification that tests ran.
4. The correctness task asks which checks you ran. Select it in Reviewers and use `r` Reply. This is literal user text, not a slash-command input. While idle, sending continues that child; while other work is active, sending queues and `t` continues after the worker stops. The safety child can retain its finished report independently.
5. The parent publishes both required reports together and consumes them in `conclude`, producing `audit-summary.md`. This is a model-authored assessment; inspect its evidence and distinguish manual claims from measured verification.

Use the displayed Guide action (`g`) to steer a selected child and Stop (`x`) to stop only it. Workflow Stop (`k`) remains separate. Review-group requests are frozen after preparation, so later whole-child guidance reaches synthesis rather than silently rewriting completed reviews. Changing source/configuration before continuation can require a fresh attempt.

Start from an interactive Unix terminal with:

```sh
greenlight start gl021-audit --goal "Audit the project README and its documented risks"
```

You can also start this workflow through the CLI in an interactive Unix terminal. Native-read and human-gate prompts identify the child/stage and ask for a displayed key followed by Enter; human gates print their saved documents. Prompts take turns and discard typeahead between decisions. CLI inspection, selected Stop/Continue and literal-reply queueing remain separate commands. A noninteractive CLI refuses human gates before dispatch. No model is guaranteed to follow the ideal sequence in a fixed number of turns; the declared stages, capabilities, approvals and completion barriers are enforced by the host.

To exercise the deterministic contract from the Greenlight repository:

```sh
cargo test --locked --offline child_contract_example -- --nocapture
```

The interactive scripted case uses real native project reads, routes two simultaneous read permissions and then two human decisions in reverse order, waits for a literal reply, checks source drift, reopens without replaying prior work, and consumes both final reports. A pseudo-terminal case exercises both CLI read permissions and both human gates through to the saved user-question pause. A noninteractive case verifies refusal before model dispatch.

## Private writer/import example

Copy `workflows/gl021-propose` into the same project workflow directory and run `greenlight validate gl021-propose`. Start **gl021-propose** with a small source improvement goal. Unlike the audit, this example declares two inline native writers; they have no commands or checks and stop before inference until copies are bound.

1. In **More → Reviewers**, select `correctness`, open **[w] Workspaces**, then **[p] Prepare copy** and confirm. **[b] Bind copy** requires its own confirmation.
2. Repeat prepare/bind for `risks`. Bind each copy before preparing the next because binding advances the checkpoint. Explicitly Continue the selected child or saved group; decide any requested native read/write permissions.
3. Children retain proposals only. Workflow completion does not import them or prove an improvement. Open **More → Workspaces**, choose a copy and press Enter to browse files; Enter again opens a captured diff. Space selects a file, and **[i] Review import** opens confirmation. If both children propose different changes to the same file, compare their diffs and explicitly choose a copy with **[o]**, then **[y] Confirm**. Enter never applies a mutation.
4. Review the resulting native Edits and **[u] Import status**. Run appropriate checks separately; imported text is not measured verification. Later live edits or changed private proposals refuse import; Refresh clears selected files and captures a fresh review. Imports commit per file, with no batch rollback. Discarding a private copy does not revert live imports.

The CLI equivalents, exact proposal-head requirement and uncertain-write recovery are in the [workspace/import contract](../../docs/65-child-execution-contract.md#guarded-live-imports-and-competing-proposals).

The documented writer files also drive a deterministic acceptance test:

```sh
cargo test --locked --offline child_writer_example -- --nocapture
```

It checks zero inference before binding, two independent real writer copies, unchanged live source after child completion, competing-proposal refusal, explicit chosen import and journal status without extra inference. The broader writer/import/TUI suites cover drift, stale confirmations, partial failure and recovery. No paid inference is needed. The [completion record](../../docs/63-gl021-completion-plan.md) and [execution contract](../../docs/65-child-execution-contract.md) state supported profiles and exclusions.
