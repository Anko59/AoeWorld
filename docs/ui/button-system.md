# Button system

AoeWorld's controls use a recessed face, a narrow brass rim and parchment
lettering. Icon tiles take their face from the existing private Definitive
Edition interface atlas. Portraits and command art use the same atlas and the
existing SVG fallback. Text controls use a walnut face and cut metal bevel so
wide labels can grow without stretching the carved icon frame. The game loads
the atlas through its usual asset pack, and the CSS supplies the complete
frame when the pack is unavailable.

## Component

Use a native `<button>` so focus, keyboard activation and disabled semantics
work with the browser. Give it an explicit type and a visible label or an
accessible name. Put optional imported art or a decorative SVG before the
label. Mark decorative icons and redundant shortcut hints as hidden from
assistive technology. Use `aria-keyshortcuts` for the binding the game
actually handles.

| Variant | Use | Geometry in CSS pixels before HUD scaling |
| --- | --- | --- |
| Standard text | Panel, dialog and setup actions | 30 px minimum height, 10 px horizontal padding |
| Compact text | Tight HUD groups and secondary actions | 24 px minimum height, 6 px horizontal padding |
| Large text | Main menu choices and return to the match | 42 px minimum height, 16 px horizontal padding |
| Icon | Map, command grid, selection, and kingdom rails | Square where the slot permits it. Default 30 px. The grid or roster owns its cell size. |
| Toggle | Layers, pause, saved positions and tabs | Use the size appropriate to the group. Set state on the button with `aria-pressed` or `aria-selected`. |

Use `.button-large`, `.button-compact`, `.button-icon` and `.button-primary`
with [the shared stylesheet](../../web/interface/controls/buttons.css).
A dense existing surface may size its slots independently. Apply the primary
rim to the foremost action in a group. Keep the box stable as the face changes.

- Normal has a raised upper bevel and dark lower edge.
- Hover brightens the rim and face.
- Pressing pushes the face inward and darkens the top edge.
- A selected or toggled button has a warm inset rim. A mixed selection has a
  dashed rim. The map disclosure uses `aria-expanded` and opts into the same
  treatment.
- Disabled controls have dimmer faces and lettering and keep their slots.
- Keyboard focus has a two-pixel pale inset ring on every enabled variant.
- A `kbd` keycap can sit beside text or in the upper-right corner of an icon.
  Keep it clear of the queue count and trade badges.
- Button hints use the shared dark, brass-rimmed tooltip. Supply a short
  `title` with the action and binding where applicable. Research can also
  supply a longer description with its requirements. The tooltip stays near
  its anchor and clears on Escape, activation, scroll, or focus leaving.

## Placement

Anchor controls to their owning panel and group actions by what they affect.
Align controls on a common baseline or a fixed grid. Use 4–6 px within a group
and 8–14 px between groups where the panel permits. Group labels are
accessible names when the controls already identify themselves visually.

- **Top bar.** Idle finders share a group, game panels share a group, and the
  clock sits beside them. Disabled future panels drop out at the compact
  breakpoint. Idle finders keep their space while counts change.
- **Game menu.** Resume and pause sit together at the top. Save sits beside
  its name field. Settings and reconnect share a row above Quit. In diplomacy,
  close belongs to the heading and row actions stay with the player they affect.
- **Map.** Camera jumps, map scale, overlays and display each have an anchor.
  The native minimap uses the four pockets in the DE frame, with the clickable
  diamond clear. The fallback uses a two-column strip below the map. The whole
  map puts the same groups and its Close control in its footer.
- **Command card and selection.** Grid positions stay fixed across hover,
  disabled and batch states. Queue, garrison and selection portraits keep
  their density. The General's tabs, Steward and Vassal actions stay in their
  selection sections.
- **Kingdom view.** Tabs and view or layer controls align in rails. Orders stay
  in their drawers and map plaques remain anchored to their entities. Army
  ownership remains a colored lower edge.
- **Startup and tools.** Main choices fill the menu rail. Setup and saved game
  actions stay with their form or record. Tool pages share the brass frame,
  with their own workspace layouts.

## Original control inventory

The rows enumerate the controls by their render site. Repeated rows and
command contexts reuse the same slot or constructor.

| Surface | Controls | Previous treatment |
| --- | --- | --- |
| Top bar | Idle villagers, idle military, Objectives, Chat, Diplomacy, Menu | Translucent green rectangles, yellow idle highlight |
| Match menu and pause notice | Resume, Pause/Resume game, Save game, Settings, Quit, Reconnect | Stacked green gradient buttons, separate small reconnect, default pause notice button |
| Diplomacy | Close, send tribute, accept alliance, send request, accept and decline requests | Flat brown rectangles |
| Minimap and whole map | Town Center, primary unit, grid, carried loads, whole map, fullscreen, zoom reset, Close overview | Four circular sockets, three small overlaid chips, separate Close |
| Command card | Unit orders, formations and stances, construction pages and buildings, training and research, trade, garrison, conversions, and page navigation | Atlas-backed grid cells in native mode, green gradient squares in fallback |
| Selection and queues | Unit and group portraits, garrison occupants, queued entries, multi-queue pager, drop/eject relic | Blue-green tokens, brass native tokens, small default buttons |
| Selection special panels | Captain and Trainer tabs, train squad, dismiss idle villagers, Vassal development | Green fallback and separate native brass variants |
| Kingdom cockpit and docks | Drawer tabs and collapse, camera home, last alert, largest army, four view slots, map layer toggles | Stone atlas keys or plain dark cells |
| Kingdom drawer actions | Construction, research, training cells and count presets, destination, trade side, resource, lot and confirm | Dark tiles, pill chips, green confirm and separate segmented toggles |
| Kingdom map and activity | Army and Steward plaques, activity jumps, reveal skip | Colored map tokens, flat activity strips, floating skip |
| Intro, menu and setup | Skip intro, Single Player, Load Game, disabled Multiplayer/Campaign/Settings, map presets, locator view and zoom, Back, Start Game, loading Cancel and Back | Walnut slabs, plain link-like controls, separate pressed preset cards |
| Saved games | Resume and Delete per entry | Large slab and unframed text |
| Local tools | Reconnect, Previous, Next | Tool-specific blue controls |
