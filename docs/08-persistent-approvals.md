# Persistent approval whitelists

The selected configuration (`.greenlight/config.yaml`, or a legacy root config) specifies `ask`, `allow` or `deny` for each tool type. A configured **`deny` always wins**, even if an approval was saved earlier. A configured `allow` needs no approval.

On a shell or native write approval prompt:

- `[y]` — approve just this request.
- `[a]` — trust this exact shell command for the current process; for `write`, trust native writes for this process.
- `[s]` — request a saved grant for this session only, then review and confirm its scope.
- `[p]` — request a grant for the current project, then review and confirm its scope.
- `[g]` — request a global grant across projects, then review and confirm its scope.
- `[n]` — deny; in the **CLI** an empty Enter also denies. In the **TUI**, Enter is deliberately inert while an approval is pending, and Escape closes the popup without deciding; the agent keeps waiting.

Session/project/global requests open a second typed prompt stating the exact command or all-write coverage and the affected project(s). Only a fresh `y` saves the grant and permits the operation. `n` or empty Enter (CLI) cancels the grant and denies the operation. EOF, disconnection or save failure leaves it unauthorized and saves no grant. TUI Escape hides the confirmation without deciding. TUI Enter and key repeats are ignored. Existing saved grants retain their scope and do not require repeated confirmation.

**Shell grants match the complete command string exactly.** Even globally approved commands remain confined to the Linux Bubblewrap sandbox; approval never grants an unrestricted host shell. `ls -la` will be allowed on subsequent executions, but `ls -l` and `ls -la && rm -rf data` remain separate commands requiring approval. We intentionally do not implement command-prefix matching or wildcard shell rules, since `sh -c` executes shell operators and expansion. In particular, `find`, command substitutions, and scripts are not automatically trusted by their executable name.

**Native write grants cover all writable paths allowed by Greenlight's path checks** in that project (or in any project for `[g]`). Every proposed write still prints its unified diff and is recorded in the edit journal; approval prompts are skipped for trusted writes. Shell commands run in the read-only Bubblewrap sandbox. Writable cache and temporary files are outside the native edit journal.

Session grants: `<project>/.greenlight/state/session-approvals/<session-UUID>.yaml`. They survive process restarts and apply to all steps/branches of that same session. Other sessions, including newly created ones, do not inherit them. Binding a session or opening/dismissing a prompt writes no grant; only a confirmed `s` choice saves one. Native read/web retain their existing once/process choices.

Project grants: `<project>/.greenlight/state/approvals.yaml` (ignored by Git and not writable using the native agent file tool).

Global grants: `${XDG_CONFIG_HOME}/greenlight/approvals.yaml` when the **inherited** `XDG_CONFIG_HOME` is absolute; otherwise `${HOME}/.config/greenlight/approvals.yaml` when inherited `HOME` is absolute.

The host location is captured once at startup, before either project dotenv file is loaded. Neither `.greenlight/.env` nor `.env` can select or fill a missing global approval location. If no absolute host location exists, global grants stay unavailable while project/session grants remain usable. Export an absolute `HOME` or `XDG_CONFIG_HOME` in the launching environment and restart Greenlight to change the host location. Existing legitimate grant files are read in place; no migration is needed. A backend embedding that skips trusted startup capture cannot use ambient global grants.

Example:

```yaml
shell:
  - ls -la
  - python -m unittest discover
write: true
```

Use `greenlight --root /path/to/project approvals` to inspect project/global entries, or `approvals --session SESSION_ID` to also inspect one existing session and locate its grant file. Edit or delete individual YAML entries to **revoke** saved grants. Invalid permission files cause an explicit startup error; they are not silently ignored. File updates are written using a same-directory temporary file and atomic rename with Unix `0600` file permissions.

Security note: selecting `s`/`p`/`g` requests a persistent grant; the separate confirmation is mandatory in both CLI and TUI. Global `write: true` authorizes native edits for **every project using this user account** and should only be used if you understand that scope. A shell grant authorizes the entire exact command string within the sandbox, including operators and redirections; don't persistently approve compound commands unless you intend to trust them. Grants stored in the global file are not tied to a particular repository. Greenlight writers serialize the selected scope’s reload–merge–save operation with a stable sibling `approvals.lock` file, then sync the atomic replacement. Session, project and global scopes lock independently. Manual YAML edits do not participate in this advisory lock; stop active writers first. Running processes keep their loaded grant snapshot, so restart them after manual revocation.

## Command-level grants: design pending

Current shell grants still match the **entire command string**, including arguments, paths and operators. Approving `ls` does not approve `ls -la src`, and approving `cat notes.txt` does not approve another file. Process/session/project/global change the lifetime/scope, not the matching rule.

The TODO tracks a joint design for argument-varying executable grants. It must distinguish the executable and its argument/option/path restrictions from shell composition, executable lookup, wrappers/interpreters, redirections, substitutions and environment assignments. A `cat` grant must not auto-approve `cat something.txt | ./harmful_script.sh`; every executed component must be covered or the whole compound command must prompt. This is not implemented yet. The colored exact-command preview changes presentation only, not grant semantics.

Native read/write grants never expand the selected project root. In particular, `read: allow` permits authorized reads inside that project, not arbitrary host paths. Absolute paths, parent traversal, outside symlink targets and private settings/state remain blocked. Directory discovery uses that same read policy. See [project scope](22-installation-and-projects.md#native-read-scope).

## Automatic project inspection

GL-012's [project inspection profile](46-project-inspection-permissions.md) can authorize a limited read-only argv language without saving a grant. It uses a private filtered view inside Bubblewrap, rather than granting a command-name prefix over the original project. Existing exact grants retain their original sandbox behavior and take precedence over this automatic profile. Unsupported forms still use this document's exact-command approval flow; no wildcard or prefix grant schema is added. `permissions.project_inspection: false` disables the profile, and explicit deny/read-ask policies remain authoritative as described in that reference.


## Request-bound TUI replies — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge, as a GL-021 prerequisite. Every live TUI prompt has a fresh in-memory request UUID. The foreground sends a typed reply containing that UUID and its decision; the worker accepts it only for the current prompt and only if the decision is valid for that prompt's approval mode.

A delayed or duplicated answer for an earlier command cannot approve a later command. Session/project/global grant confirmation is a separate prompt with a separate UUID: an answer to the original scope request cannot confirm the grant. Unknown/stale identities and unavailable options leave the current request waiting. Stop is rechecked after receiving a reply; a stopped wait returns without recording a grant or user denial. Disconnected channels remain unauthorized.

This applies to tool permission, persistent-grant confirmation, human review and provider retry. The TUI binds its reply to the displayed prompt rather than reconstructing identity from command/model text. UUIDs are private transport metadata; users still see the existing command, scope and decision choices. Terminal input keeps its existing behavior, and permission policies, saved-grant coverage and input-version approval checks remain in force.

Unanswered prompt IDs/replies are not persisted or replayed. A new prompt after resume has a fresh identity. Identity binding alone does not provide concurrent reply routing. The mailbox follow-up below adds that transport foundation; the scoped-origin follow-up below adds revocable requester context, but no follow-up delegates execution ownership or authorizes tool-capable children. Persisting richer answered-decision provenance, including UI action/key source, remains GL-026 work.

Regressions cover a late/duplicate reply while a second command waits, an unavailable decision option, an old reply attempting to confirm a persistent grant, cancellation with an approval reply queued, and actual TUI delivery of the displayed request ID. Existing approval, provider retry, human gate, ownership and permission-failure tests use the same typed transport.


## Concurrent reply mailboxes — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge, as the next GL-021 prerequisite. Cloned TUI prompt endpoints share a reply broker, while each pending request owns a private response mailbox. The broker routes by the request UUID and validates that request's allowed decision options. A worker cannot consume or discard a sibling's answer. This clones only approval transport, not Tools, Engine, filesystem capabilities or an execution lease.

The registry allows at most sixteen outstanding requests. Each mailbox holds one valid reply; duplicates never block routing to another mailbox. Invalid options and unknown/expired identities are discarded before they can fill a mailbox. The waiting worker still rechecks its request identity, mode and cancellation signal before accepting a reply.

A registration guard expires the prompt and unregisters its mailbox when the wait ends or is cancelled. Closing the frontend response channel closes all mailboxes and expires their prompts. Dropping the last endpoint also expires outstanding registrations. The broker has no execution capabilities and exits when its response channel closes or no endpoints remain; it holds no SQLite/project lock while waiting for UI replies.

The frontend retains its current prompt and receives subsequent requests in channel order. Esc hides a pending permission without deciding or replacing it with a sibling. A cancelled visible or queued request expires without a denial: the next tick removes it and skips expired queued items. A key arriving while the stored prompt is already expired is discarded as the UI advances, so it cannot become a decision for the next popup or a workspace shortcut. Existing mouse request epochs guard stale clicks. Only one decision popup is shown at a time; each answer is still bound to the displayed request.

Current executable workflows retain one parent owner and foreground execution path. These mailboxes are tested with simultaneous prompt endpoints, but no tool-capable child workflow is enabled here. The scoped-origin follow-up below now supplies parent workflow/attempt/owner context and revocable child labels. The executable-child adapter must still require these scoped endpoints, join/cancel children correctly and enforce tool/workspace authority before using them for actual workflow children. Terminal stdin is not a concurrent prompt transport. Unanswered registrations remain memory-only and are not restored after a restart. Richer persisted decision provenance remains GL-026 work.

Regressions cover reverse-order replies, invalid-option isolation, the sixteen-request bound and released capacity, frontend disconnect/last-endpoint cleanup, independent cancellation of simultaneous endpoints, and real TUI FIFO/dismissal/expiry behavior. No provider traffic or sandbox execution is needed.


## Revocable workflow and child context — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge, as a GL-021 prerequisite. The running TUI workflow binds its approval endpoint to the owning session, branch, workflow step and active attempt. The context can only be created through the Store holding the live project lease; an observer Store cannot create one from copied history or IDs. Context handles hold immutable origin data, a weak owner reference and revocable scope state. Cloning a handle does not copy an Engine, Tools, filesystem authority or a project lease across a wait.

Each step has a scope guard. Completion, blocking, configured deviation progression and guard teardown expire that step's approval context; expiry happens before completion/blocking notifications. Explicit owner release also revokes contexts, even while the owner object still holds its OS handles or cleanup must retain recovery evidence. A new owner or attempt creates a new scope identity; an old context never becomes live again.

The child-scope API derives readable child paths under that parent context. Live names are unique within their parent; names are 1–64 ASCII alphanumeric, hyphen or underscore bytes. A closed name can be reused only with a fresh scope identity. Scopes have at most four derived edges, including each request's private lifetime, so a root can support three named child levels followed by a request. Closing a child guard expires its requests and descendants without expiring a sibling. Ending the parent step or releasing its owner invalidates the entire context tree.

Request mailboxes and the frontend's prompt liveness now include that scope. The broker and waiting worker reject a matching request UUID when its context has expired; the existing FIFO UI removes expired prompts and discards a stale decision key. Human-review metadata must also match the bound session, branch, step and attempt before a question is emitted. Exact input-version approval checks remain separate and still run after a human approves.

Permission/provider popup titles and human-review headings show the readable workflow/step and child label when supplied. Owner tokens, attempt/scope UUIDs and branch IDs stay out of the default heading. Labels come from host metadata and are escaped for terminal display; model-controlled command text cannot select an approval context.

Standalone tool operations and direct test/utility endpoints can remain unscoped and retain their existing request-UUID binding. Future executable-child adapters must require scoped endpoints rather than treating an unscoped request as an authorized child. Terminal input remains the existing single-stream interface. Contexts and unanswered replies remain memory-only; they are neither execution grants nor persisted/replayed approvals. Valid replies already delivered before frontend channel closure retain their normal semantics; an expired workflow/child context or a cancelled worker still refuses a reply.

Actual tool-capable child loops, child execution/workspace authority, cancellation/join barriers and safe editing/import behavior remain GL-021 work. This change wires real foreground workflow approvals and tests derived child endpoints; it does not enable child tools.

Regressions cover unowned/observer rejection, unique child identities and depth bounds, descendant/sibling expiry, owner release with OS handles retained, reopening under a new owner/attempt, mismatched human manifests before presentation, a matching reply after child expiry without grant/denial, real imported human-gate origin metadata, and readable child labels/expired-key refusal in both tool and human UI views.
