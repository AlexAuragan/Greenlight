# GL-021 runnable child audit example

This opt-in example combines nested native reads, two independent review requests per child, pinned human gates, a user-question pause and final parent consumption. It does not modify project source or run shell commands. These exact workflow files also drive the automated acceptance test; there is no separate YAML fixture to drift away from this example.

Copy the three directories under `workflows/` into an initialized project's workflow directory: `.greenlight/workflows/` for the current layout, or `workflows/` for a legacy project. Keep the project's configuration, environment and source files. The example is not added to every project's default templates.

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

This sample does not close GL-021's [remaining work](../../docs/63-gl021-completion-plan.md). Real child command start/Stop and privacy smokes pass outside Codex's outer command sandbox with Greenlight isolation enabled. Current command parent-exit/quarantine acceptance passes too; isolated writer/workspace recovery and parallel editing/imports remain open. See the [executable child contract](../../docs/65-child-execution-contract.md) for precise guarantees and limits.
