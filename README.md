# mormiController

Use your computer with a game controller: move the pointer, click, scroll and type from the
sofa. Free and open source, for **Windows, macOS and Linux**.

Status: **0.7, a proof of concept.** There is a Windows installer; on macOS and Linux build it
yourself for now. See [PLAN.md](PLAN.md) for where this is going.

## Download

[Releases](https://github.com/mormitech/mormiController/releases): run
`mormiController-windows-x64-setup.exe`. It is not signed yet, so SmartScreen may ask: More info →
Run anyway. It asks for administrator rights once and then always runs with them, because Windows
ignores input from ordinary programs while a window like Task Manager is in front.

It then lives in the tray, where the menu also has **Check for updates** and **Update**. It goes
online only when you click one of those. Turn off Steam's own desktop controller layout, or both will move the
pointer.

## Controls

Names as on an Xbox controller.

| | Pointer | Keyboard open |
|---|---|---|
| Left stick | move | choose a group of letters |
| A / B / X / Y | Enter / Esc / right click / middle click | the four letters of the group; with the stick at rest A is Enter, B closes, X deletes |
| RT | left click, hold to drag | space |
| LT | **hook** | Shift |
| LB, hold | **shortcuts**, with RT more keys | the same; a tap deletes |
| RB | hold to point with the gyroscope | digits, symbols, accents |
| Right stick | scroll, arrow keys or drag the view | |
| Right stick click | choose which of the three | |
| D-pad | arrow keys | arrow keys |
| Left stick click | open the keyboard | close it |
| Back (View) | open the window switcher (Alt+Tab), again to go to the chosen window | |
| Back + Start (View + Menu) | turn mormiController off and on | |

The tray menu can swap LT and RT, swap A and the trigger that clicks, and turn off and on with View +
right stick click instead of View + Menu.

**The hook.** Hold LT and the pointer is nailed down, with the left stick pulling it away on a
rubber band. Let go of the stick and it springs back; let go of LT and it stays where it is. Near a
straight line or a diagonal it locks on, so things line up. An orange dot marks the spot. A light pull
on LT gives a long band, a full pull a short and precise one. While it is stretched, A moves the spot to
where the pointer is and the stick pulls on from there; B cancels, and the pointer stays.

**The blue ring.** After a hook the stick is still tilted, and the pointer would run off. So the stick
is frozen until you let it go, and a blue ring around the pointer shows it. B gives the stick back at
once.

**The keyboard.** Tilt the stick towards a group and press the button of the letter: one movement
per letter.

![The radial keyboard](docs/keyboard.png)

**The right stick.** It scrolls like a mouse wheel. That is not what every program moves its view with,
so a click goes on to the next way, and a message shows which one is on:

* **Scroll:** documents, web pages, lists.
* **Arrow keys**, held down, two at a time on a diagonal: strategy games such as StarCraft, web maps.
* **Drag the view** with the middle mouse button: 3D, drawing and map programs. The speed follows the
  stick, and the pointer comes back to its place afterwards.

The choice is remembered for each program, and the left stick moves the pointer all the while.

**The shortcuts.** Hold LB, tilt the stick towards a group and press a button: F1 to F12, Tab, Space,
Enter, Esc, Backspace, Insert, Delete, Caps Lock, Home, End, Page up and down, or minimize, maximize,
full screen and close for the window in front. Ctrl, Shift, Alt and the Windows key hold until the next
key or click; press one twice and it stays until you press it again. For Ctrl + S: hold LB, choose Ctrl,
let go, open the keyboard, press S.

![The shortcuts](docs/roster.png)

**More keys.** Hold RT (or LT) together with LB for the second set: play, pause, stop, previous, next
and the volume; cut, copy, paste, undo, redo and select all; Print Screen, Pause, Num Lock, Scroll Lock
and the menu key; and `[ ] { } < > \ | $ ^ * ~ ` €`.

![More keys](docs/roster-more.png)

**The window switcher.** It is the system's own and stays open until you choose: D-pad to move, Back
or A to go there, or click a window with the pointer. B cancels. The stick and the hook move the pointer as usual.

**Games.** When a game that uses the controller is in front, mormiController pauses. No system
says outright who uses the controller, so it looks for controller libraries in the program's
files, for full screen, and for game folders. If it is wrong, Back + Start overrides it.

**Steam opens on View + Menu?** Windows can turn that pair into the Xbox button, which Steam listens
to. Choose "Pause with View + right stick click" in the tray menu, or switch it off in the Game Bar
settings (Win + G) and in Steam's controller settings ("Guide button focuses Steam").

The gyroscope works on controllers that have one (DualSense, DualShock 4, Switch Pro; Xbox
controllers do not).

## Known limits

* On Windows, UAC prompts and the login screen cannot be controlled.
* Windows draws the Start menu and search above every ordinary window, so the keyboard moves beside
  them, and gets smaller where there is little room.
* There are no word suggestions yet.
* Linux: X11 only, and the overlay has not been seen working yet.
* It is tested with a virtual controller only, not yet with a real one or with real games.

## Build

Rust, CMake and a C compiler; SDL3 is built along with it. Linux also needs the packages listed
in [build.yml](.github/workflows/build.yml).

    cargo test
    cargo run --release

macOS asks for the Accessibility permission (Privacy & Security), which it needs to move the
pointer. If linking fails after a system update, use Xcode's SDK:
`export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"`.

For trying things out: `mormicontroller probe` shows how the program in front is judged,
`mormicontroller selftest` drives your real pointer with a virtual controller.

## Licence

[MIT](LICENSE). It includes [SDL](https://libsdl.org) (zlib licence) and the Ubuntu font
([licences](packaging/licenses)).
