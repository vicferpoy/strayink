# Strayink

The picture comes first. The controls borrow two things from the mark, an open frame and a stroke.
The frame says where the action applies. The stroke says which thing you chose.

## Before adding a control

- Put it beside the thing it changes. Keep the picture in place while changing a tool.
- Give it a home when collapsed, disconnected, hidden, focused and interrupted.
- Make the first pen contact count, including the contact that dismisses a panel.
- Show a state once. Change the drawing of a control as well as its color.
- Spend words on privacy, setup, unfamiliar gestures and recovery.
- At rest, stop. A waiting user should see no pulse, spinner or idle tip.

## Materials

Logical points on the computer, CSS pixels on the tablet. Respect system scaling and safe areas.

| Role | Value | Use |
|---|---|---|
| Ground | #17181A | Main window, dark text on a light face |
| Canvas surround | #151619 | Unused space around the shared picture |
| Floating surface | #222427 | Bar, toolbar, panels, notices and menus |
| Hover | #333539 | One target under the pointer |
| Rule | #45484D | Between groups only, 1 thick |
| Paper | #F6F5F1 | Text, selected tool, focus, active tab stroke |
| Secondary | #BCBEC2 | Source detail, captions and hints |
| Hidden ink | #FFCC87 | Struck-out ink or hidden setting, dark glyph on light amber on tablet |
| Brand red | #E5484D | Logo and actual ink, including tool samples |

- A floating surface may have one static shadow, black 20%, y 8, blur 24, plus 1 px light edge at 12%.
- Keep the surface opaque on light and dark pictures. Only color fields interpolate colors.
- MuseoModerno variable throughout app-owned UI. Keep the font license with both files. Leave native menus to the OS.
- Use lockup-on-dark.svg, sized by its height: 28 in the window's header, 24 in More. Never typeset the name beside the mark. Tabs 19/26 at 550 in both states, tracking −0.4.
- Source 16/21 at 580, session source 18/24 at 575, scan line 17/26 at 530.
- Controls 14/20 at 530, prose 14/21 at 480, secondary 13/19 at 460. Minimum 13. Inputs 16.
- Reserve stable widths for changing numbers. Use tabular figures if present. Never stretch type.
- Space in 4s. Typical gaps 4, 8, 12, 16, 24 and 36. Group by proximity before adding a rule.
- Radius 4 on thumbs, 5 on source pictures, 7 on controls, 11 on floating surfaces. Pinned edges are square.
- Standard hit area 36 × 36 on computer, 44 × 44 on tablet. Compact computer controls may use 32.
- Icons are one set for both sides, in assets/icons, on a 24 grid: filled shapes from a 2 unit cut, with a round entry and one end that tapers or leaves on a diagonal. Shape previews are literal, in a round 1.95 line. Render at 16–21 on computer, 20–25 on tablet.
- A state changes the drawing. The stroke on the monitor is struck out when ink is hidden on the computer, and the outline’s frame when it is off. A waiting device has a broken rim, a connected one a home bar inside.
- Clear ink is the broom everywhere. Reserve the bin for deleting snapshots.
- Keep the logo intact. Use mark-small.svg through 24 physical px, mark.svg above. Never animate its paths.

## Shared controls

| Piece | Rules |
|---|---|
| Tabs | Plain nouns, 32 apart, 44 high. Underline the measured label with a gently tapered 4 px stroke. One selected tab in the focus order. Arrows wrap, Home and End reach the extremes. |
| Switch | The entire row acts, 56 high, or 48 among the rows of More. Track 40 × 22, radius 6. Dark 16 × 16 thumb inset 3. Off on left over #858A91, on at right over paper. On press widen inward 5. On release travel 18. Cancel restores the starting side. |
| Icon button | Transparent at rest, raised on fine hover, contract on press. Give every icon a verb or noun as its accessible name. Disabled 36%, skip in navigation. |
| Selection | One light tool face. Within a panel use one raised field and a 1.6 paper keyline. Current ink has a 2 ring and 3 gap. Source selection gets two opposite corners and a check. |
| Focus | Keyboard ring 2, offset 3 outside, inset 3 in a dense toolbar. Reverse on pale controls. Independent of selection. Return to the opener on dismissal. |
| Hint | After 480 ms stationary hover or visible keyboard focus. 13 on paper, 6 × 10 padding, gap 7. Flip at edges. Cancel on leave, press, typing or scroll. Never require hover to discover a critical consequence. |
| Menu | One floating surface, padding 6, rows at least 36 or 48 on tablet. Separate destructive items. Arrows, Enter, Escape. Outside press passes through. |
| Panel | One at a time, no scrim. Anchor to opener center and clamp to toolbar then safe viewport. Gap 9, padding 14. Scroll only if needed. Opener, outside contact or Escape closes. On a phone it is a sheet at the bottom instead. |
| Slider | 44 high target, 4 track, 13 × 20 paper handle. Fill up to the handle. Show value and unit at the end. Drag follows input exactly. Arrows step by one. |
| Notice | One plain rectangle, radius 7, 10 × 16 padding, centered 18 above safe bottom. Replace, never queue. 2.5 s, hidden ink 1.8 s. A sampling instruction lasts until used or canceled. Announce politely. |

## Computer

- Window 940 × 680 fitted to the display’s usable bounds, minimum 480 × 328. Side margins 36 (24 left and 12 right in the header below 820 wide). Brand and window actions stay in place. Below 820 wide or 640 high, Chooser and Session switch to a single scrolling column, and opening the snapshots line hides the underlying page until closed (via Snapshots, Escape, clicking below the prints, the bar’s Change or connect actions, the header’s device button, or when sharing stops or the last device disconnects on Session).
- Screen, Window, Region. Two screen columns, three window columns. Fit the entire picture and put names below. Below 820 wide or 640 high, keep the tabs fixed above and any active-source footer (capped to five scrolling lines) fixed below while privacy copy and one column of choices scroll between them, showing 144 × 81 source pictures beside their names or the Region illustration above Select region.
- Extend the scrolling viewport 14 on each side and give it matching internal padding. Corners need 9 and focus needs 5. Retain the 36 margin to the image. Never change scroll extent for hover, focus, selection or press.
- Keep changing type metrics out of the tab row. Reserve each numeric field. Lay out a moving picture in a separate layer above the scroll viewport.
- Name the exact source. On Windows and macOS, before choosing a window and while connecting or controlling it, say “Anything on top of this window is shared too.” On Linux Wayland, say “Your desktop asks which window to share.” before portal selection and “Only the chosen window is shared.” during a window session.
- On Linux, only native Wayland sessions offer sources (other sessions state that a Wayland desktop session is required). Replace thumbnail grids with a centered action that opens the desktop chooser, hiding the window during portal window selection so Strayink cannot be chosen and showing a movable, resizable verification view with Cancel during Screen and Region setup except while the region picker is open. Outside unsandboxed KDE Plasma 6.6+ Wayland, Screen and Region state that only window sharing is available. On unsandboxed KDE Plasma 6.6+ Wayland, Screen and Region explain the opt-in KWin script, that desktop previews can pause the picture, what can still appear in captures (external thumbnails, desktop menus and direct selection of a Strayink window) and how to share the presentation window in a call before the chooser button, and Region explains that the full screen is granted in the system dialog and cropped locally before sending. During a change from an active Linux screen or region, browsing tabs leaves the session and ink intact and the footer warns that opening the system chooser stops sharing and clears the ink even if canceled. When the last device disconnects on Linux, pause frame capture and keep the session and ink, leaving any active portal session and KWin script in place until Stop sharing or quit.
- On Linux Window sessions, omit the on-screen ink overlay, outline and bar, keep the main window open on connection, and omit Outline on screen. On all active Linux sessions, offer Show presentation window (Hide presentation window while open), opening a borderless Strayink presentation window (minimum 160 × 90, dragged by its content, resized from its edges and closed with Escape) showing the clean shared picture and live ink only while a device is connected.
- While changing, identify the still-shared source and warn about clearing ink. Cancel leaves it intact.
- A lost source stops sharing. Name it, announce the loss and offer the chooser again.
- Region selection shades the outside. Drag, move or resize with eight handles. Show dimensions, Cancel and Share. Esc cancels, Enter confirms.
- The chosen picture lands on the left. The QR code takes the right, with a four-module quiet zone. Below 820 wide or 640 high, Session scrolls one centered column (up to 500 wide) with a 96 × 54 source picture beside its name and Change above the privacy note, followed by pairing or the connected controls. While a device is connected in that compact layout (including while adding another device), Stop sharing stays fixed below the scroll area, and below 500 high the connected switches tighten to 36 high with tighter vertical gaps (also used during pairing below 333 high). The compact QR scales down to 152 as height tightens and adds Copy link beside Over USB.
- “On the same network, scan with your phone or tablet.” Over USB replaces the QR in place with Computer and Device copy rows and QR code (plus Done when adding a device, where Escape returns to the controls, or back to the QR code before first connection). In compact Session, pointer taps that open pairing or switch between QR and Over USB scroll the code or USB heading into view.
- The action to connect a device has an interrupted frame when waiting. On connection its frame closes, with a short home bar inside.
- On first connection retire the window and leave the folded bar unless the window’s line or viewer is open. In that case keep the window and update Session in place. Reopening keeps the picture and replaces setup with Ink on computer and Outline on screen.
- The hidden ink switch moves left and its label becomes warm. The QR view instead needs the struck-out monitor and “Ink hidden on this computer”.
- Group Clear ink and Add device on two equal 40 high buttons. Stop sharing owns the full row below.
- Closing a window leaves the app running. Minimize hides the window, bar and outline together, leaving only the icon by the clock (or minimizes to the taskbar without one). Only Quit Strayink ends the session and empties snapshots. Without an icon by the clock to bring it back, closing the window quits.
- A change of screen takes the focus along: to Change on a shared source, to the selected tab in the chooser. Never leave it to fall on Close.
- A source without a picture shows the icon of its kind in its place.

## The bar

- Attach to the top center of the shared screen’s usable bounds. Stay clear of system menus and notches.
- Folded, about 108 × 38. Mark opens Strayink, the monitor toggles computer ink, chevron expands.
- The monitor holds a short stroke, struck out when ink is hidden. If the last device leaves, replace the monitor with the broken rim and let it reopen pairing.
- Expanded, 56 high, or two stacked rows 88 high (74 high when vertical space is short for the open drawer) when the unfolded width is below 860. On each side reserve clamp(12, screen width / 32, 64). Keep the mark, monitor and chevron mounted through the fold.
- Left group moves the bar and changes source. Center has matching Ink and Outline switches, Clear ink and snapshot count. Right has Stop sharing, a horizontal minimize stroke and Fold. Below 1071 wide drop the Stop label. When stacked, keep source and bar actions on the top row and center Ink (or the waiting or lost device action), Outline, Clear ink and the snapshot count on the bottom row above the snapshots drawer.
- Elide the source before reducing targets. Expose the full name on hover. The monitor keeps working while folded.
- Drag mark or grip after 4 points. Follow without easing. Clamp to usable bounds. Snap flush within 10 of the top. Record the desired center and top separately from the clamped position.
- Hide removes bar, line and outline. Preserve the outline preference, sharing and ink. The clock-area icon restores the bar or the main window.
- When the last device is lost, not when it leaves, the broken rim turns hidden ink. Folded, a hint under the bar says “Connection lost” for 4 s. Unfolded, those words stand where the Ink switch was, and the window’s line under the QR code says it too. A device connecting, sharing stopping, or pressing it to pair ends it. A screen that turns off or an app switch is not a loss.
- A recording that keeps failing, or stays paused by a desktop preview for 3 s while a device is connected, says “Can’t capture the screen” in place of the source’s name in the bar and in a hint under the folded bar, and replaces Session’s privacy note with “Can’t capture the screen. Trying again…”, until a picture arrives or the last device disconnects.
- No invisible edge trigger. No polling, passive keyboard capture, hit areas in shadows or clicks replayed to another app.
- Bar, outline, line, hints and ink stay out of the clean stream. Exports add only the intended ink.

## Snapshots

- The button that opens the line owns it and its viewer. Only one host presents them. Retire the other presentation before switching hosts. Keep the snapshots and Undo shared.

### In the window

- Open between the fixed 76-high header and the current page. Use the same ground, no new surface. Keep the lockup, drag region, Minimize and Close window. Give the opener a paper face while open. Show the count once. Put “Kept until you quit”, Clear all, confirmation, Undo or new arrivals to its left, or on a second line inside the 76-high header below 820 wide. Omit a separate title and close button.
- With no snapshots, no connected device and no Undo, omit the window opener. Connected and empty, show the bare rope and “Tap Snapshot on your device.” After clearing, keep Undo and show “No snapshots”.
- Use the bar’s rail 40 higher, depth 219 or 236 with a scrollbar. Screws at 21 below the header, paper at 30 before sag, captions at 180. Let a rule inset 36 move with the page at the current depth. Clip the rail behind the header and the page.
- Move the tabs, privacy copy and source choices down together. Spend vertical gaps first, then scale only the pictures. Center the two screens around their 26 gap. Keep window choices scrollable, the footer fixed and every label at full size. Keep each tab’s position.
- Center both Session columns in the remaining height. Leave Change, the warning and the connection instructions or switches usable. Keep the QR at 208 where possible with its quiet zone intact. At 640 high with overflow allow 196, less if the hidden-ink or lost-connection line needs space.
- At full size, page input and outside clicks leave the window’s line open. Below 820 wide or 640 high, clicking below the prints closes it. Preserve it through source changes and connection when the page stays visible. Escape returns the photo, cancels confirmation, retracts the line, then follows the page’s normal order. Closing the window retires its line without opening the bar’s line.

### In the bar

- The bar’s Snapshots button opens and closes this part of the bar. Show the count once. Use aria-expanded. Click, tap, Enter or Space on the same target. Nothing at the screen edge.
- Keep one continuous surface. Extend 259 underneath the tools, or 276 with a scrollbar (240 and 254 when vertical space is short, allowing 48 for a desktop panel on Linux while keeping the bar draggable anywhere). Lift by the deficit on a low screen and restore the preferred top when closing.
- Let prints emerge directly from behind the tools. Move the entire rail from −148 to 0 with drawer depth, in addition to the rope motion. Never clip at the title row.
- Fade the title over the final 18 points as the end screws reach 61 below the tools (42 when vertical space is short). Fade captions and scrubber over the final 12.5% of drawer depth. Use smoothstep u²(3−2u) on clamped progress.

### In both hosts

- Keep the two end screws, hinged pegs, 3 paper rims, original proportions, 26 gaps and level time captions, to the second: several snapshots are often taken in a minute. Center short runs. In the bar, empty shows the bare rope and “Tap Snapshot on your device.”
- Oldest left, newest right. Open at the newest. Continuous bounded travel, no pages or wrap. Show a bottom scrollbar on overflow. Home and End jump, arrows move one.
- Fine hover or keyboard focus straightens and enlarges to 107.5% in 150, exposing Copy, Save as… and Delete snapshot. Three 34-wide buttons with 3 between fit the narrowest print. Tap the paper to open a fit viewer.
- Confirm Clear all inline. Undo restores one deletion or the cleared set. Preserve the reader’s place when a snapshot arrives away from the end.
- In the bar, Escape returns from viewer, cancels confirmation, then retracts the line. Outside press retracts. Leaving with the pointer alone does nothing.
- Shift+Delete asks to clear all, and again clears. Enter and Escape cancel, as the highlighted Cancel says. Undo lasts until the line closes.

### Mechanics

Use points, seconds, radians and positive y down. Clamp elapsed to 50 ms after speed adjustment. Carry the remainder across frames.

1. Step h = 1/120. For a spring (k,c), v += h(k(target − x) − cv), then x += hv. Retarget without resetting either state.
2. In the bar, open fraction p uses (550,43) toward 1 or, when folding, current drawer depth divided by open depth. Clamp presentation to [0,1]. Interpolate width from 108, height from 38, and retained control centers. Rotate chevron by πp. Fade secondary controls over the final 28% of progress, 8% when open width <945.
3. Drawer depth uses (390,32) to open and (530,43) to close. End anchors use (490,28), moving from −60 to 0 relative to y = 61 in the bar (42 when vertical space is short) or 21 in the window. In the window let u = clamp(depth / 219, 0, 1) and v be depth velocity. Translate the rail by (u−1)(112−τv), τ = .012 for positive v and .024 otherwise. Fade header actions with smoothstep over u = .35… .90, captions over .875…1 and the scrollbar over depth 219…236. The page follows depth directly.
4. Sample 17 equally spaced heights y[0…16] from x = 21 to width − 21. Start all at −60 with zero velocity. Set both ends to current anchor height. Index each peg by fractional horizontal position × 16, clamped.
5. Every interior knot gets load 1850. Each visible photo adds 6200m split linearly between its adjacent knots. Mass m = displayed width × height / 20000. Hover takes 40% of its load.
6. Approach scroll target by 1−exp(−h/.086). Large wheel steps ≥90 points count triple. Drag the rail or scrubber directly. Let X = clamp((bar Δx − scroll Δx)/h, ±2100) and Y = clamp(bar Δy/h, ±1650). Consume input once.
7. For i = 1…15 update v[i] += h(10800(y[i−1]+y[i+1]−2y[i])+load[i]−17v[i]) − .2Y. Only then advance all y[i] += hv[i]. Interpolate y and velocity W at each peg. Anchor velocity samples for W are zero.
8. Pivot 9 above the paper. Rest angle b in degrees cycles through −2.1, 1.9, −1.3, 1.5, −1.8, 2.2, −1.1, 1.7. Convert to radians.
9. Angular velocity ω += h(−235 sin(a)/m −11ω + clamp(.042X, ±22) + .72Wb). Add sign(b) × 1.35 on arrival of a new print, × .43 on hover entry. Clamp a + hω to ±.17 and store as a. Draw at b+a.
10. Delete immediately unloads the knots. Slip the paper 36 below its peg and fade the slot as the row closes, using (304.6,29.7) for both. Fade in the empty hint as the last print leaves. Undo reverses the fall and opens the gap. New input restarts the sleep clock. Keep all visible targets usable during travel. Suppress hover enlargement while dropping or scrolling.
11. After at least 5 steps since the last input, stop once the bar’s width error or the window’s depth error is under .125 at low speed. While the line is out, also wait until nothing is leaving, the scroll target, anchors, scrollbar and slides are within tolerance, visible prints hang within .0009 rad at under .018 rad/s, and every knot is within .05 of equilibrium at under 1 pt/s. Then settle exactly. Set angular offsets and velocities to zero. Set scroll to target. With ends at zero, solve the static difference equation by starting slope Σ(load[i] × (16−i))/(16×10800), subtracting load[i]/10800 after each knot. Stop requesting frames.
12. Reduced motion uses this same exact equilibrium immediately. Direct manipulation follows the pointer. No inertial tail.

### Photo viewer

- Use the shared display from the bar. From the window use only the workspace below y = 76. Keep the drag region, Minimize and Close window. Snapshots returns to the line. Fade the line’s header actions with the background and disable the underlying page. Recompute the target on resize and use the same local coordinates for the return.
- Take the chosen print’s presented center, size, angle, rim and hover scale, including rope travel and scroll. Leave the peg. Keep the slot in place and hide only its paper.
- Grow one copy to fit the picture inside margins 32 left and right, 30 top and 98 bottom. Preserve the aspect of the inked picture. Straighten to zero, remove the 3 rim, corners and shadow, and darken the background to #101113 together.
- Use the critical spring below at ω 24. Bring controls in last, rising 9 at ω 32 once darkness passes .76. Fully target them at .975. Fade them out first at ω 46.
- Next enters from the right, Previous from the left. Translate both planes by one viewport width + 16 at ω 29. Reuse an incoming or outgoing image on reversal.
- On exit use the current snapshot ID. Move its slot into full view first. If the background is already opaque, finish scrolling underneath it. Return from the displayed rectangle, including a zoomed and panned view, at ω 27.
- Keep aiming for the moving peg. Restore the paper and focus in the same frame the traveling image disappears. Add .54 rad/s in the rest angle’s direction. No automatic hover enlargement on landing.
- Escape or a background click reverses opening. Clicking the image or Enter reverses closing. Keep each property’s velocity. When deleting, show the next surviving ID or the preceding one at the end. With no survivor fade to 93% size and focus Undo.
- Reduced motion sets final positions, focus, darkness and visible controls immediately. Never animate return to a deleted ID.
- Dragging the picture out closes the viewer as the drag starts, with no flight back, so that it does not cover where the picture can be dropped.

## Tablet

- Keep the toolbar in its own strip above the canvas. Safe insets outside. Single row in wide landscape, two in portrait or through 980 wide. Through 1150 the single row is compact: 44 wide buttons, closer groups and one ink less.
- Preserve tool, color, history, visibility, capture and view groups. Reverse group order for the other hand. Keep focus in visual order.
- Fold to active tool and color, Undo, visibility and Freeze frame. Keep zoom reset when zoomed. Never resize the picture for a panel.
- Put Freeze frame beside visibility. On a phone it takes the place of one quick color. Show pause inside the open frame, then play on amber to resume. Disable it and the capture actions until a picture arrives.
- Keep ink on every tablet when hidden on the computer. Strike out the monitor’s stroke, use amber and briefly say “Ink hidden on computer”.
- Brushes 386 wide, Shapes 368, Color 862, Text 348, More 312. The opener provides the title. Keep brush names beside real stroke samples.
- Color is one surface. 15 × 11 contiguous cells, 44 square at full size, 7 × 6 on a phone. Keep the 11-tone neutral axis at right and a continuous saturation/value field beside it. Hue below the field. Put selected color, hex entry, six recent inks and sampler on one baseline.
- OKLCH hue columns 23, 46, 71, 97, 125, 151, 179, 202, 229, 254, 279, 306, 330, 350°. Lightness .955, .892, .829, .762, .691, .628, .55, .47, .384, .292, .212. Maximize sRGB chroma up to .245. Override row 6 column 1 with #E5484D.
- Neutral sRGB bytes 255, 226, 200, 174, 151, 129, 106, 84, 63, 39, 0. Keep distinct light and dark edges around selection.
- Tap or scrub with a captured pointer. Put a 66 wide sample away from the finger. Apply continuously, restore on cancellation. Arrows step. Enter accepts. Only drawing moves a color into recents. Three other recent inks stay in the wide toolbar.
- Snap switches on square, circle and 45° constraints. Keep “Or hold still at the end.” Point sampling reads the clean image.
- Copy and Snapshot keep the ink, so people can record a drawing step by step. Clearing is theirs. Update the count in place.
- More holds the mark, latency, handedness, full screen and, once a pen has been seen, the Draw with finger switch. A usable toolbar implies connection.
- On a phone, narrow or as short as one on its side, use two rows upright; on its side, one from 700 wide and two below. Undo and redo join the actions. Clear ink stands past their divider, with the capture actions, so a tap that misses Redo doesn’t clear. Collapse moves to More. Below 360 wide, the actions go under a rule below Undo, Redo and More, and on the narrowest phones tools and colors take a line each. Below 400 wide, and from 700 to 719 on its side, Full screen moves to More too, and Copy while the zoom button takes its place. Elsewhere More has Full screen only while zoom takes its place. Panels rise from the bottom, and the color grid has cells of about 44.
- On loss, disable input, dismiss panels and dim the last frame. Show the broken tablet, “Reconnecting…” and the recovery instruction. An expired QR needs a new scan.
- A note wraps where it is placed, at 32 em at most, and moves only as far as it takes to stay on the
  shared screen. For a new note, however its panel closes except with Cancel, the next pen tap places it. A pen on the
  picture with the panel open only closes it. A finger that draws does the same, and places it on
  lifting after a tap of under half a second, never with a pinch. A note lost with the connection returns to the field. On a
  phone too the panel stays in the upper half, where the keyboard doesn’t reach. On its side it has two
  rows: the field, then its size and the buttons.
- Place Select beside Text. On narrow screens give it a quick color's space. With a selection, replace
  the tool cluster with its actions and Done. Keep color, history and capture available. Single notes
  offer Edit text, Bold and Text background, plus size steps on wide screens. The size slider stays
  in the editor at every width. Double-tap a note with Text or Select to edit it even inside a group.
- Select a new note after placing it. Drag inside the frame to move, a corner to scale or the round
  handle to turn. Snap near multiples of 45°. Draw the frame with a light and a dark edge, dashed
  for several loose marks and solid for one mark or group. Keep handles local and out of snapshots.
- A pen contact removes panels, notices and their animations before sample zero.
- Until the device has shown a pen, one finger draws and two move the view. A finger’s tap that closes a panel draws nothing. From the first pen event, fingers only move the view, unless Draw with finger is on. A thumb resting beside the picture takes no part.
- Above a finger that drags a shape or samples a color, show what it hides. Near the top, put it beside the finger.

## Motion

Milliseconds. Settle = cubic-bezier(.2,0,0,1). A critical spring takes ω in radians/s. Preserve position and velocity on retargeting.
For elapsed t seconds, displacement d = x − target and b = v + ωd, use x′ = target + (d + bt) exp(−ωt) and v′ = (v − ωbt) exp(−ωt).

| Change | Geometry and time | Interruption |
|---|---|---|
| Button or switch press | Button scale .955 in 85, thumb width ×1.32 in 80, Settle | Release or cancel from the width reached. Commit only on activation. |
| Switch release | Thumb 18 in 220, track crossfade 160, Settle | Reverse the remaining distance. Never queue two toggles. |
| Tab | Stroke and incoming content move together at ω 34. Content moves 26 toward the chosen side. Prior pane leaves at ω 49. | Retarget the stroke. Old panes become inert immediately. |
| Source | Move one image at ω 28. Fade siblings out 125, details in 200 and setup in 240 Settle. | Return from the visible rectangle. Drop a vanished source immediately. |
| Connection | Window recedes 16 up to .97 in 160. Folded bar descends 14 in 260 Settle. | A reopen cancels the hide. A device that leaves swaps the monitor for the broken rim, warm if it was lost. |
| Bar | Use the open fraction and direct movement above. Keep one body. | Reverse at the current width and velocity. Maintain pointer capture. |
| Panel or menu | Scale .94 to 1 from the trigger, descend from 8 above, or rise from 8 below as a phone’s sheet, 220 Settle. Opacity 140. Exit 125. Menu alone travels 7 in 180. | Reverse from current transform. New trigger owns input immediately. Pen closes instantly. |
| Tool feedback | Ink icon 0.7 to 1 in 160. Caret turns 180° in 180. Toolbar descends 5 in 180 with type at full width. | Replace on input. Never animate the live picture. |
| Drawer, rope, peg and scroll | Integrate together using Mechanics. | Carry the current positions and velocities into the next input. |
| Color | Direct under pointer, no easing. | Cancel restores prior ink. A pen on the picture dismisses instantly. |
| Hint or notice | Hint fades in 90. Notice rises 5 in 140. Count rises 6 in 200. Settle. | Replace and restart expiry. No delayed exits. |

- Reduced motion lands immediately. Keep final selection, icon, count, focus and announcements. No scale, translation, rotation, sway or momentum.
- No loops. Never delay input for motion. Only animate transform and opacity on the tablet.

## Voice and exclusions

- English sentence case. Use ink, screen, window, region, pen, computer, toolbar and snapshot consistently.
- Any browser will do, a phone’s too. Say nothing about the device where the sentence works without it, “phone or tablet” where someone has to know what to pick up, and “device” elsewhere. Never “tablet” alone.
- Use verbs for actions. “Change”, “Add device”, “Clear ink”. Use short nouns for switches and tabs.
- Never repeat visible state in a heading, badge or hint. Give the action an accessible name and announce changes when needed.
- Never use a status dot, pill, glowing edge or numbered instructions. Draw the state into the control and keep the one instruction that matters.
- Never border every item. Separate groups with space and reserve marks for selection, focus and the shared boundary.
- Never use a decorative gradient, blur or red action button. Use a solid surface and let the pen supply the color.
