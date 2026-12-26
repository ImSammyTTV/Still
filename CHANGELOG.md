# Changelog

What changed in each version of Still. The newest is at the top. Each section becomes the notes of its release on
GitHub, so write for people using Still: what they'll notice, in plain words. Describe Still's own features only: never
name or compare with other apps or services.

## v1.2.67 — 2026-12-27

- **Capturing a window or the whole screen works again** (Mac). On macOS 26, v1.2.66 closed as soon as you captured a
  window, the whole screen or the previous area, or started a recording.

## v1.2.66 — 2026-12-22

- **Captures open right away** (Windows, Linux). The capture overlay waited almost a second before it appeared, then
  showed the screen as it had been, which looked like a freeze. It now opens as soon as it's ready, and pressing the
  shortcut twice no longer says a capture is already running.
- **A new logo and brighter colours** (Mac, Windows, Linux). Still has a colourful new icon in the Dock, the taskbar and
  the tray, and blue buttons and highlights in place of the grey, in light and dark mode.
- **The pointer never disappears** (Mac, Windows, Linux). Choosing a window keeps a real pointer on screen at all times,
  and on the Mac it has the right shape on every display.
- **Escape always gets you out** (Mac). It closes the capture overlay even if another app has taken the keyboard, and
  the overlay closes by itself when a display is unplugged or goes to sleep.
- **Keep capturing while a recording is saved** (Mac). Shortcuts used to do nothing until a finished recording was ready.
- **No more getting stuck** (Mac, Windows, Linux). A capture or recording that the system never answers is called off with
  a message, and two rare ways the whole app could lock up on Windows and Linux are fixed.
- **Copying is reliable** (Windows). A screenshot sometimes didn't reach the clipboard. If text or a colour can't be
  copied, Still now says so.
- **Recordings are safer** (Windows). Letting the computer sleep, a slow disk or a full one no longer costs you the
  recording.
- **Smoother video editor** (Windows, Linux). It no longer works flat out when the video is at its end, and very long
  exports don't fail in the last step.
- **Safer editing** (Mac, Windows, Linux). A label you're still typing is kept when you close the editor. On the Mac,
  dragging a big blur no longer uses gigabytes of memory, and large pictures are added and saved without a pause.
- **Tidier Floating Preview** (Windows, Linux). The Copy button's label no longer covers the button beside it.

## v1.2.65 — 2026-11-25

- **Record in HDR** (Mac). Turn on Record in HDR in Settings → Recording to keep the brightness and colour of an HDR
  display. HDR recordings use H.265. Copying or saving a recording keeps it in HDR; exports from the video editor are
  converted to standard range so they look right everywhere.

## v1.2.64 — 2026-11-24

- **Record at 120 fps** (Mac, Windows, Linux). Frame rate now goes up to 120 fps for smooth motion on 120 Hz
  displays. With H.264, recordings of a whole 4K screen are kept to about 60 fps, the most it can encode.
- **H.265 recording and export** (Mac, Windows). Choose H.265 under Video codec in Settings for files about 40%
  smaller, and 4K at the full 120 fps. On Windows, Still records H.264 instead, and says so, if the PC has no H.265
  encoder. H.264 stays the default because it plays everywhere.
- **Smoother exports** (Windows, Linux). Exports with edits now follow the recording's own frame rate instead of
  always coming out at 30 fps.

## v1.2.63 — 2026-11-23

- **Captions from Speech** (Windows, Linux). In the video editor's Text tab, one button writes down what's said in a
  recording and adds it as captions you can edit, move and export. Copy Transcript copies the words as plain text.
  It uses your own key from Settings → AI, and the recording's sound is sent only when you ask.
- **Hide desktop icons on Linux.** Settings now offers to hide desktop icons while capturing on GNOME, Xfce, MATE and
  Cinnamon. They come back as soon as the capture ends, even if Still closes unexpectedly.
- **Recorder help for Windows N** (Windows). Settings → Screen Recording shows which recorder is in use. When Windows'
  media features are missing, it explains why and opens Optional features so you can add the Media Feature Pack.

## v1.2.62 — 2026-11-23

- **Describe Image with ChatGPT** (Mac, Windows, Linux). Settings → AI now offers ChatGPT, using your own OpenAI API
  key. Each picture is billed to your OpenAI account, separately from a ChatGPT Plus subscription. Only the picture you
  describe is sent, and only to OpenAI.
- **Use your Claude plan, no key needed** (Mac, Windows, Linux). The AI page now points Claude Pro and Max members to
  Settings → Claude, where Claude can describe and search your captures on your own plan.
- **Add to Claude and Send to Claude find Claude Desktop** (Windows), however it was installed. Before, newer installs
  were reported as missing.
- **The Setup section leaves Settings → General** once the first-capture guide is done (Mac, Windows, Linux).

## v1.2.61 — 2026-11-22

- **Clipboard History on Windows and Linux.** Press Ctrl+Shift+V (or choose Clipboard History in the tray) to see what
  you've copied: text, pictures and files. Type to search, use the arrow keys or 1–9, and press Enter to put it back on
  the clipboard. Turn on "Paste automatically" in Settings → Clipboard to paste it straight into the app you were using
  (on Linux this needs an X11 session). Settings → Clipboard also sets how many items to keep and clears the history.
  Copies that password managers mark as private are never saved.
- **Report a Problem** (Mac, Windows, Linux). In the menu bar or tray menu, or Settings → About. Still saves a
  plain-text report to your Desktop with its version, your system and displays, your settings (without keys, folders
  or watermark text) and its recent log, then opens a page to describe what happened. Nothing is sent until you attach
  the file.
- Still now keeps a small log of what went wrong (failed captures and recordings, update problems, crashes) on your
  computer, so a report shows what led up to a problem. It never includes screenshots, clipboard contents or keys.

## v1.2.60 — 2026-11-17

A big bug-fixing release: more than 100 fixes across Mac, Windows and Linux.

**Capture**
- **The pointer no longer disappears when picking a window** (Windows, Linux). It stays visible until Still can draw its
  window-picking pointer where your mouse is, and the Timer and aspect menus show a normal pointer too.
- Screen (F) follows Text, Record and Scroll modes and waits for the timer; Timer Off works in every mode; Ctrl, Alt
  and ⌘ combinations no longer trigger the overlay's one-letter keys (Windows, Linux).
- Square and fixed-ratio areas keep their shape at the screen edge, Shift squares the area as soon as you press it, and
  dragging across the Capture Bar keeps following the pointer (Windows, Linux).
- Starting a new capture right after cancelling one no longer makes it vanish, and Escape always cancels (Windows, Linux).
- Full Screen captures the display the pointer is on, Capture Previous Area copes with a changed resolution, and
  scrolling captures no longer repeat the cursor (Mac).

**Recording**
- Quitting or updating during a recording saves it first (Windows, Linux).
- Stop and Cancel work right after the countdown; a resolution change no longer freezes the video; changing
  headphones or the default sound device no longer silences the rest; a recording that fails partway keeps everything
  up to that point and says why (Windows).
- Pause right after Resume works, a typed size records that size, window recordings keep cursor effects on the window
  as it moves, and a camera that can't restart no longer ends the recording (Mac).
- Exporting a trimmed video now works, and the recording controls no longer appear in full-screen recordings (Linux).

**Editors and History**
- History can no longer lose its list if its file can't be read, and saving edits, projects and settings can't leave
  half-written files (Windows, Linux).
- Closing an editor right after an edit or during a save keeps your latest changes (all platforms).
- Hide Private Info, Undo, step numbers, Auto Balance and Save for Size on very tall pictures all behave correctly.
- Video editor: Play after a cut-out ending, fades with background music, music under speech, Reset, and GIF speed
  are fixed.
- With JPEG as the image format, History keeps a lossless copy and makes the JPEG only when you save one out
  (Windows, Linux).

**Other**
- Check for Updates reports failed checks, automatic update settings apply at once, and a failed update says so (Mac,
  Windows, Linux).
- Describe Image no longer comes back empty on busy screenshots.
- Paste automatically works on keyboard layouts that move the V key (Mac); the tray icon is visible on light panels
  and Wayland desktops are recognised properly (Linux).

## v1.2.59 — 2026-11-17

- **Copying, saving and pinning from the image editor are smoother** (Windows, Linux). Copy, Save, Save As, Pin,
  dragging the picture out and Save for Size no longer pause Still on large screenshots.
- **Save Frame and Storyboard in the video editor are smoother** (Windows, Linux).
- **Recording uses less effort when Still records through its backup recorder** (Linux).

## v1.2.58 — 2026-11-16

The last of the smoothness work: places where Still could still pause.

- **Copy, Pin, Share and Save As no longer freeze the image editor** (Mac). They finish a moment later instead of
  locking the window, and dragging the picture out of the editor starts straight away.
- **Recording a large area no longer makes the computer stutter** (Windows), even at 60 frames a second.
- **Opening, importing and combining captures happen in the background** (Mac), as do window captures with a
  background and the right-click Services actions.
- **Long scrolling captures stay smooth** (Mac) however long they get.
- **Installing an update no longer freezes Still** while it's checked and unpacked (Mac).
- **Still starts faster** (Windows, Linux). Captures whose files were moved or deleted leave History just after start.
- **Undo after many crops or resizes** (Mac) goes back through the last 8 different pictures, so memory stays in check.

## v1.2.57 — 2026-11-15

More smoothness: the rest of the places where Still could freeze or stutter.

- **Smoother video editor** (Mac, Windows, Linux). Playing, scrubbing and dragging the trim handles no longer make the
  whole editor stutter, and a trim drag is one step to undo. Long recordings open without a pause.
- **Tighten Pauses, Speed Up Waits and music** (Mac, Windows, Linux) listen to the recording without freezing the
  editor or using a lot of memory.
- **Smoother image editor** (Mac, Windows, Linux). Moving the Background sliders and drawing over large screenshots no
  longer lags, and one slider drag is one step to undo. A custom background picture no longer slows down saving and
  undo.
- **Copying and saving are quicker** (Mac, Windows, Linux). On Windows, copying a picture no longer keeps other apps
  waiting for the clipboard.
- **Finishing a recording is quicker** (Windows, Linux), even for long ones.
- **History cleanup happens in the background** (Mac) when you keep captures for a set number of days.

## v1.2.56 — 2026-11-14

- **The timer now waits for you to choose** (Mac, Windows, Linux). Click Timer on the Capture Bar (or press T): it
  reads "Timer 5 s". Drag the area or click the window you want; the overlay steps aside and the countdown runs, then
  that area is captured from the live screen, with any menu or hover you opened in the meantime. With an area already
  waiting, the countdown starts straight away. Press T again to turn the timer off.
- **Adjusting the area before capturing is now off by default** (Mac, Windows, Linux). Letting go of the mouse
  captures straight away again. To keep the box on screen to move and resize first, turn on Settings → Screenshots →
  "Adjust the area before capturing".

## v1.2.55 — 2026-11-14

A release about smoothness: places where Still could freeze, stutter or get stuck.

- **Window selection no longer freezes the pointer** (Mac). Moving over a browser or other app in window mode used to
  pause while Still worked out the window's parts. That now happens in the background.
- **Shortcuts can't get stuck** (Mac). If macOS doesn't hand over the screen (it can happen after waking from sleep),
  Still now gives up after a few seconds and says so, instead of quietly ignoring every shortcut until it's restarted.
  A scrolling capture that can't start no longer causes the same problem.
- **No more hidden alerts behind the capture overlay** (Mac). Messages and the update prompt wait until the capture is
  over.
- **Saving in the editor no longer freezes it** (Mac). Save and Done work in the background on big screenshots; Done
  closes the window once it's saved. Drawing is smoother too.
- **Recording never stays stuck on "Saving…"** (Mac). If macOS doesn't finish the file, Still keeps what was recorded
  and lets you carry on.
- **Escape always closes the capture overlay** (Windows, Linux). Cancelling while the overlay was still opening could
  leave a frozen picture over the screen. Escape now works from the moment it appears.
- **The capture shortcut responds straight away** (Windows, Linux). Saving, copying, exporting, file dialogs and
  stopping a recording no longer hold up the capture overlay or other windows.
- **Smoother capture overlay** (Windows, Linux). No more hitch just after it opens.
- **Exporting a video no longer freezes the app** (Windows, Linux).
- **Smoother drawing in the editor** (Windows, Linux). Changes are saved after a short pause, never in the middle of a
  stroke, and Copy, Save and Pin don't lock up the window.
- **History stays smooth while you edit** (Windows, Linux), and moving a pinned screenshot is smoother.

## v1.2.54 — 2026-11-13

- **Image watermark** (Mac, Windows, Linux). Settings → Screenshots → Watermark now has a Type: choose **Image** and pick
  a logo of your own. It's sized from the picture, placed in the corner you choose, at the opacity you choose. A PNG with
  a transparent background looks best.
- **Fixed: Stop recording** (Mac). The Stop and Pause buttons on the recording bar now work on the first click. Drag
  the dot or the timer to move the bar.
- **Describe Image keeps trying when the service is busy** (Mac, Windows, Linux). If the AI service is overloaded,
  Still waits and tries again, then tries a lighter model, and only then says to try again in a minute.

## v1.2.53 — 2026-11-12

- **Adjust the area before capturing** (Mac, Windows, Linux). After you drag out an area, the box stays on screen. Move
  the pointer inside it and it becomes a hand: drag to move the box. Drag an edge or corner to resize it. Click
  **Capture** under the box, press Return, or double-click inside to take it; Esc cancels. Prefer capturing the moment
  you let go? Turn off Settings → Screenshots → **Adjust the area before capturing**.
- **Cloud upload removed** (Mac, Windows, Linux). Upload and Copy Link, automatic upload, share-link QR codes and the
  Still Cloud server are gone. To keep captures in the cloud, set Still's save folder to a folder your own cloud
  storage syncs. **Share…** still uses your computer's share menu.
- **Describe Image keys** now live in Settings → **AI**.
- **Mac:** Remember last selection is now off by default, as on Windows and Linux.

## v1.2.52 — 2026-11-12

- **Save for Size** (Mac, Windows, Linux). Save a capture square or as it is, at a chosen width, under a chosen file
  size, for example a 500 × 500 profile picture under 500 KB. Still lowers the quality first, then the size, until it
  fits. Find it on the Floating Preview, in History's right-click menu, and in the editor (⇧⌘E / Ctrl+Shift+E).
- **Move a selection while dragging** (Mac, Windows, Linux). Hold Space mid-drag to move the box without changing its
  size; let go of Space to keep resizing.

## v1.2.51 — 2026-11-11

- **Windows and Linux:** fixed the pointer and screen freezing when the capture screen opens, on large or
  high-resolution displays.

## v1.2.50 — 2026-11-10

- **Mac, two displays:** the Capture Bar follows the pointer onto whichever display it's on, and **Screen** asks
  which display to capture or record. Record Screen's full-screen button lists each display by name.
- **Mac:** clicking Still in the Dock opens the Capture Bar. Right-click the Dock icon for Capture Bar, Record Screen,
  Capture History and Settings.

## v1.2.49 — 2026-11-09

- **Capture just the page inside a window** (Mac, Windows, Linux). Hold Space over a window and scroll down: the
  highlight moves from the whole window to the page inside it, without the tabs and toolbar. Scroll up for the whole
  window again.

## v1.2.48 — 2026-11-08

- **One-click AI assistant setup** (Mac, Windows). Settings has a button that installs Still as an extension in an AI
  assistant's desktop app, so it can take and find your captures. No settings to copy; the by-hand setup is still there.
- **Welcome window closes itself** (Mac, Windows, Linux). After your first capture, setup is marked done and the
  welcome window closes, leaving your capture and its preview on screen.

## v1.2.47 — 2026-11-08

- **New Mac app icon** (Mac). The icon now fills its whole square, so newer macOS no longer shrinks it onto a grey
  tile.

## v1.2.46 — 2026-11-07

- **Smarter magnifier** (Mac, Windows, Linux). When choosing an area, the magnifier grows as you zoom in and shrinks
  as you zoom out, and moves to whichever side has room so it never sits under the pointer. Your zoom is remembered.
- **Capture Bar icons match** (Windows and Linux). The Capture Bar uses the same icons, in the same order, as on Mac,
  and the magnifier steps aside when you move over the bar.

## v1.2.45 — 2026-11-07

- Behind-the-scenes improvements to reliability and updates.

## v1.2.44 — 2026-11-07

- **Tidier update card** (Mac, Windows, Linux). Fixed the download progress and buttons spilling out of the update
  card; progress now shows as a strip along its bottom edge.

## v1.2.43 — 2026-11-07

- Behind-the-scenes improvements to reliability and updates.

## v1.2.42 — 2026-11-07

- **AI assistant features** (Mac, Windows, Linux). Describe Image writes a short description of a screenshot using an
  AI service with your own key; it's copied and History's search finds it. Send a screenshot to an AI assistant
  from History, or turn on a setting that lets AI assistants take, find and share your captures.
- **Find Similar in a Folder** (Mac, Windows, Linux). Right-click a screenshot in History and pick a folder; Still
  lists the pictures there that look like it, closest first.
- **Callouts that move** (Mac, Windows, Linux). Arrows, boxes and spotlights in the video editor get keyframes to
  follow something moving, plus fade and strength. On Mac you can also drag or click on the video to aim a zoom.
- **Deleting is undoable** (Windows and Linux). Deleting a capture from History moves it to the Recycle Bin or
  Trash. Setting names and places now match across platforms.
- **Quieter updates** (Windows). Updates install silently inside the update card; Still closes for a few seconds
  and reopens.
- **Step-by-step shortcut guide** (Mac). Show Me How opens Keyboard settings with a small guide beside them for
  turning off the system's ⇧⌘4 shortcut, and closes itself once it's done.

## v1.2.40 — 2026-11-07

- **Place captions anywhere** (Mac, Windows, Linux). Drag a text caption to any spot on the video instead of only top,
  middle or bottom.
- **Reliable recording** (Windows). Fixed recordings showing a "Choose what to share" picker and then failing to
  save. Still always uses its own recorder now, and the setting that caused this is gone.

## v1.2.39 — 2026-11-06

- **Solid windows** (Mac). The editors, main window, History and floating previews are no longer see-through.
- **Fixes** (Mac, Windows, Linux). Fixed Show Last Link as QR Code showing nothing; it now also works after Still
  restarts, and on Mac explains when there's no link yet.

## v1.2.38 — 2026-11-06

- **Fuller app icon** (Windows and Linux). The icon now fills its square, so Still no longer looks smaller than the
  apps beside it.
- **Fixes** (Windows). Fixed choosing an area sometimes doing nothing, leaving the screen looking frozen.

## v1.2.37 — 2026-11-06

- **Instant video preview** (Mac). Changes to the look of a video, like cursor, blurs, callouts, text, zooms and
  shadow, show in the preview straight away instead of after you stop dragging.
- **Fixes** (Mac). Fixed dragging blurs, callouts and blur bars not actually moving them, and fixed the video
  editor's panel buttons covering the preview.

## v1.2.36 — 2026-11-06

- **Better video blurs** (Mac, Windows, Linux). Drag a blur's corners on the video to resize or move it, retime it
  from its bar on the timeline, add keyframes so it follows something moving, and set its fade and strength.
- **Drag callouts on the video** (Mac, Windows, Linux). Picked boxes, spotlights and arrows show handles you can drag.
- **Faster Capture Bar** (Mac, Windows, Linux). The capture overlay opens noticeably quicker, up to about four times
  faster on large screens.

## v1.2.35 — 2026-11-06

- **Fixes** (Windows and Linux). Fixed recordings made with the system web engine sometimes ending with "No video was
  captured"; Still now switches format and keeps recording, and says what to do if it still can't.

## v1.2.34 — 2026-11-03

- **Smoother capture overlay** (Windows and Linux). Fixed a black flash when the capture overlay opens and the pointer
  lagging when moving the mouse quickly.

## v1.2.33 — 2026-11-02

- **Find Similar** (Mac, Windows, Linux). Right-click a screenshot in History to see others that look like it,
  closest first.
- **Search the Web for This Image** (Mac, Windows, Linux). Copies the screenshot and opens an image search page;
  nothing is uploaded until you paste it there.

## v1.2.32 — 2026-11-02

- **Crop to Size** (Mac, Windows, Linux). Pick a common social media size and the crop locks to that shape, then
  scales to exactly that many pixels. Still warns when the picture has to be enlarged.
- **Same words and menus everywhere** (Mac, Windows, Linux). Labels, settings and tray or menu bar items now use the
  same names and order on every platform, and the Mac menu gains Timed Capture.
- **Camera bubble** (Mac, Windows, Linux). Fixed the camera bubble showing nothing on Mac. On Windows and Linux, the
  recording bar now shows why the camera or microphone couldn't start.

## v1.2.31 — 2026-11-02

- **Clipboard History menu length** (Mac). Choose how many recent items the menu shows; older ones move into an
  "Older" submenu.
- **Fixes** (Mac). Fixed Recording Settings being hard to read in light mode.
## v1.2.30 — 2026-11-02

- **QR code menu icon** (Mac, Windows, Linux). "Show Last Link as QR Code" in the menu bar and tray now has its own QR
  code icon.

## v1.2.29 — 2026-11-01

- **Clearer error messages** (Mac, Windows, Linux). On Windows and Linux, common problems like a full disk, a folder
  Still can't write to, a moved or deleted file, or a recording with no sound now come with a plain explanation of
  what to do. In History on all platforms, a capture whose file is gone shows "File moved or deleted" instead of a
  blank picture.
- **Same names and shortcuts everywhere** (Mac, Windows, Linux). The Mac video editor now uses the same names as
  Windows and Linux ("Auto Zoom", "Add Text", "Add Chapter", "Export Video…"), and its shortcuts Z, T, A, B and M work
  from any panel. On Windows and Linux the numbered-marker tool is now "Step" and the Sound tab is "Music".
- **Smoother, snappier windows** (Windows and Linux). Buttons, menus, sheets and panels move more smoothly, and
  "Reduce motion" still turns it all off. Notifications stay up long enough to read longer messages, and windows,
  History and the editors open faster.

## v1.2.28 — 2026-11-01

- **Speed Up Waits** (Mac, Windows, Linux). The video editor finds stretches of four seconds or more where nothing
  much happens on screen and nobody speaks, such as a progress bar or a page loading, and fast-forwards them.
- **Find Chapters** (Mac, Windows, Linux). The video editor spots big changes on screen, like a new page or slide,
  and marks a chapter at each one, named from the largest text on screen.

## v1.2.27 — 2026-11-01

- **Fast-Forward** (Mac, Windows, Linux). Press S in the video editor to play a dull stretch at 2x, 4x or 8x. The
  finished video shows the rate in a badge, and chapters, storyboards, music and GIFs follow the shorter length.
- **Undo and Redo in the video editor** (Windows and Linux). Use Ctrl+Z and Ctrl+Shift+Z (or Ctrl+Y); each step
  says what it changed.

## v1.2.26 — 2026-11-01

- **Tidier video editor** (Windows and Linux). Tools now sit behind tabs (Trim, Zoom, Text, Callouts, Blur,
  Chapters, Sound, Ends, Cursor) instead of nine stacked rows, and each tab shows how many items it holds. Empty
  lanes hide, and GIF settings move into their own Export GIF sheet.

## v1.2.25 — 2026-11-01

- **Save Frame** (Mac, Windows, Linux). Press F in the video editor to add the current frame to History and copy it,
  with your background, blurs, captions and callouts included.
- **Storyboard** (Mac, Windows, Linux). Make one picture of the whole video: a grid of frames, each labelled with its
  time, or one per chapter with its name. It's added to History and opens in the image editor.

## v1.2.24 — 2026-11-01

- **Callouts in videos** (Mac, Windows, Linux). Add an arrow, a box or a spotlight that dims everything else, in one
  of five colours. Point at Clicks adds an arrow at each click on recordings where Still noted them.
- **Background music** (Mac, Windows, Linux). Add a music track under the whole video, with its own volume. It dips
  automatically whenever someone speaks, so the voice stays clear.
- **Chapters** (Mac, Windows, Linux). Press M to mark and name chapters, then Copy Chapters to get a timed list ready
  to paste into a video description, matched to the finished video.

## v1.2.23 — 2026-11-01

- **Blur in videos** (Mac, Windows, Linux). Press B to blur part of the video for a stretch of time. Find Private Info
  blurs email addresses, card numbers, keys, IP addresses and phone numbers it finds in the current frame.
- **Tighten Pauses** (Mac, Windows, Linux). One button trims every silence longer than a second down to a short beat,
  without clipping speech. Each pause becomes a normal cut you can put back.
- **Opening and closing** (Mac, Windows, Linux). Choose Fade or Rise for how a video starts and ends, each end set
  on its own.
- **Text captions** (Mac, Windows, Linux). Press T to add a title, step or note over the video, at the top, middle or
  bottom, in three sizes.

## v1.2.22 — 2026-11-01

- **Cut out the middle** (Mac, Windows, Linux). Press X at the start and end of a stretch to remove it from a
  recording. Cuts show on the trim bar and one click puts a cut back.
- **Export size and quality** (Mac, Windows, Linux). Export Video now lets you pick a size, from Original down to
  480p, and a quality, and shows roughly how big the file will be.
- **Export speed** (Mac, Windows, Linux). Export a video at 1.25x, 1.5x, 2x or 3x, with the voice kept at its normal
  pitch.
- **Pick several zooms** (Mac, Windows, Linux). Cmd- or Ctrl-click zooms on the timeline to select several and
  remove them together.
- **Frosted menus** (Windows and Linux). Right-click and popup menus now have a frosted background, so they're easier
  to read.

## v1.2.21 — 2026-11-01

- **Hide Private Info and Blur All Text** (Mac, Windows, Linux). One button in the image editor covers email
  addresses, card numbers, keys, IP addresses and phone numbers, or blurs every line of text. One undo brings it back.
- **Emoji stamps and Measure** (Mac, Windows, Linux). Stamp (E) drops one of sixteen emoji onto a picture. Measure
  (D) draws a line that shows its length in pixels.
- **Watermark** (Mac, Windows, Linux). Add your own text, like a name or "Draft", to pictures you copy, save or share
  from the editor, in a corner or the centre. A button leaves it off any single picture.
- **History upgrades** (Mac, Windows, Linux). Star captures and filter by Starred, and join several screenshots side
  by side or top to bottom. Windows and Linux can now clear out old captures automatically, keeping starred ones.
- **Copy link as Markdown or HTML** (Mac, Windows, Linux). Choose in Settings how share links are copied: as a plain
  link, Markdown or HTML.
- **Capture improvements** (Mac, Windows, Linux). Drag the Still mark to move the Capture Bar out of the way, and
  timed captures now show a large on-screen countdown you can click to cancel.

## v1.2.20 — 2026-11-01

- **Links as QR codes** (Mac, Windows, Linux). Show any shared link as a QR code from History or the menu bar and
  tray, to open it on your phone.
- **File name patterns** (Mac, Windows, Linux). Choose how new captures are named, using the type, date, time,
  number and size, with a live preview as you type.
- **Loupe** (Mac, Windows, Linux). A new editor tool (M) that shows a small detail enlarged in a round lens.
- **Grab colours while capturing** (Mac, Windows, Linux). The magnifier shows the colour under the crosshair; press C
  to copy it. Recently picked colours show up in the editor.
- **Open images in Still** (Windows and Linux). Open, copy text from or pin PNG and JPEG files from outside Still. On
  Windows these appear in the right-click menu; on Linux Still shows under Open With.
- **Dot cursor** (Windows). Recordings made with cursor effects can show the pointer as a soft white dot.

## v1.2.19 — 2026-10-31

- **Empty Trash and Delete Forever** (Still Cloud). Trashed captures can now be deleted for good, one at a time or
  all at once, freeing their space. Both ask before deleting.

## v1.2.18 — 2026-10-31

- **Cursor effects** (Windows). Turn on cursor effects to have the video editor draw the pointer, so you can show or
  hide it, change its size and smooth its movement.

## v1.2.17 — 2026-10-31

- **Bitrate presets** (Windows and Linux). Save a custom recording bitrate under a name and pick it later from the
  Quality list.
- **Auto Scroll** (Windows and Linux). Scrolling capture can now scroll for you and stops by itself at the end of
  the page.

## v1.2.16 — 2026-10-31

- **Sideways scrolling capture** (Windows and Linux). Scrolling capture now follows pages that scroll sideways, with
  nothing to set.
- **Your own picture as a video background** (Windows and Linux). Use any image as the background behind a recording.
- **Custom recording bitrate** (Windows and Linux). Set an exact bitrate for recordings, from 1 to 100 Mbps.

## v1.2.15 — 2026-10-31

- **Zooms and click rings** (Windows and Linux). Still now notes where you click while recording. The video editor
  can add zooms by hand or automatically around your clicks, and show fading rings where you clicked.

## v1.2.14 — 2026-10-31

- **Video editor remembers trims** (Windows and Linux). Trim points are kept and restored when you open a recording
  again.
- **Video backgrounds** (Windows and Linux). Add gradients, padding, rounded corners and a shadow around recordings,
  in video and GIF exports.
- **Recording quality** (Windows and Linux). Choose High, Balanced or Smaller File in Settings.

## v1.2.13 — 2026-10-31

- **Record sound** (Windows). Still's own recorder now records the computer's sound and your microphone. If one is
  missing, Still says which and keeps recording without it.
- **Clearer recording errors** (Windows). If Still's own recorder can't start, it now tells you why instead of
  quietly switching to the system picker.
## v1.2.12 — 2026-10-31

- **Still records the screen itself on Windows** (Windows). Recording no longer asks you to pick a screen every time, and
  the "sharing your screen" bar no longer shows up in whole-screen recordings. The recording controls stay out of the
  video too.
- **Choose how to record** (Windows). Settings → Recording → Record with lets you pick the older recording method
  instead. Still also switches to it on its own if its recorder can't start, and for now it is still used when you
  record the microphone or computer sound.

## v1.2.11 — 2026-10-31

- **Recordings are saved as you go** (Windows, Linux). Video is written to disk while you record, so stopping a long
  recording is quick and can no longer leave the controls stuck on "Saving…".
- **Recordings are kept when something goes wrong** (Windows, Linux). If the controls stop responding, Still ends the
  recording after a few seconds and keeps what was recorded. Pressing Stop again while a save has stalled also keeps the
  video.
- **No more silent failures** (Windows, Linux). If a recording can't be saved, Still tells you why instead of closing
  without a word. If MP4 doesn't work on your computer, Still switches to WebM and says so.
- **Stop shortcut shown** (Windows, Linux). The Stop button's tooltip names the shortcut that starts and stops a
  recording, so you can stop even when a full-screen app hides the controls.

## v1.2.10 — 2026-10-31

- **Keyboard works in the capture overlay on Windows** (Windows). Escape, Enter and the arrow keys now reach the
  selection instead of the app you were using, and Escape always cancels a capture.
- **More accurate scrolling capture** (Mac). Long pages of text no longer get joined in the wrong place. If a frame
  doesn't match, Still refuses it so you can scroll back.
- **Matching aspect ratio icon** (Windows, Linux). The Capture Bar's aspect ratio button now uses the same icon as on
  Mac.

## v1.2.9 — 2026-10-31

- **Zoom the magnifier** (Mac, Windows, Linux). While selecting an area, scroll up or down to zoom the magnifier from
  2x to 16x. Windows and Linux remember your choice.
- **Recording upgrades** (Windows, Linux). Add a camera bubble, show your clicks and keystrokes, and stop from the
  tray, which shows the running time. A new video editor lets you trim with drag handles and Set In / Set Out, and you
  can export as a GIF.
- **More capture tools** (Windows, Linux). Capture the previous area again, scrolling capture, QR codes read along with
  copied text, and an option to hide desktop icons while capturing (Windows).
- **Editor additions** (Windows, Linux). Arrow and text styles, curved arrows, resize, rotate and flip, and images you
  can drop onto a capture and move around. The text box now fits its text.
- **Upload to your own cloud storage** (Mac, Windows). Uploads can be saved into a Still folder in your synced cloud
  drive. This is a synced save rather than a share link, and Still says so.
- **Faster and smoother** (Mac, Windows, Linux). Captures start sooner, thumbnails appear in Capture History and the
  Floating Preview, and capture shortcuts work while the Mac menu bar menu is open. The setup guide now leaves Settings
  once you finish it and can be reopened from General (Windows, Linux).

## v1.2.8 — 2026-10-31

- **Share to your own cloud storage** (Mac, Windows, Linux). Settings → Cloud lets you choose a cloud storage account
  as the Upload destination. Files go into a Still folder, the link is copied, and your sign-in stays on your device.
- **New Still logo** (Mac, Windows, Linux). A new app icon, with matching menu bar and tray icons, also used in About,
  Settings, the Capture Bar and Still Cloud.
- **Easier to read in dark mode** (Mac, Windows, Linux). Buttons and labels on the accent colour, placeholders and small
  text now have enough contrast.
- **Settings search** (Mac, Windows, Linux). The search box is easier to see and can be cleared.

## v1.2.7 — 2026-10-31

- **Fixed capture keys and window recording** (Mac, Windows, Linux). Fixed keyboard controls during a capture and
  recording a single window.
- **Design polish** (Mac, Windows, Linux). Finished the new graphite look, smoother navigation in Settings and clearer
  states for buttons and controls.
- **Still Cloud refresh**. The sharing site now matches the app, with a cleaner header and empty state.

## v1.2.6 — 2026-10-30

- **A modern new look** (Mac, Windows, Linux). The system font everywhere, rounded cards and buttons, a graphite accent,
  a space grey dark mode and translucent glass windows on Mac and Windows.
- **Redesigned Settings** (Mac, Windows, Linux). Settings now has a sidebar with icon tiles, and on Mac it also has
  search and grouped lists.
- **Saves to Documents/Still** (Mac, Windows, Linux). Captures are saved to a Still folder in Documents by default.
- **New menu bar and tray icon** (Mac, Windows, Linux). A plain viewfinder icon in white or black to match your system.
- **Fixed** Capture History cards collapsing on Windows (Windows).

## v1.2.5 — 2026-10-30

- **Redesigned update card** (Windows, Linux). A clearer header, version and notes, a progress bar while downloading,
  and errors shown in place. The new app icon also appears in Settings and About.

## v1.2.4 — 2026-10-30

- **One manual update needed** (Windows, Linux). Updates are now signed with a new key. If you have v1.2.3 or earlier,
  install v1.2.4 by hand once; updates are automatic again after that.
- **Right-click actions for images** (Mac). Right-click an image in a file window or another app to open it in Still,
  copy its text, or pin it above your windows.
- **New ripple app icon and Capture Bar at the bottom** (Mac, Windows, Linux). Still has a new icon, and the Capture Bar
  now sits at the bottom of the screen by default.
- **Safer with your data** (Mac, Windows, Linux). If a recording or capture can't be saved, it is kept (on the Desktop
  if needed) instead of lost; a damaged history is rebuilt from your files; save errors are shown instead of "Saved";
  and the editor saves before it closes. Temporary screen grabs are kept private and deleted when done.
- **Privacy and security** (Mac, Windows, Linux). Links that start a full-screen capture now ask first, typing in
  password fields is never shown in the keystroke overlay, the Cloud token is kept private and skipped by clipboard
  history, and updates are checked more strictly before installing.
- **Fixes:** imported images keep their correct rotation; exporting a video over an existing file no longer deletes it
  on failure; pausing no longer stacks recording controls; the capture overlay stays up if you switch apps; window
  picking works after changing display scaling (Windows, Linux).

## v1.2.3 — 2026-10-29

- **Clipboard history** (Mac). Press ⇧⌘V to bring back things you copied earlier.
- **Capture open menus and pop-ups** (Mac). Hold Space while selecting to pick an open menu or pop-up.
- **Pasting works right after a capture** (Mac). Still hands focus back to the app you were using, so ⌘V lands there.

## v1.2.2 — 2026-10-29

- **Mac recording works again** (Mac). Recording with no area chosen records your current display directly, instead of
  getting stuck waiting for a picker that never appeared.
- **Stop from the menu bar** (Mac). While recording, the menu bar icon becomes a stop button with a timer.
- **New trim bar in the video editor** (Mac). Drag handles on the film strip to trim, with Set In / Set Out (I / O) at
  the playhead and Reset.
- **Capture Still's own windows, menus and pop-ups** (Mac). New options, on by default, let you capture Settings, the
  editor and History, and pick menus and other pop-ups with hold-Space.
- **Setup guide for your first capture** (Mac, Windows, Linux). Still walks you through setting up your first capture
  and shows the real reason when a capture fails.
- **Fixes:** Space, Escape, Enter and the arrow keys work in the capture overlay again (Mac); the Export button is
  readable again (Mac); the Capture Bar is back to a slim pill along the top (Mac, Windows, Linux).

## v1.2.1 — 2026-10-26

- **Fixed** menu icons disappearing on macOS 27 (Mac).
- **Fixed** Settings → About always showing "Version 1.0"; it now shows the real version (Mac).

## v1.2.0 — 2026-10-26

- **Still's own look and names** (Mac, Windows, Linux). Meet the Capture Bar, a slim pill along the top of the screen,
  the Floating Preview with an action bar always under the capture, and Drag to share.
- **Editor tools on the left** (Mac, Windows, Linux). The editor's tools now sit in a rail down the left side.
- **Fixes:** the Mac overlay accepts the first click and catches every mouse event (Mac); the Timed Capture menu has its
  icon (Windows, Linux).

## v1.1.2 — 2026-10-26

- **Install updates from inside Still** (Windows, Linux). About shows Install Update when one is ready, and a corner
  card offers Install and Restart, with download progress.
- **Dragging works on Windows** (Windows). Drag Me, the Floating Preview and Capture History can be dragged into other
  apps again. Drag Me is now centred.

## v1.1.1 — 2026-10-26

- **Share to your own Still Cloud** (Windows, Linux). Settings → Cloud connects to a Still Cloud server you run, with
  link expiry, visibility and optional automatic upload. Upload from the preview, the editor or Capture History, and the
  link is copied.
- **Screen Recording permission survives updates** (Mac). Mac releases are now signed so you don't have to grant the
  permission again after each update.
- **Fixes:** crashes on Windows when opening Capture History or annotating from the preview; picking windows with
  hold-Space on Windows; Settings losing its window buttons; choosing an export folder not saving; Mac About showing the
  wrong version.

## v1.1.0 — 2026-10-25

- **Rebuilt Windows and Linux app** (Windows, Linux). The app now uses the system's own web engine, so it's much
  smaller to download and install.
- **Fits the screen** (Windows, Linux). The editor now fits your screen.
- **Fixes:** text recognition errors no longer show a crash dialog (Windows, Linux); shortcut labels show the right
  keys, like ⇧⌘4 instead of ⇧⌘$ (Mac).

## v1.0.1 — 2026-10-25

- **Automatic updates** (Mac, Windows, Linux). Still checks for new versions and can update itself, with controls in
  Settings and the tray.
- **Capture open menus** (Mac). The screen is grabbed before Still takes focus, so open menus and search pop-ups are
  captured.
- **Drag Me carries the image** (Mac). Drag Me now drags a real PNG file into other apps.
- **Fixes:** copying works again and Quick Access appears reliably (Windows, Linux); the Quick Access thumbnail fills
  its card (Windows, Linux); the menu bar menu has icons and shortcuts (Mac).

## v1.0.0 — 2026-10-25

- **First release** (Mac, Windows, Linux). Still is a screenshot and screen-recording app that lives in your menu bar
  or system tray.
- **Capture anything** (Mac, Windows, Linux). Area, window or full screen from one shortcut; hold Space while selecting
  to pick a window. Includes a crosshair, magnifier, exact sizes and aspect-ratio lock.
- **Annotate and polish** (Mac, Windows, Linux). Arrows, shapes, pen, highlighter, text, numbered steps, spotlight,
  blur and redact, all editable with undo, plus backgrounds with padding, rounded corners and shadows.
- **Quick Access** (Mac, Windows, Linux). A floating preview after every capture to copy, save, annotate, pin or drag
  it into another app. It closes after 15 seconds by default.
- **Record and copy text** (Mac, Windows, Linux). Record an area or the whole screen with microphone and computer
  sound, and copy text from any image or app; text recognition runs on your computer.
- **Pin, history and private sharing** (Mac, Windows, Linux). Pin captures above your windows, search past captures
  in Capture History, and optionally share through a Still Cloud server you run yourself.
