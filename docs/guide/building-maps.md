# Building maps

The Map workspace (`Cmd+2`, or `Ctrl+2` elsewhere) is where you lay pieces on the ground. A **piece** is one kit item you place. A **placement** is one piece on the map. A **stamp** is a composition laid down as one unit. A **composition** is a named group of pieces that you keep for reuse. This page covers the tasks you do on the Map. For the file formats, see [data files](data-files.md). For every key, see [keys](keys.md).

![The Map workspace's 3D view of the bedroom map: a sofa is armed from the PLACE list, R turns it a quarter turn, a click places it, X and a click remove it, and Ctrl+Z puts it back](../media/build-a-map.gif)

The clip shows the jobs below in one pass: arm a piece from the PLACE list, set its facing with `R` while it is armed, click to place, `X` and a click to remove, and Cmd+Z to undo (the clip was recorded on Linux, where the key is Ctrl+Z). The INSPECTOR on the left, outside the clip's frame, names each step: BRUSH and YAW for the armed piece, MAP for the count, LAST for the newest change, and the history list with who made each one.

## Place a piece and undo it

**Goal:** Put one piece on the ground and take it back.

A new map with nothing on it says **Place a piece from the library** over the viewport and offers **Open library**, which puts the keyboard in the PLACE list's filter, as `Cmd+F` does. The prompt goes the moment the map has a piece.

![The PLACE list is filtered to the sofa and the sofa armed, a click places it on the floor, and Ctrl+Z takes it back.](../media/place-and-undo.gif)

1. Pick a piece in the palette.
2. Click the ground where the piece goes.
3. Press `Cmd+Z` to take the placement back.
4. Press `Cmd+Shift+Z` to put it back.

**What you see:** The piece appears where you clicked. `Cmd+Z` takes it back, and `Cmd+Shift+Z` puts it back.

**If it goes wrong:** Hold `Alt` (Option on a Mac) while you click to place the piece exactly where the pointer is. Alt turns off grid snapping for that click.

**Or drag it.** Press on a piece's row in the PLACE list, move the pointer onto the map and let go: the piece is placed where you let go, snapped to the grid (hold `Alt` for the exact spot), at the facing the brush has now, as one step `Cmd+Z` takes back. A row that you only click, without moving six pixels, still arms the brush as before. Letting go over the PLACE list or another panel places nothing.

Or right-click the piece's row in the palette: its menu opens with Place, Mount on floor, Mount on wall, Mount on ceiling and Remove from the kit. Place is the row's own click. A mount is one line in the history, and a wall mount keeps the height the piece already has. Remove from the kit sends the piece back to the NOT IMPORTED shelf, and says which map places it when one does, and then leaves it in the library.

## Turn, tip and lift a piece

**Goal:** Rotate, tip or raise a piece you have already placed, or set the facing of the piece you are about to place.

1. To turn a placed piece, first put the brush down (`Esc`), so no piece is armed. Point at the piece.
2. Press `R` to turn it left, or `T` to turn it right, 15° a press. Hold the key to keep turning.
3. Press `Y` to tip it about x, or `U` to tip it about z, a quarter turn a press.
4. Press `V` to straighten it.
5. Press `]` to lift the piece, or `[` to lower it.

**What you see:** The piece turns, tips, or moves up or down in place.

**While a piece is armed,** `R`, `T`, `Y` and `U` turn and tip the armed piece instead (the INSPECTOR's YAW row shows its facing), so the next click places it already turned. A placed piece under the pointer is left alone.

## Find a piece in the outliner

**Goal:** Pick a piece out of a crowded map by name, without hunting for it in the viewport.

1. Choose **View ▸ Show outliner**. The OUTLINER section opens at the top of the INSPECTOR on the left (the row is ticked while it is there; choose it again to put it away). It lists everything on the map. Pieces are grouped by what they are (the first `kind` of their descriptor, or `other`), one row per piece named `<id> · <descriptor>`, and the map's **compositions**, **people**, **triggers** and **notes** are four groups of their own below them.
2. Type in its Find a piece box. Every word must appear in a row's words or its group's name, so `lamp` leaves the lamps under their group and hides everything else, and `Mara` leaves the people's group and that person. Clear the box to see the whole map again.
3. Click a row to select its piece. Ctrl-click or Shift-click selects several. Clicking a group selects nothing, and neither does a row for a composition, a person, a trigger or a note: they are not pieces, so there is nothing to select.

**What you see:** The piece is outlined in the viewport, the POSE block above shows its pose, and the row stays selected as you search. Selecting a piece in the viewport selects its row here too.

**A row's menu has two switches.** Right-click a piece's row (or focus it and press Shift+F10):

- **Pin** holds the piece where it is, for a generator to route around. It is the same write `O` makes on the piece under the cursor: one log line and one Cmd+Z. A pin carries a reason, and the editor asks for one — type it and press Enter, or press Esc to leave the piece unpinned. Choosing Pin on a piece that is already pinned unpins it at once, with no question.
- **Hide** takes the piece out of the viewport for this session, and choosing it again puts it back. A hide is **not saved**: opening the map again (or opening another one) shows every piece, because "this wall is invisible" is a fact about your view and not about the map.

**If it goes wrong:** A row that does not match the search is not in the tree, so it cannot be reached from there until the search is cleared. Hide is per session: it is not a map field, so a piece hidden here is drawn by the game.

## Leave a note for an agent, and edit its text on several lines

**Goal:** Point an agent at what you are looking at, and correct the note afterwards.

1. With the select tool (no tool in hand), hold **Option** (Alt elsewhere) and **click a piece** — the note box opens with that piece as the note's first anchor, a **Change**. **Option+Shift-click** a second piece to add it. **Click an anchor's chip** to flip it from Change (the thing to work) to **Like** (the model you are matching); the agent may read a Like and never writes it. **Option-drag on open ground** instead, and the rectangle you draw is one **Region** anchor.
2. Type the note. **Enter** saves it as a draft, **Shift+Enter** adds a line, **Esc** leaves it unsaved.
3. To send it, use the NOTES panel's **Send all drafts** in the INSPECTOR.

**What you see:** The note's **pill** stands at its ground, over the object it is about, with one glyph for the state: `D` drafted, `O` sent to an agent, `C` held (an agent is working it), `?` waiting on your answer and `R` resolved. It is a whole target, not a speck: 24 px at least. **Press it** and the note's **card** opens under it — the text, the agent's assumptions, its question with **Yes** and **No**, the before and after pictures, and the buttons that stand for that state (**Claim**, **Renew**, **Stop**, **Keep**, **Undo this note**). The card takes no focus of its own, the viewport underneath stays live, a press anywhere else closes it, and **Zen mode keeps both the pills and the card**. **Two notes on one piece** stand side by side there, one pill and a small gap apart, so neither covers the other and both cards can be reached. **A note whose work needs one more thing** than it points at gets the card's **Widen to N things**: a refused agent write names the pieces it overran, and that press adds exactly those as Change anchors, so the same write lands. An agent cannot widen a note itself — the scope you pointed at is yours to move. The change is one `note_add` in the log, and Cmd+Z takes it back.

To edit the text later: open the Map workspace's INSPECTOR and find **NOTES**. Every note is a row, with its buttons under it — **the rows are the index of the map's notes**, and a row's press frames the note's anchor and opens the same card there. Press **Edit**, type, and press Ctrl+Enter (Cmd+Enter on a Mac) or move to another field. The change is one `note_edit`, and Cmd+Z takes it back; text cleared away removes the note.

**If it goes wrong:** Moving to another field saves too, so press Edit again to change it once more. A refused edit (the note is gone from the map) says why on the status line and writes nothing.

## Tune a game's data in the DATA table

**Goal:** Change one number of a game's own tuning file, and see what you changed.

1. List the file in `assets/blueprint/data.yaml`, as the game's guide describes. Without that file the DATA section says `no data files registered (data.yaml)` and shows no table.
2. In the INSPECTOR, find **DATA**. Each leaf of each registered file is a row of the table: file, path and value. Click a column's title to sort by it.
3. Open a row with Enter or a double click. A text field opens over the value. Type the new value and press Enter.

**What you see:** The table shows the new value, the file holds it, and the log has one `data_set` line, which Cmd+Z takes back. A value the file's bounds refuse is not written; the status line says why.

**If it goes wrong:** The DATA field above the table still takes `<file> <path> <value>` and writes through the same `data_set`.

## Pick a tool from the toolbar

**Goal:** Arm Place, Move, Erase, Clone or Run without a key.

1. Click one of the five options at the left of the toolbar, under the menu bar.
2. The one that is armed is lit, whichever way it was armed (the toolbar or its key), and the light slides from the tool that was armed to the new one instead of changing in place.

**What you see:** The light lands on the new tool within a fraction of a second. With **Reduced motion** on (Settings) it lands at once, and nothing about the tool changes either way.

## Turn or lift several pieces at once

**Goal:** Give a few pieces the same facing, or the same lift, with one number.

1. Put the brush down (`Esc`), so no piece is armed.
2. Shift-click the first piece, then Shift-click each piece that should go with it. A Shift-click on a selected piece takes it out again. A click on a piece without Shift is still the one that carries it.
3. Find the POSE block at the top of the INSPECTOR. It shows the first piece's x, z, facing and lift. A field the selected pieces do not share reads a dash instead of a number.
4. Type a number in the yaw (facing) field, or the lift field, and press Return.

**What you see:** Every selected piece turns to that facing, or rises to that lift, and each keeps the way it was tipped. The history gets one step per group of pieces that faced alike before, and one undo (`Cmd+Z`) puts every piece back.

**If it goes wrong:** The x and z fields move one piece, so with several selected they do nothing: drag the pieces, or select one.

## Read what happened to one piece

**Goal:** see who changed a piece, why, and take one of those changes back.

1. Select the piece — a click on it, or a Shift-click to add it to the selection.
2. Under POSE, the INSPECTOR shows **HISTORY**: at most seven rows, newest first. Each says who made it — `human` for you, `agent` for a program — what the change did in the operation's own words, and the note it was written under when there was one.
3. **Look** frames what that row touched, the same way the Agent workspace's Look does. **Undo** takes that one change back through the log; a newer change that touched the same rows, cells or files refuses and says which changes to take back first.

**What you see:** The piece's whole morning as a short strip — a note written about it, the agent's work under that note, and your own later drag — and Undo on one row puts that row back with the rest left standing.

**If it goes wrong:** A row of a note's work can be taken back on its own even while the note's other pieces still stand, so a strip undoes one change and not a whole turn; **Undo this note** on the NOTES panel is the way to take a note's whole work back as one step. Nothing here changes a piece you did not select.

## Move a piece

**Goal:** Pick up a placed piece and set it down somewhere else.

1. Press `B` to move.
2. Drag the piece to the new spot.

**What you see:** The piece moves to the spot you set it down on.

## Remove pieces

**Goal:** Take a piece off the map.

1. Press `X` to enter removal mode.
2. Click the piece you want to remove.
3. Press `X` again to leave removal mode.

**What you see:** The piece comes off the map. `Cmd+Z` puts it back.

Or right-click the piece: its menu opens at the pointer with Turn left, Turn right, Tip about x, Tip about z, Lift, Lower and Remove. Each is the same act as its key, on that one piece, and each is one line in the history, so `Cmd+Z` takes it back. Move picks that piece up with the move tool, so the next click on the map puts it down (one move in the history); Note opens the note box on that piece with a Change anchor, the same box an Option-click opens, so you type it and Enter leaves the note.

## Clone and run

**Goal:** Copy a piece, or lay a line of the same piece.

1. Press `Shift+B` to clone.
2. Press `Shift+Cmd+B` to run a line of pieces.

**What you see:** The clone tool copies the piece you pick up. The run tool lays a line of the same piece.

## Keep a group as a composition

**Goal:** Save a set of pieces as a named composition you can stamp again later.

1. Select the set of pieces you want to keep.
2. Press `M` to keep the set as a composition.

**What you see:** The set is kept as a composition. Press `P` to open the composition picker, then `Enter` to arm a composition for the map.

## Fill an area

**Goal:** Fill an empty area with pieces in one step.

1. Press `F` and click an empty cell. The fill spreads across the empty cells connected to it.

**What you see:** The fill places pieces across the connected empty cells.

**If it goes wrong:** A fill stops at 4,096 cells, and the status line says so. A fill cannot start on a cell that already holds a piece. To carry on, fill again from another empty cell next to the stopped area.

## Generate a layout and keep it or throw it away

**Goal:** Ask the editor for a layout, look at it, and keep it or throw it away.

1. Press `G` to generate from the pieces the kit has learned. Press `Shift+G` to generate from the rules the kit declares. Press `Cmd+G` to generate from compositions.
2. Press `Enter` to keep the layout. Press `Esc` to throw it away.

**What you see:** The layout waits for your answer. Press `Enter` to keep it, or `Esc` to throw it away.

An agent can lay only part of the map: `layout_propose` takes an `area`, `[x0, z0, x1, z1]` in map metres (the same space as a placement's `at`), and lays only the cells whose centre is in it. The cells around the area stay as they are and the new layout joins them, and `layout_accept` replaces only the unpinned pieces in the area, so everything outside it stays where it was. An area that holds no cell of the map is refused, and so is one on a map the project's block rules lay. Only the area is solved. The pieces around it narrow what its edge cells may be, each edge cell taking what the rules let stand beside the piece it touches, so two old pieces that the rules would not set side by side do not refuse an area between them. An enclosure wish counts the area's own cells, and a wall on an edge cell's outward face closes it; a stamp of a symmetric tile at a turn the kit does not keep counts as the turn it equals.

## Pin a piece

**Goal:** Mark a piece you want to keep.

1. Point at the piece and press `O` to pin it. Press `O` on a pinned piece to unpin it.

**What you see:** The pin toggles on the piece.

## Undo and redo

**Goal:** Take back a change, or put it back.

1. Press `Cmd+Z` to take back the last change on the Map, whoever made it.
2. Press `Cmd+Shift+Z` to redo a change you took back.

**What you see:** Changes you make by hand and changes an agent makes through the editor share the same undo stack. `Cmd+Z` takes back an agent's change too.

## Snip a region for an agent

**Goal:** Send a region of the map to an agent, with a picture of it.

1. Press `Cmd+\` to arm the snip.
2. Drag a rectangle over the region you want, and type the line an agent should read.
3. Press Enter.

**What you see:** One note, not a snip and a note: a `note_add` draft on that map with one **Region** anchor (the rectangle you drew, in map metres) and the crop of the window inside it as the note's picture, written beside the notes file as `note-picture-<ms>.png`. Nothing goes under `target/loop/captures/snips/`. The agent reads the rectangle and the picture's path from the note's brief in `blueprint_state note=`; the picture is one file beside the note, not a second record. Press Send in the NOTES panel when you want the agent to start.

**If it goes wrong:** A rectangle not over the ground, or one too thin to be a picture, says so on the status line and writes nothing. A headless editor has no render world, so it refuses the snip rather than writing a note with no picture.

## Put a picture on the dream board

**Goal:** Keep a picture on the level's dream board, so you can say "like this" and an agent can name it back.

1. Drag a png, jpg, jpeg, webp or gif file onto the editor window. Or type `ref <path> <caption>` in the terrain field. The caption says what to take from the picture ("the fog's colour, not its density"), not what it shows, and an empty one is refused.
2. Say what to take from a dropped picture with `ref <path> <caption>` (a picture already on the board is re-captioned), and type `ref <path> remove` to take one off.

**What you see:** The status line says `added <path> to the board of design/levels/<map>`. A picture from outside the project is copied into that place's `board/` folder first; one already inside the project stays where it is. A dropped picture carries `(caption needed: ...)` until you say what to take from it. The pictures are kept in `design/levels/<map>/board/board.yaml`, and an agent reads them in `blueprint_state.board` and cites a picture by its path (`board picture <path>: <caption>`). `Cmd+Z` takes the change back and leaves the copied file. A file that is not an image, a different picture under a name `board/` already holds, or a restricted picture under `assets/` is refused and nothing changes.

## Draw a style area on the map

**Goal:** Name a rectangle of a level, such as a market square, so it can carry a style page of its own.

1. Type `area <name> <x0> <z0> <x1> <z1>` in the terrain field, with the corners in map metres (`area market -8 4 -2 10`). The name is letters, digits, `_` and `-`; it is the area's folder.
2. Choose **View ▸ Show style areas** to outline every area of the open map on its floor, with its name beside the outline. The outlines are off until you choose it, and showing them writes nothing.
3. Type `area <name> remove` to remove an area.

**What you see:** the status band's UNDER CURSOR line names the area the pointer is in (the smallest one that holds it), shown or not. The INSPECTOR's **Style** link opens the page of the area the pointer was last over, or the level's own page when it was over none, in the Design workspace. An area is a folder, `areas/<name>/` inside its level's folder under `design/` (`design/levels/<map>/areas/<name>/`), holding an `area.yaml` with its rectangle and its style pages. It belongs to the design tree and not to the map, so drawing one does not mark the map changed.

**If it goes wrong:** an area that overlaps another area of the level is refused and nothing changes (an overlap written by hand is listed as a problem of the design tree instead, as is an area outside the map's bounds). A removed area's pages are kept on disk. Each line is one log line and one undo step, the same as an agent's `design_area_set`, so `Cmd+Z` takes it back. [The game's style](agents.md#the-games-style) says how an agent reads the page of the area a point is in.

## Move the camera

**Goal:** Look at a different part of the map.

![The camera pans left and right over the bedroom as A and D are tapped.](../media/move-the-camera.gif)

1. Press `W`, `A`, `S` or `D` to pan.
2. Press `Q` or `E` to turn the view.

**What you see:** The camera moves and turns. It does not change the map.

## Frame the map

**Goal:** Bring the piece you are working on, or the whole map, into view.

![The view starts zoomed in on one corner of the bedroom map. Home brings the whole room into view.](../media/frame-the-map.gif)

1. Press `Home`.

**What you see:** `Home` frames the locked placement when there is one. If there is none, it frames the whole map. Framing moves the camera only, so it is not in the undo history.

## Watch and stop a background job

**Goal:** See what the editor is doing while it does it, and stop it if you do not want it.

![The status band counts "Baking previews 5 of 90", then 8: the palette's portraits. A click opens the job list with its Stop row, Stop ends the bake, and the band goes quiet and stays quiet.](../changelog/media/2026-11-03-jobs.png)

1. Open a project with a library. The editor bakes a portrait of every piece for the PLACE list, and the status band says so while it works.
2. Click the words in the band. A list opens with one row per job. An agent reads the same thing: `blueprint_state.jobs` answers the words the band draws, with each job's key and fraction.
3. Click a row to stop that job. An agent can make the same request with `blueprint_jobs_stop { "key": "thumbs" }`.

**What you see:** The band reads `Baking previews 3 of 40` and the number climbs. A piece whose bake was stopped keeps an empty tile rather than holding the whole library behind it. The band says nothing at all when no job is running, so a quiet band means quiet. Two jobs at once read as `Baking previews 3 of 40 +1`, and the list names every one.

**If it goes wrong:** Stopping the bake is not undoable, but it costs nothing either: importing a piece, or editing the library at all, asks the bake for the new pieces' portraits again.

