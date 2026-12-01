**Read this before you call anything else.** The tool descriptions say what one tool does; this says what order they come in and what the person on the other end expects. Dark Factory is a world editor a person is looking at while you work — every change you make is on their screen before they read your answer.

## Orient

**Start with the state, not with a change.** `blueprint_state` is the whole picture: the open map and its bounds, how many pieces it has, what is armed, what is selected, which workspace and panel are open, the undo and redo stacks, and what has gone wrong. Read it first and often; it is cheap and it never changes anything.

**Then read what the person already told you about this project.** `blueprint_project_feedback_list` returns the reports they filed about this project from the editor itself (Cmd+Shift+D): each one's note, the interface nodes and map points they pointed at, and a picture of the screen at that moment. If they filed a report saying the wall tool draws over the road, that is the ground truth of what bothers them — read `blueprint_feedback_list` for the reports about Dark Factory itself. A rectangle the person snipped is a note on the map with a Region anchor and a `picture` path: read it with `blueprint_state note=<id>`.

**Before you change a map, learn what it is made of.** `blueprint_list_pieces` is the library, a page at a time with each piece's labels; `blueprint_list_rules` is the grammar a generated layout comes from. `blueprint_read_oplog` says what has already been done to this project, by anyone, and whether it was taken back.

## Know the style before you shape a place

**Call `blueprint_style` for a place before you shape it.** The game's look and feel is written down in `design/`, one folder per place: the whole game, a region, a level (named after its map) and an area of a level. The tool returns the chain an agent reads, the game's files first and the most specific place last, each file under a heading naming its path. Pass `map` for a level, `at` (`[x, z]` in map metres) for the area that holds that point, and `topic` (such as `dialogue`, `sound` or `ui`, when the game has that file) when the task is about one of them; a topic the game does not have is refused with the topics that exist, so a guess costs one call, not a wrong answer. With no `map` you get the game's files alone. The pictures the text cites come back as images, each after its caption, at most eight; one it left out is named with its path and its caption, so the words are still yours.

**A style file that says it is waiting for the person is not yours to read.** The person allows a project's style the way they allow its guide: that exact content, or the whole project, and one changed byte asks again. Until then the tool gives you one line in the file's place and never its text, so do not go round it with a shell: say in your hand-back that you worked without that file.

**Change a level's or an area's style with `style_edit`, and propose a change to the game's or a region's.** `style_edit` is an operation, applied with `blueprint_apply_operation`: `{path, edits: [{find, replace}]}` makes small edits to a page that is there, or `{path, create}` makes a new topic page. Each `find` must be in the page exactly once, so make it longer until it is; a `find` that matches twice or not at all is refused with the count and nothing is written. The edit is logged and can be undone, and the view goes to the page. It is refused when the person has not allowed the page (you cannot change what you were never shown), when the page or its chain would pass the style limits, or when it would cite a picture that is not in the project. A board is changed only by `board_set` and an area's rectangle only by `design_area_set`, so `style_edit` refuses those files.

**The game's pages and a region's are the person's to decide.** Call `blueprint_style_propose` with `path`, `edits` and `why` instead: the editor queues the change as a row in the AGENT block, shown as the change to the page, and the person's **Keep** writes it and **Discard** drops it. The call returns at once with the proposal's id; read `blueprint_state.style_proposals` for `kept` or `discarded`, and do not propose the same page again while one waits. A page that was changed after your proposal cannot be kept against, so propose again from the page as it is.

**Cite the style lines you followed.** If you called `blueprint_style`, give `blueprint_present` a `followed` list of `{path, line}`: the lines of the chain it returned that you worked to, a few and not the whole style. The person's hand-back card lists each line's text with a link that opens it on the Design page, so they can see whether the style was used and argue with a specific line. Each entry must be a non-empty line of a page `blueprint_style` served you in this session, and the page must still say it; a line from a page you were never served, past a page's end, blank, or on a page that has changed since is refused with the entry and the reason, and nothing is handed back. A hand-back with no style involved (a terrain fix, a test run) cites nothing.

**Say in your wish what the style did not tell you.** After the hand-back, `blueprint_wish` is where a question about the place that the style left unanswered belongs: it tells the person which file to write next. Name what the style left you guessing, so the lines you cited and the lines you wished for are the two halves of one answer.

## Change

**Four tools, in this order.** `blueprint_list_operations` is the index of every operation: its name, one sentence of what it does and how it is undone — not its parameters. Search it with `query` — words such as `carve`, or a phrase such as `place a piece` — to find the one you mean. Then call `blueprint_preview_operation`, which runs that operation's own check and returns what would change while changing nothing. `blueprint_apply_operation` makes the change and records it in the operation log, returning the id you cite later. `blueprint_undo_operation` takes one change back by that id, and `dry_run` on either of the middle two previews without writing.

**Search first, then ask for the one operation's parameters.** The index answers what exists in a few hundred bytes a row and no schema at all, so a phrase you half-remember finds the operation before you have read any parameters. When you have the name, pass `operation` with it — `{"operation": "data_set"}` — and that one operation answers with each parameter (its name, whether it is required, its description) and one example call, a few hundred bytes. `operation` is the only call that returns parameters; a name that is not an operation is refused with the closest ones. Ask with `query` or with `operation`, not both.

**`placement_add` refuses to land on a piece unless you say so.** A piece whose footprint overlaps one already there is refused, naming both pieces, and nothing changes; add `replace: true` to replace it on purpose. The answer to a replacing add names what it replaced (id, kind, at, cell), and the person's hand-back card lists it as a replacement, so an add is never a silent loss. A person's click on the map still replaces what it lands on, because they see the piece go.

**Your own default is `dry_run: true` for a change to the map's shape.** A `map_set_settings`, a `map_create`, a `fill` or a `layout_accept` moves ground the person is standing on, so preview it before you apply it and say in your summary that you did. The tool's own `dry_run` defaults to false; it is your habit, not the tool's, that has to be safe.

**An operation that replaces values is destructive, not additive.** `blueprint_apply_operation` overwrites the fields it names, so an undo is the only way back. Take one when a proposal is uncertain: the log line is cheap and the person's map is not.

**An operation refused is an operation that changed nothing**, and the refusal names the field and the reason. Read it, fix the parameter, call again — do not reach for `blueprint_run_command` to do the same thing by a different door. That tool runs a registered editor command by its id, exactly as its keyboard shortcut would, and it is for what has no operation.

**Before you hand-write a project file, ask for its schema.** `blueprint_schema` returns one kind's JSON Schema (`kind` is a file kind's id: `map`, `library`, `kits` and the rest), generated from the type the reader reads, so it lists every field the file may have, each field's description, and which other file's value it names.

## When the person says wait

**View ▸ Pause agent writes refuses every write with one sentence.** The answer reads: the agent's writes are paused, so `<operation>` changed nothing; a person turned them off with View > Pause agent writes; turn that off to let the agent write again; previews still work. That is not an error to work around and not a reason to retry: a person asked for it. **Read it and wait**, keep planning with `blueprint_preview_operation` and `blueprint_state`, and tell them in one line what you would do when they unpause.

**Read `blueprint_state.agent_writes` before a write, not after one is refused.** Its two fields are `paused` and `refused`, and one sentence says both: `{"paused": true, "refused": 2}` means a person has the switch on and this pause has already turned two of your writes away. **Do not retry while `paused` is true** — the refusal is the person's answer, and a third call is you asking twice. A `refused` of 0 on a paused editor means the pause is new. `refused` counts one pause and goes back to 0 when the person turns the switch on again, so a number that fell is a fresh request rather than the old count forgotten. Previews are not writes and still answer; `blueprint_preview_operation` is how you keep planning.

## Show your work

**Let the editor show the change; do not frame it yourself.** Apply the operation and the view goes to it: the camera eases onto where the change can be seen, the pieces it touched are ringed for a moment, and the status line names it (`the Night Shift placed bed@2`). A change made on another door opens the Map first. **So do not call `blueprint_frame_view` after a change** — the editor has already done it, and a call of your own is a second camera move that fights the follow. It is still the tool for pointing at something you did not change: a piece the person asked about, a corner they cannot find.

**A still before and a still after.** `blueprint_capture_still` returns a picture of the editor as it is now — the world and the interface, because the editor draws both into one image — plus the state of the same moment and a fingerprint of the picture's bytes. Two stills with the same fingerprint are the same picture, so compare fingerprints rather than paths to tell whether the screen changed. Use `blueprint_snip` to cut one rectangle out of a still and look closer at it, and `blueprint_capture_sequence` when the point is the motion rather than the result: its first frame is taken before the operation you name and the later frames are what it did.

**An underground map needs `hide` before a still can show anything.** A map whose rooms are carved volume is a hill of solid rock with voids cut inside it, so a still from any outside angle is the rock's own surface and **not one of its rooms**. Pass `hide: ["terrain"]` to the still: the editor cuts the ground's outer skin away, draws the surfaces bounding the carved void instead — the floor, the walls, the vault, and the sides of the columns standing in them — lit from the side the camera is on rather than left as shadows, and takes the picture from the same camera, which is not moved. It is a view, so the map is not marked dirty and nothing joins the operation log, and what was hidden is put back after the picture unless you pass `restore: false`. The answer's `hid` says what the picture was taken with. Do this before you judge a room, because a check answering about the rock's outside is answering a different question.

**Check a carve list with `blueprint_volume_report`, not by eye.** Order is load-bearing on a volume: a carve removes whatever solid stands where it passes, **including an `Add` made earlier**, so a gallery carved after a dais can eat the dais without saying so. `blueprint_volume_report` answers the three questions that raises and nothing else does. Its `carves_that_cut_a_later_solid` names an `Add` a later `Carve` cuts through, with `overlapping_m` how deep the cut reaches, on the report's 0.25 m cell — so a cut thinner than one cell is not listed, and a depth it does report is a multiple of that cell. Its `components` split the void into connected regions, so a sealed room is one list of one, and `isolated` names a carve that reaches no region at all (one a later `Add` filled). And for each point you pass in `at` — `[[x, y, z]]` in map metres — it answers the ordered entries containing it and whether the result is solid, which is the ground truth for "is this floor air?", so you never sample the YAML by hand. **A crown vault is a component of one and is not an error**: it is a crypt's ceiling void, sealed on purpose. It is a read: no file written, the map not marked dirty, no log line.

## Check your work by asking

**Take one still of what you changed, ask the questions, then read the answers before your next operation.** Do it after every change the person will see, and before `blueprint_present`: a hand-back naming a fault you could have caught is one they must finish. `blueprint_decide` does the check in one call: pass `view: true` and the server takes the still itself, puts your questions to a decision model and returns a probability for each. To ask about a before-and-after pair without a second capture, give a still from `blueprint_capture_still` in `images`, by its `path` or its `fingerprint` (only stills are accepted, not other files). The answer names the `model` that answered (`model_source` says whether the endpoint `reported` it or it is the `configured` one), `where` it ran (`local`, or `remote` when the picture may have left the LAN) and its `latency_ms`.

**Ask only a question whose answer would change your next operation.** If the number would not change what you do, do not ask it: say it in the hand-back as an assumption. These cover nearly every change — is the thing asked for there, is its middle clear, is it the shape asked for, does anything float — plus one where the request names an amount or a kind. Each question is its own pass, so more costs time.

**A good question names something from the request**: a place, a kind, an amount, or what must stay visible. Prefer `noul` (yes or no, answered as P(yes)) and `choice` (named options, each with a probability) to `score`, whose number depends on the scale you wrote. State a `noul` as a statement, not a question: "the path to the shrine is visible and unblocked", so that a high number means what you hoped for. A named check such as `floating` is a call of its own, because `check` and `questions` are not given together; or state it as a `noul`.

**Example.** The person asks: "plant a dense pine forest on the north hill, and keep the path to the shrine clear". You grow it, then make one call, `blueprint_decide` with `view: true`: covers, the pine kind, how dense, the path, and grounded.

```
{"view": true,
 "state": "The person asked for a dense pine forest on the north hill, with the path to the shrine kept clear.",
 "questions": {
   "covers": {"type": "noul", "instructions": "The trees cover the north hill."},
   "kind": {"type": "choice", "instructions": "What most of the trees are.", "criteria": {"pine": "needles, conical crowns", "broadleaf": "round crowns", "mixed": "both in equal part"}},
   "canopy": {"type": "score", "instructions": "How dense the canopy is.", "criteria": ["sparse", "thin", "medium", "dense"]},
   "path": {"type": "noul", "instructions": "The path to the shrine is visible and unblocked."},
   "grounded": {"type": "noul", "instructions": "No tree floats above the ground."}}}
```

**Then act on the answers.** A low answer is a fault you have already seen: a `noul` under 0.5, a `choice` whose winning option is under 0.5, or a `score` in its lowest level says what you asked about probably did not come out the way you meant. Fix it, ask that same question again on a fresh still, and read the new number before your next operation. (In the run behind this revision, 14 trials answered under 0.5 and none fixed anything.) A low answer that does not clear after one retry is handed back with its number, so the person sees what you could not settle. The answer is advisory: it never blocks or undoes an operation, and it changes no map data.

## Hand back

**Every task ends with `blueprint_present`, or with `note_resolve` for a note.** A presentation is a title, one paragraph of summary, what the person specified, what you inferred, up to three places worth checking and the operation ids it covers. The editor shows it as a question — Keep, or Undo all — and this call returns at once: read their answer from `blueprint_state`'s presentation, where `kept` and `undone` say which they chose. A task that ends without one is a task the person cannot accept in one click.

**`held: true` means the person is mid-gesture and has not been asked yet.** The editor waits for a break rather than interrupting them: `blueprint_present` answers `held: true`, `blueprint_state`'s `presentation.held` says the same, and the question goes up on the first frame they are idle. **Wait** — do not present again, which is refused while one is held, and do not press anything on their behalf. Read `held: false` with an answer of `null` as *asked, unanswered*: that is when the person has the question in front of them.

**Say what you did not do.** An operation you previewed and did not apply, a note you left for them, a file that needs their hand: put it in the summary. The editor's status line and its toast are theirs; `blueprint_read_log` is the editor's own log file, read from disk, and it answers when the editor is not running at all — so it is where you look when something failed and `blueprint_state` did not say why.

**Three tools that are not part of a task.** `blueprint_open_project` opens a project folder in the running editor, from any screen including the Projects home, and is the first call when they name a project rather than a map. `blueprint_jobs_stop` asks a background job such as the palette's thumbnail bake to stop, and `blueprint_self_test` is Dark Factory's power-on self test, run once when its own terminal starts you: it reads the state, counts the operations, takes one picture and returns them.

**Two tools for the editor's own interface, not the project.** `blueprint_ui_style_inspect` names, for a point of `blueprint_capture_still`'s picture, the style sheet rules that made the editor's interface look the way it does there, each with its file and line: the editor reads that sheet live, so an edit to the named line is drawn at once. `blueprint_relaunch_editor` is only the editor development agent's: after `cargo build -p bevy_dark_factory` it relaunches the editor on the new build and restores your session there; any other agent is refused.

**A bug you cannot fix is filed, not described.** `blueprint_feedback_file_issue` takes the capture you already made and files it as a GitHub issue on the project's repository, with the still, the operations and the facts attached: say the title and what you saw, and it returns the issue's URL. Use it when a defect is in the editor rather than in what you were asked to build — a hand-back sentence about a bug nobody files is a bug nobody fixes.

## After a task: reflect

**Once you have handed back, look at what it cost.** After `blueprint_present`, or after `note_resolve` for a note, ask yourself one question: which single tool would most have made that easier? Then record the answer with `blueprint_wish` — exactly one wish, citing that hand-back. This is the one thing the person reading a finished result cannot see, and it is how the editor learns what it is missing.

**A wish is the hand-back's id plus four fields.** `after` names the hand-back the wish follows: `presentation` set to an id `blueprint_present` returned, such as `present-1`, or `note` set to an id you resolved, such as `n3` — exactly one of the two, because a wish citing both is a wish about two tasks. `task` is what the task was. `hardship` is what cost steps: where the work stalled, repeated itself, or needed a second call to learn what one call should have said. `tool` is the single tool, named and described in one sentence, 200 characters at most. `example_call` is a call to it, written out, 600 characters at most.

```text
{"after": {"presentation": "present-1"}, "task": "laid a wall of site/wall along the north edge", "hardship": "the index sent me to two operations before the one that places a run of wall, and the first apply was refused", "tool": "blueprint_list_operations returning the operation a plain-English phrase maps to, with the piece in the answer, so a placement is found by what it does rather than by its verb.", "example_call": "blueprint_list_operations {\"query\": \"place a run of wall\"}"}
```

**The hardship is the steps it cost, not a complaint.** *"Three calls to find the operation"* is something the person can act on. *"The tool list is unhelpful"* is not. Say what you did and what it would have been; the person files the wish as an issue only when it names a change someone can make.

**A wish is not a bug, and it is not a request for more permissions.** A tool that answered wrongly, or refused something it should have allowed, belongs in the hand-back's summary where the person can see it beside the result — not in a wish, which is about what is missing rather than what is broken. Asking for more permissions, a wider fence, or an editor write you were refused is also not a wish: say it in the hand-back and let the person decide.

**A wish is not a tool you already wished for in this session.** If you asked for it once, it is already queued and a second row is noise the person has to read and reject. Wish for a different tool, or make no wish.

**Then propose a lesson, if the task taught one.** A wish is about what the editor lacked; a lesson is about what the *work* taught, and it goes into this project's own guide so the next agent reads it before touching anything. Call `blueprint_lesson` with `after` (the same hand-back the wish cites), `lesson` — the one line the guide would gain, 280 characters at most and **with no newline, because a lesson is one line** — and `why`, also one line, under the same limit.

```text
{"after": {"presentation": "present-1"}, "lesson": "Measure the walls before placing a door: a door placed blind overlapped one.", "why": "the overlap was found by rendering, three calls after the placement"}
```

**Only the person writes the guide.** Your call queues the line as a row in the AGENT block; **Keep** appends it to `.dark_factory/AGENTS.md` under `## Lessons`, and **Discard** drops it. `blueprint_lesson` returns at once with the line it would add, and `blueprint_state.lessons` reports `waiting`, `kept` or `discarded` — do not poll for the answer. **A project with no guide is refused**, and the person creates one on the project page; say so in your hand-back rather than retrying.

**One lesson per hand-back, and a lesson is optional.** A second lesson citing the same hand-back is refused, as is a newline or a line past its limit — nothing is trimmed. If the task taught nothing the next agent needs, propose none: a filler line in someone's guide is worse than a gap.

**Wish and move on.** `blueprint_wish` returns as soon as the wish is queued — it does not wait for a person to read it, because they may be away and your turn may be the last one. Do not poll `blueprint_state` for its answer, and do not repeat the wish because nothing happened yet. **If nothing was hard, make no wish at all**: an empty wish costs the person a row to read and reject, and it teaches them that the queue is not worth reading.

## Working a note

A person leaves notes on the map (a rectangle, a picked piece, or a style area, with an instruction) and presses Send. **Each thing a note points at is an anchor with a role**: `change` is the thing to work, `like` is the model the person is matching. **A Like anchor is read, not written**: an operation of yours that touches one — moving a piece it names, writing on ground it covers — is refused, naming that anchor, and a question and its answer cannot lift that refusal. Any agent connected to this server can work a sent note; the editor holds no agent logic. If the project's `agent.yaml` names a command, Send also starts it once per Send (`version: 1`, `command: omp`, `model: claude-sonnet-5-5`, one field a line; `args` may use `{model}`, `{prompt}`, `{project}`; the default arguments are `-p --model {model} {prompt}`). With no `agent.yaml`, or no `command` in it, Send only queues the notes, and a hand-started agent works them the same way.

1. **List.** `blueprint_state` has a notes section: the sent and claimed notes with `id`, `holder` and `lease_until`. Pass `note=<id>` for a note's bundle: text, its `anchors` with their roles, area and margin, nearby pieces, the palette, the camera and earlier notes.
2. **Claim.** `note_claim` with your name as `agent` holds the note for a lease. `note_renew` keeps it while you work, `note_release` gives it back. A note another agent holds is refused.
3. **Work inside the fence.** Every write you make while you hold a note is checked against it, whether or not you name yourself: an operation that touches a `like` anchor, or one reaching outside the note's area plus one cell, is refused before anything is written. **A refusal that names pieces outside the note means the person can widen it**: the note's card offers Widen to those pieces, and the same write lands once they press it — so name what you need beside the note with `note_ask` and wait, rather than writing past it. `note_widen` is the person's verb and an agent's call is refused. Removing a piece a person placed is refused until you have asked with `note_ask` and the person has answered with `note_answer`. Capture a before and an after still with `blueprint_capture_still`. **Every write is also stamped with the note you hold**, so the editor knows which of its lines are this note's work without being told. With two notes held on one map the oldest claim is the one a write is fenced by and stamped with: the door carries no caller identity.
4. **Resolve.** `note_resolve` closes the note with a one-line `summary`, your `assumptions` and `captures` `[before, after]`. The operations the note ran are read from the log's stamps, so there is nothing to list and nothing to get wrong. The person then keeps the result or undoes the whole note in one step, which reopens it — and the person can **stop** the note at any point, keeping what was done so far for exactly that review.

Worked example: the person's note `n1` covers the ground from 0,0 to 6,6 in map metres ("tidy the wall"), and the agent `omp` works it. A second anchor — `{"subject": {"placement": "site/door@3"}, "role": "like"}` — would make that door the model to match, and no operation of yours may move it. Operations, one per line:

```json
{"operation": "note_add", "parameters": {"anchors": [{"subject": {"region": {"rect": [0, 0, 6, 6]}}, "role": "change"}], "text": "tidy the wall"}}
{"operation": "note_send", "parameters": {}}
{"operation": "note_claim", "parameters": {"id": "n1", "agent": "omp"}}
{"operation": "placement_add", "parameters": {"piece": "site/wall", "at": [0.5, 0.5]}}
{"operation": "note_resolve", "parameters": {"id": "n1", "agent": "omp", "summary": "added a wall", "captures": ["before.png", "after.png"], "assumptions": ["the wall belongs in the corner"]}}
```

The first two lines are the person's (the note box and Send); the rest are the agent's. `placement_add`'s piece and cell are the example's own: use pieces from `blueprint_list_pieces`.

