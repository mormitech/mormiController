# mormiController

Use your computer with a game controller: move the pointer, click, scroll and type from the
sofa. Free and open source, for **Windows, macOS and Linux**.

Status: **0.4, a proof of concept.** There is a Windows installer; on macOS and Linux build it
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
| A / B / X / Y | Enter / Esc / right click / middle click | the four letters of the group; with the stick at rest A is Enter, B closes |
| RT | left click, hold to drag | space |
| LT | **hook** | Shift |
| LB | hold to point with the gyroscope | delete |
| RB | | digits, symbols, accents |
| Right stick | scroll | |
| D-pad | arrow keys | arrow keys |
| Left stick click | open the keyboard | close it |
| Back (View) | open the window switcher (Alt+Tab), again to go to the chosen window | |
| Back + Start (View + Menu) | pause, resume | |

**The hook.** Hold LT and the pointer is nailed down, with the left stick pulling it away on a
rubber band. Let go of the stick and it springs back; let go of LT and it stays where it is, until you
let the stick go and push it again. While it is stretched, A moves
the spot to where the pointer is and the stick pulls on from there, one band further with each press;
B cancels the hook: the pointer stays where it is, with the same rule for the stick. Near
a straight line or a diagonal it locks on, so things line up. A small dot marks the spot. A light pull
on LT gives a long band, a full pull a short and precise one.

**The keyboard.** Tilt the stick towards a group and press the button of the letter: one movement
per letter.

![The radial keyboard](docs/keyboard.png)

**The window switcher.** It is the system's own and stays open until you choose: D-pad to move, Back
or A to go there, or click a window with the pointer. B cancels. The stick and the hook move the pointer as usual.

**Games.** When a game that uses the controller is in front, mormiController pauses. No system
says outright who uses the controller, so it looks for controller libraries in the program's
files, for full screen, and for game folders. If it is wrong, Back + Start overrides it.

The gyroscope works on controllers that have one (DualSense, DualShock 4, Switch Pro; Xbox
controllers do not).

## Known limits

* On Windows, UAC prompts and the login screen cannot be controlled.
* Windows draws the Start menu and search above every ordinary window, so the keyboard moves beside
  them, and gets smaller where there is little room.
* Nothing can be configured yet, and there are no word suggestions.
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
