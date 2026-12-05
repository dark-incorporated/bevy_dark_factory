//! The status-line words of the editor. The text lives in `src/words/editor.yaml`; a word is named here
//! and required by `EditorPlugin::build`, so a missing or mis-placed placeholder refuses the load.

use crate::words::Word;

/// Status line: a fill starts from the map: put the pointer over the ground, then press F
pub(super) const FILL_NEEDS_GROUND: Word = Word("editor.fill_needs_ground");
/// Status line: nothing armed to fill with — pick a piece from the palette
pub(super) const FILL_NOTHING_ARMED: Word = Word("editor.fill_nothing_armed");
/// Status line: nothing under the cursor to target
pub(super) const TARGET_NOTHING_UNDER: Word = Word("editor.target_nothing_under");
/// Status line: nothing here to target
pub(super) const TARGET_NOTHING_HERE: Word = Word("editor.target_nothing_here");
/// Status line: targeting `{id}` ({step} of {total} here) — turn / tip / lift act on it, {chord} steps up, Esc releases
pub(super) const TARGETING: Word = Word("editor.targeting(id,step,total,chord)");
/// Status line: nothing here to move
pub(super) const NOTHING_HERE_TO_MOVE: Word = Word("editor.nothing_here_to_move");
/// Status line: {what} in hand — click to put it down, Esc to put it back
pub(super) const IN_HAND: Word = Word("editor.in_hand(what)");
/// Status line: `{id}` put back where it was
pub(super) const PUT_BACK_WHERE_IT_WAS: Word = Word("editor.put_back_where_it_was(id)");
/// Status line:  free
pub(super) const FREE_SUFFIX: Word = Word("editor.free_suffix");
/// Status line: moved {id} and {count} riding on it{how}
pub(super) const MOVED_RIDING: Word = Word("editor.moved_riding(id,count,how)");
/// Status line: moved {id}{how}
pub(super) const MOVED: Word = Word("editor.moved(id,how)");
/// Status line: moved `{id}` to ({x}, {y}){how}
pub(super) const MOVED_TO: Word = Word("editor.moved_to(id,x,y,how)");
/// Status line: nothing here to select
pub(super) const NOTHING_HERE_TO_SELECT: Word = Word("editor.nothing_here_to_select");
/// Status line: `{id}` is the primary of the selection already
pub(super) const ALREADY_PRIMARY: Word = Word("editor.already_primary(id)");
/// Status line: `{id}` selected — Shift-click more to add beside it, Esc releases
pub(super) const SELECTED_SHIFT_CLICK: Word = Word("editor.selected_shift_click(id)");
/// Status line: {n} pieces selected — Shift-click one again to leave, Esc releases
pub(super) const PIECES_SELECTED_SHIFT_CLICK: Word = Word("editor.pieces_selected_shift_click(n)");
/// Status line: nothing inside that box
pub(super) const NOTHING_INSIDE_BOX: Word = Word("editor.nothing_inside_box");
/// Status line: 1 piece selected — Shift-drag more to add beside it, Esc releases
pub(super) const ONE_PIECE_SELECTED_SHIFT_DRAG: Word = Word("editor.one_piece_selected_shift_drag");
/// Status line: {n} pieces selected — Shift-drag more to add beside it, Esc releases
pub(super) const PIECES_SELECTED_SHIFT_DRAG: Word = Word("editor.pieces_selected_shift_drag(n)");
/// Status line: not named — the set is still in hand
pub(super) const GROUP_NOT_NAMED: Word = Word("editor.group_not_named");
/// Status line: not kept — the set is still in hand
pub(super) const GROUP_NOT_KEPT: Word = Word("editor.group_not_kept");
/// Status line: nothing pinned
pub(super) const NOTHING_PINNED: Word = Word("editor.nothing_pinned");
/// Status line: name unchanged
pub(super) const NAME_UNCHANGED: Word = Word("editor.name_unchanged");
/// Status line: size unchanged
pub(super) const SIZE_UNCHANGED: Word = Word("editor.size_unchanged");
/// Status line: `{id}` redefined — armed, so the next click stamps it
pub(super) const REDEFINED_ARMED: Word = Word("editor.redefined_armed(id)");
/// Status line: `{id}` redefined — {stamps} stamp(s) here now expand to it, and read as STALE until re-recorded
pub(super) const REDEFINED_STALE: Word = Word("editor.redefined_stale(id,stamps)");
/// Status line: `{id}` kept — armed, so the next click stamps it
pub(super) const KEPT_ARMED: Word = Word("editor.kept_armed(id)");
/// Status line: nothing here to pin
pub(super) const NOTHING_HERE_TO_PIN: Word = Word("editor.nothing_here_to_pin");
/// Status line: why is {id} pinned? Enter to keep it, Esc to cancel
pub(super) const WHY_PINNED: Word = Word("editor.why_pinned(id)");
/// Status line: {id} straight again
pub(super) const STRAIGHT_AGAIN: Word = Word("editor.straight_again(id)");
/// Status line: already straight
pub(super) const ALREADY_STRAIGHT: Word = Word("editor.already_straight");
/// Status line: nothing here to straighten
pub(super) const NOTHING_HERE_TO_STRAIGHTEN: Word = Word("editor.nothing_here_to_straighten");
/// Status line: nothing here to turn
pub(super) const NOTHING_HERE_TO_TURN: Word = Word("editor.nothing_here_to_turn");
/// Status line: {id} now at {yaw} deg
pub(super) const TURNED_TO: Word = Word("editor.turned_to(id,yaw)");
/// Status line: {summary} — the game reads this map by name, so it needs the new one.
pub(super) const RENAME_RECEIPT: Word = Word("editor.rename_receipt(summary)");
/// Status line: a copy of {id} in hand — click to stamp it, Esc to put it away
pub(super) const COPY_IN_HAND: Word = Word("editor.copy_in_hand(id)");
/// Status line: {id} in hand — click to put it down, Esc to put it back
pub(super) const CARRY_IN_HAND: Word = Word("editor.carry_in_hand(id)");
/// Status line: {id} is no longer on the map
pub(super) const NO_LONGER_ON_MAP: Word = Word("editor.no_longer_on_map(id)");
/// Status line: nothing here to lift
pub(super) const NOTHING_HERE_TO_LIFT: Word = Word("editor.nothing_here_to_lift");
/// Status line: nothing here to tip
pub(super) const NOTHING_HERE_TO_TIP: Word = Word("editor.nothing_here_to_tip");
/// Status line: nothing to undo
pub(super) const NOTHING_TO_UNDO: Word = Word("editor.nothing_to_undo");
/// Status line: nothing to redo
pub(super) const NOTHING_TO_REDO: Word = Word("editor.nothing_to_redo");
/// Status line: nothing here to remove
pub(super) const NOTHING_HERE_TO_REMOVE: Word = Word("editor.nothing_here_to_remove");
/// Status line: undid {n} placement(s)
pub(super) const UNDID_PLACEMENTS: Word = Word("editor.undid_placements(n)");
/// Status line: restored {n} placement(s)
pub(super) const RESTORED_PLACEMENTS: Word = Word("editor.restored_placements(n)");
/// Status line: removed {n} placement(s) again
pub(super) const REMOVED_AGAIN: Word = Word("editor.removed_again(n)");
/// Status line: took back {n} stamp(s)
pub(super) const TOOK_BACK_STAMPS: Word = Word("editor.took_back_stamps(n)");
/// Status line: put {count} stamp(s) back
pub(super) const PUT_STAMPS_BACK: Word = Word("editor.put_stamps_back(count)");
/// Status line: `{id}` back at ({x}, {y})
pub(super) const STAMP_BACK_AT: Word = Word("editor.stamp_back_at(id,x,y)");
/// Status line: size back: {summary}
pub(super) const SIZE_BACK: Word = Word("editor.size_back(summary)");
/// Status line: took back `{line}`, which stood in the way
pub(super) const TOOK_BACK_BLOCKER: Word = Word("editor.took_back_blocker(line)");
/// Status line: finish or cancel the open note first (Enter saves, Esc cancels)
pub(super) const NOTE_FINISH_FIRST: Word = Word("editor.note_finish_first");
/// Status line: note: nothing picked
pub(super) const NOTE_NOTHING_PICKED: Word = Word("editor.note_nothing_picked");
/// Status line: note on {what}: Shift+{alt} another, a chip click flips Change/Like, type it, Enter saves, Esc cancels
pub(super) const NOTE_ON_SUBJECT: Word = Word("editor.note_on_subject(what,alt)");
/// Status line: note {id}: edit, Enter saves, an emptied note is removed, Esc leaves it
pub(super) const NOTE_EDIT: Word = Word("editor.note_edit(id)");
/// Status line: note on {w}x{h} cells ({rw} x {rh} m): Shift+{alt} clicks add a piece, a chip click flips Change/Like, type it, Enter saves, Esc cancels
pub(super) const NOTE_ON_CELLS: Word = Word("editor.note_on_cells(w,h,rw,rh,alt)");
/// Status line: note not saved
pub(super) const NOTE_NOT_SAVED: Word = Word("editor.note_not_saved");
/// Status line: note: {text}▏{auto} — Tab toggles auto, Enter saves, Esc cancels
pub(super) const NOTE_TYPING: Word = Word("editor.note_typing(text,auto)");
/// Status line: brush tipped — x {x}, z {z} quarter(s)
pub(super) const BRUSH_TIPPED: Word = Word("editor.brush_tipped(x,z)");
/// Status line: brush straight again
pub(super) const BRUSH_STRAIGHT_AGAIN: Word = Word("editor.brush_straight_again");
/// Status line: saved
pub(super) const SAVED: Word = Word("editor.saved");
/// Status line: staying on this map
pub(super) const STAYING_ON_THIS_MAP: Word = Word("editor.staying_on_this_map");
/// Status line: the {name} workspace
pub(super) const WORKSPACE_ENTERED: Word = Word("editor.workspace_entered(name)");
/// Status line: `{id}` selected — {chord} removes it
pub(super) const SELECTED_REMOVES: Word = Word("editor.selected_removes(id,chord)");
/// Status line: {axis} size: type a whole number of metres, Enter to keep it, Esc to leave it alone
pub(super) const SIZE_TYPE_PROMPT: Word = Word("editor.size_type_prompt(axis)");
/// Status line: nothing typed; the size is unchanged
pub(super) const SIZE_NOTHING_TYPED: Word = Word("editor.size_nothing_typed");
/// Status line: family setting: `<crate> <field> <value>`, Enter to write it, Esc to leave it alone
pub(super) const FAMILY_SETTING_PROMPT: Word = Word("editor.family_setting_prompt");
/// Status line: family setting unchanged
pub(super) const FAMILY_UNCHANGED: Word = Word("editor.family_unchanged");
/// Status line: {summary} — {said}
pub(super) const PREVIEW_SAID: Word = Word("editor.preview_said(summary,said)");
/// Status line: terrain stroke: `<raise|lower|smooth|flatten:H|noise:SEED:SCALE> <x> <z> <radius_m> <strength>`, Enter to sculpt, Esc to leave it
pub(super) const TERRAIN_STROKE_PROMPT: Word = Word("editor.terrain_stroke_prompt");
/// Status line: terrain unchanged
pub(super) const TERRAIN_UNCHANGED: Word = Word("editor.terrain_unchanged");
/// Status line: {summary}: {then}
pub(super) const SUMMARY_THEN: Word = Word("editor.summary_then(summary,then)");
/// Status line: crowd: `<from_x> <from_z> <to_x> <to_z> <walkers>`, Enter to run, Esc to leave it
pub(super) const CROWD_PROMPT: Word = Word("editor.crowd_prompt");
/// Status line: crowd preview left
pub(super) const CROWD_LEFT: Word = Word("editor.crowd_left");
/// Status line: data setting: `<file> <path> <value>`, Enter to write it, Esc to leave it alone
pub(super) const DATA_PROMPT: Word = Word("editor.data_prompt");
/// Status line: data setting unchanged
pub(super) const DATA_UNCHANGED: Word = Word("editor.data_unchanged");
/// Status line: Enter writes the trigger (`trigger <id> remove` deletes it), Esc leaves it alone
pub(super) const TRIGGER_PROMPT: Word = Word("editor.trigger_prompt");
/// Status line: editing note {id}: Enter adds a line, Ctrl+Enter saves
pub(super) const NOTE_EDIT_PROMPT: Word = Word("editor.note_edit_prompt(id)");
/// Status line: framed the {count} piece(s) operation {op} changed
pub(super) const FRAMED_OPERATION: Word = Word("editor.framed_operation(count,op)");
/// Status line: framed note {id} ({status})
pub(super) const FRAMED_NOTE: Word = Word("editor.framed_note(id,status)");
/// Status line: {summary} — Shift nudges at {step} m
pub(super) const CYCLE_GRID: Word = Word("editor.cycle_grid(summary,step)");
/// Status line: framed {what} ({w} x {d} m)
pub(super) const FRAMED: Word = Word("editor.framed(what,w,d)");
/// Status line: type a seed for the rule on `{map}` — Enter to set it, Esc to leave it alone
pub(super) const RULE_SEED_PROMPT: Word = Word("editor.rule_seed_prompt(map)");
/// Status line: seed unchanged
pub(super) const SEED_UNCHANGED: Word = Word("editor.seed_unchanged");
/// Status line: {summary}; seed {seed}
pub(super) const SUMMARY_SEED: Word = Word("editor.summary_seed(summary,seed)");
/// Status line: type a new name for `{map}` — Enter to keep it, Esc to leave it alone
pub(super) const RENAME_PROMPT: Word = Word("editor.rename_prompt(map)");
/// Status line: filled {count}{over}
pub(super) const FILLED: Word = Word("editor.filled(count,over)");
/// Status line: nothing armed to run with — pick a piece from the palette
pub(super) const NOTHING_ARMED_TO_RUN: Word = Word("editor.nothing_armed_to_run");
/// Status line: ran {n} piece(s) along the line
pub(super) const RAN: Word = Word("editor.ran(n)");
/// Status line: drag a box to take a copy of what is inside it
pub(super) const DRAG_BOX_TO_CLONE: Word = Word("editor.drag_box_to_clone");
/// Status line: nothing in that box to clone
pub(super) const NOTHING_IN_BOX_TO_CLONE: Word = Word("editor.nothing_in_box_to_clone");
/// Status line: {count} piece(s) in hand — click stamps the set, {turn_left}/{turn_right} turn it, {keep} keeps it as a composition, Esc puts it away
pub(super) const IN_HAND_COUNT: Word = Word("editor.in_hand_count(count,turn_left,turn_right,keep)");
/// Status line: stamped {what} — click again stamps another
pub(super) const STAMPED_WHAT: Word = Word("editor.stamped_what(what)");
/// Status line: {n} piece(s)
pub(super) const PIECES: Word = Word("editor.pieces(n)");
/// Status line: {n} stamp(s)
pub(super) const STAMPS: Word = Word("editor.stamps(n)");
/// Status line: {c} piece(s) and {t} stamp(s)
pub(super) const PIECES_AND_STAMPS: Word = Word("editor.pieces_and_stamps(c,t)");
/// Status line: {n} locked piece(s) in that box stayed — unlock them in the outliner to remove them by click
pub(super) const LOCKED_STAYED: Word = Word("editor.locked_stayed(n)");
/// Status line: removed {what} — {undo} puts them back
pub(super) const REMOVED: Word = Word("editor.removed(what,undo)");
/// Status line: {summary} — the whole stamp, not a piece of it. {undo} puts it back
pub(super) const STAMP_REMOVED: Word = Word("editor.stamp_removed(summary,undo)");
/// Status line: started the notes agent (pid {pid})
pub(super) const NOTES_AGENT_STARTED: Word = Word("editor.notes_agent_started(pid)");
/// Status line: `{id}` selected — {remove} removes it
pub(super) const PIECE_SELECTED: Word = Word("editor.piece_selected(id,remove)");
/// Status line: stamped `{of}` as {id}
pub(super) const STAMPED_AS: Word = Word("editor.stamped_as(of,id)");
/// Status line: editing `{id}`
pub(super) const EDITING_PIECE: Word = Word("editor.editing_piece(id)");
/// Status line: replaced {ticked} with {id}{how}
pub(super) const REPLACED_WITH: Word = Word("editor.replaced_with(ticked,id,how)");
/// Status line: placed {id} on {host}{how}
pub(super) const PLACED_ON: Word = Word("editor.placed_on(id,host,how)");
/// Status line: placed {id} at ({x}, {y}){how}
pub(super) const PLACED_AT: Word = Word("editor.placed_at(id,x,y,how)");
/// Status line: put back
pub(super) const PUT_BACK: Word = Word("editor.put_back");
/// Status line: set put away — the originals never moved
pub(super) const SET_PUT_AWAY: Word = Word("editor.set_put_away");
/// Status line: target released
pub(super) const TARGET_RELEASED: Word = Word("editor.target_released");
/// Status line: {what} off
pub(super) const OFF: Word = Word("editor.off(what)");
/// Status line: selection cleared
pub(super) const SELECTION_CLEARED: Word = Word("editor.selection_cleared");
/// Status line: name the composition — Enter to keep it, Esc to leave it alone
pub(super) const NAME_COMPOSITION: Word = Word("editor.name_composition");
/// Status line: nothing in hand to keep. {chord} drags a box round what should go in the composition first.
pub(super) const NOTHING_IN_HAND_TO_KEEP: Word = Word("editor.nothing_in_hand_to_keep(chord)");
/// Status line: set turned to {now} deg
pub(super) const SET_TURNED_TO: Word = Word("editor.set_turned_to(now)");
/// Status line: took back the step `{step}`
pub(super) const TOOK_BACK_STEP: Word = Word("editor.took_back_step(step)");
/// Status line: {n} placement(s)
pub(super) const PLACEMENTS: Word = Word("editor.placements(n)");
/// Status line: {n} placement(s) and {m} stamp(s)
pub(super) const PLACEMENTS_AND_STAMPS: Word = Word("editor.placements_and_stamps(n,m)");
/// Status line: agent: {operation}: {summary}
pub(super) const AGENT_RECEIPT: Word = Word("editor.agent_receipt(operation,summary)");
/// Status line on an anchor chip: {said}: Enter saves, Esc cancels
pub(super) const NOTE_SAID: Word = Word("editor.note_said(said)");

/// Every word the editor draws through Rust, for [`crate::words::WordsAppExt::require_words`].
pub(super) const REQUIRED: &[Word] = &[
    FILL_NEEDS_GROUND,
    FILL_NOTHING_ARMED,
    TARGET_NOTHING_UNDER,
    TARGET_NOTHING_HERE,
    TARGETING,
    NOTHING_HERE_TO_MOVE,
    IN_HAND,
    PUT_BACK_WHERE_IT_WAS,
    FREE_SUFFIX,
    MOVED_RIDING,
    MOVED,
    MOVED_TO,
    NOTHING_HERE_TO_SELECT,
    ALREADY_PRIMARY,
    SELECTED_SHIFT_CLICK,
    PIECES_SELECTED_SHIFT_CLICK,
    NOTHING_INSIDE_BOX,
    ONE_PIECE_SELECTED_SHIFT_DRAG,
    PIECES_SELECTED_SHIFT_DRAG,
    GROUP_NOT_NAMED,
    GROUP_NOT_KEPT,
    NOTHING_PINNED,
    NAME_UNCHANGED,
    SIZE_UNCHANGED,
    REDEFINED_ARMED,
    REDEFINED_STALE,
    KEPT_ARMED,
    NOTHING_HERE_TO_PIN,
    WHY_PINNED,
    STRAIGHT_AGAIN,
    ALREADY_STRAIGHT,
    NOTHING_HERE_TO_STRAIGHTEN,
    NOTHING_HERE_TO_TURN,
    TURNED_TO,
    RENAME_RECEIPT,
    COPY_IN_HAND,
    CARRY_IN_HAND,
    NO_LONGER_ON_MAP,
    NOTHING_HERE_TO_LIFT,
    NOTHING_HERE_TO_TIP,
    NOTHING_TO_UNDO,
    NOTHING_TO_REDO,
    NOTHING_HERE_TO_REMOVE,
    UNDID_PLACEMENTS,
    RESTORED_PLACEMENTS,
    REMOVED_AGAIN,
    TOOK_BACK_STAMPS,
    PUT_STAMPS_BACK,
    STAMP_BACK_AT,
    SIZE_BACK,
    TOOK_BACK_BLOCKER,
    NOTE_FINISH_FIRST,
    NOTE_NOTHING_PICKED,
    NOTE_ON_SUBJECT,
    NOTE_EDIT,
    NOTE_ON_CELLS,
    NOTE_NOT_SAVED,
    NOTE_TYPING,
    BRUSH_TIPPED,
    BRUSH_STRAIGHT_AGAIN,
    SAVED,
    STAYING_ON_THIS_MAP,
    WORKSPACE_ENTERED,
    SELECTED_REMOVES,
    SIZE_TYPE_PROMPT,
    SIZE_NOTHING_TYPED,
    FAMILY_SETTING_PROMPT,
    FAMILY_UNCHANGED,
    PREVIEW_SAID,
    TERRAIN_STROKE_PROMPT,
    TERRAIN_UNCHANGED,
    SUMMARY_THEN,
    CROWD_PROMPT,
    CROWD_LEFT,
    DATA_PROMPT,
    DATA_UNCHANGED,
    TRIGGER_PROMPT,
    NOTE_EDIT_PROMPT,
    FRAMED_OPERATION,
    FRAMED_NOTE,
    CYCLE_GRID,
    FRAMED,
    RULE_SEED_PROMPT,
    SEED_UNCHANGED,
    SUMMARY_SEED,
    RENAME_PROMPT,
    FILLED,
    NOTHING_ARMED_TO_RUN,
    RAN,
    DRAG_BOX_TO_CLONE,
    NOTHING_IN_BOX_TO_CLONE,
    IN_HAND_COUNT,
    STAMPED_WHAT,
    PIECES,
    STAMPS,
    PIECES_AND_STAMPS,
    LOCKED_STAYED,
    REMOVED,
    STAMP_REMOVED,
    NOTES_AGENT_STARTED,
    PIECE_SELECTED,
    STAMPED_AS,
    EDITING_PIECE,
    REPLACED_WITH,
    PLACED_ON,
    PLACED_AT,
    PUT_BACK,
    SET_PUT_AWAY,
    TARGET_RELEASED,
    OFF,
    SELECTION_CLEARED,
    NAME_COMPOSITION,
    NOTHING_IN_HAND_TO_KEEP,
    SET_TURNED_TO,
    TOOK_BACK_STEP,
    PLACEMENTS,
    PLACEMENTS_AND_STAMPS,
    AGENT_RECEIPT,
    NOTE_SAID,
];
