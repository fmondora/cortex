# T7: agentic cooperation pipelines

*Implementation spec, rev. 1, 5 Dec 2026. Common rules: `00-regole-comuni.md`. Reference: plan §5.5, prototype commit `2e479a4`. Pipelines are **not CI**.*

## Goal

Define, see and run pipelines as a **graph of agent steps** with handoffs, challenges, HITL/HOTL/COMMAND gates, a living spec, `questions.md` and the notary's log; whiteboard + timeline; **«Read with AI»** that proposes a pipeline from the folder's inventory.

## Out of scope

A free graphical editor (drag and drop) in v1: the whiteboard lays out the nodes automatically. Distributed runs on several machines.

## Data

In the project: `.cortex/pipelines/<id>/pipeline.json` (nodes, edges `handoff | challenge`, gates `{ owner, schema: HITL | HOTL | COMMAND, control: IN | ON, command?, timeout? }`), `spec.md`, `questions.md` (blocking questions with a default), `runs/<runId>/notary.jsonl` (entries with `prevHash`, `hash`, step, outcome, accepted/rejected requests). *Default, changeable*: inside the project's repo, so the pipeline is versioned with the code.

## Rust

`pipeline/model.rs` (validation: no handoff cycles, gates with an owner), `pipeline/run.rs` (a step starts when its handoffs are done and no question blocks it; steps run as agent or bot turns via T1/T5 with the fake CLI in the tests; HITL waits for Francesco → `pipelineGate` Attention; HOTL passes after the timeout if nobody steps in; COMMAND runs the command in the worktree and passes if it exits 0), `pipeline/notary.rs` (SHA-256 hash chain, integrity check), `pipeline/infer.rs` («Read with AI»: inventory from the T6 map + an agent turn that proposes the graph as JSON; **does not change existing ids**; the result is a proposal). Commands: `list_pipelines`, `load_pipeline`, `save_pipeline`, `start_run(onEvent: Channel)`, `gate_decision(runId, gateId, approve|reject, note)`, `answer_question`, `verify_notary(runId)`, `infer_pipeline(projectId, onProgress: Channel) -> Proposal`.

## Frontend

Whiteboard (handoffs as solid lines, challenges dashed, gates with their schema and «waiting for you»), the notary on the side («Where we are, now» + entries), the run's timeline (done / running / waiting for the gate / blocked, and who runs it), spec and `questions.md` (Keep the default / Answer), «Read with AI» with inventory, proposal, Accept / Edit / Discard, «Weaknesses found». Gates also in Attention and Running now.

## Acceptance criteria

1. Graph validation; run order with parallel handoffs; a blocking question that stops a step and unblocks it with the default or an answer.
2. Gates: HITL waits and creates an Attention; HOTL passes at the timeout (fake clock); COMMAND outcome 0/≠0.
3. Notary: verifiable chain; an altered entry is reported.
4. The «Fonderia» example (fixture) run with fake agents up to the first HITL gate.
5. `infer_pipeline` with a fake agent: valid proposal, existing ids unchanged, weaknesses listed.

## Risks

Cost and duration of real runs: budget per pipeline. Invalid AI proposals: validation required before Accept.
