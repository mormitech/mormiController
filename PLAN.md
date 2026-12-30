# mormiController: project plan

Status: 2026-12-30, phase 0 done as far as it goes without real controllers and games
([results](docs/phase0.md)). Items marked **[test]** still need them.

## 1. Goal

A small resident app that lets you run a computer from a game controller: pointer, clicks, scrolling and fast text entry. It starts at login, stays out of the way, and pauses itself when a game is using the controller.

The final product runs on **Windows, macOS and Linux**, from one codebase. Releases are
Windows only for now, but every change has to build and pass its tests on all three. It is free
and open source (MIT).

## 2. What already exists

| Product | Platforms | Overlaps with us | Missing |
|---|---|---|---|
| [ControllerKeys](https://github.com/NSEvent/xbox-controller-mapper) (active, paid) | macOS 14+ | Pointer, gyro, on-screen keyboard with swipe typing, command wheel | No Windows; pausing for games needs a hand-written list of paths; no hook in its feature list |
| [Controller Companion](https://store.steampowered.com/app/367670/Controller_Companion/) (paid) | Windows | Pointer, on-screen keyboard, pauses for full-screen programs | No macOS; pauses on *any* full-screen program, so also on video |
| [LaptopControllerV2](https://github.com/Adarshb2000/LaptopControllerV2) (MIT, last push Feb 2025) | Windows, Linux; macOS never tested | Pointer plus a radial keyboard: the nearest idea to ours | No prediction, gyro or game detection listed |
| [gyromouse](https://github.com/Yamakaky/gyromouse) (last push 2024) | All three | Good gyro mapping | No keyboard listed |
| [AntiMicroX](https://github.com/AntiMicroX/antimicrox) | Windows, Linux | General button mapper | No macOS |
| [Windows 11 gamepad keyboard](https://www.pcgamer.com/hardware/handheld-gaming-pcs/microsoft-is-finally-rolling-out-its-controller-friendly-virtual-keyboard-for-a-better-windows-handheld-gaming-pc-experience) (built in) | Windows | Controller typing | Moves key by key on a normal layout |

**Conclusion:** the basics are well covered, but I found nothing that combines both platforms, a fast radial keyboard, the hook, and automatic pausing based on controller use. The hook did not turn up anywhere. Those three features are the reason to build this; pointer movement alone is not.

ControllerKeys publishes its source under a noncommercial licence. We do not copy from it.

## 3. Default controls

Xbox names. Everything can be rebound.

| Input | Pointer mode | Hook (LT held) | Keyboard open |
|---|---|---|---|
| Left stick | Move pointer | Stretch the spring | Choose a letter group |
| Right stick | Scroll | Scroll | Move the text caret |
| RT | Left click / drag | Left click / drag | Space |
| LT | **Hook** | (held) | Shift |
| A / B / X / Y | Enter / Esc / right click / middle click | same | The four letters of the group |
| LB | Hold for gyro | Gyro fine-tuning | Backspace (hold: whole word) |
| RB | Hold for a second set of bindings | same | Symbols and digits |
| D-pad | Arrow keys | Nudge the anchor 1 px | Pick a suggestion |
| Left stick click | Open keyboard | | Close keyboard |
| Back + Start | Pause / resume by hand | | |

## 4. The hook

Pressing LT stores the pointer position as the **anchor**. While LT is held, the stick controls *distance from the anchor*, not speed:

    pointer = anchor + direction × range × curve(stick deflection)

- **Let go of the stick:** the pointer springs back to the anchor.
- **Let go of LT:** the pointer stays where it is. So LT first commits, stick first cancels. After committing, the stick does nothing until it has been let go, so the pointer does not run off. A blue ring shows it, LT is ignored meanwhile, and B gives the stick back at once.
- **A while the band is stretched:** the anchor jumps to the pointer and the stick pulls on from there.
- **B while the band is stretched:** cancels the hook. The pointer stays where it is and the stick has to be let go first. Neither button sends a key then.
- **Alignment:** near horizontal, vertical or 45° the pointer locks to that axis. The overlay shows only a small solid dot at the anchor: no line, no numbers.
- **Aligned drag:** LT, then RT, then stretch, drags in a straight line from the anchor.
- **Range:** a light LT pull gives a long band, a full pull a short, precise one. **[test]** whether this feels good or just confusing.
- If the stick is already tilted when LT goes down, the band stretches at once. (0.1 waited for the stick to come to rest, and the hook seemed dead after a fast move.)

I suggest the **left stick**: it is already moving the pointer, so your thumb never leaves it. Right stick stays available as a setting.

## 5. The radial keyboard

**Layout.** Eight groups in a circle, four characters each, so 32 characters. Tilt the left stick towards a group and press A, B, X or Y for the letter. Each letter is one combined movement, with no travelling across keys, and the positions can be learned without looking.

**Help for speed, in order of building:**

1. **Word suggestions** on the D-pad, updated after each letter.
2. **Forgiving direction:** if the stick lands near a border between groups, the likelier letter wins.
3. **Personal dictionary,** stored only on this machine, never fed from password fields where the system lets us recognise them. **[test]**
4. **Fast mode (experiment):** only flick towards groups, without choosing letters, and let the dictionary work out the word, like T9 on old phones.

**Languages:** English and Hungarian. Holding a letter button cycles accents (o, ó, ö, ő), and suggestions restore accents by themselves.

**Realistic speed.** Published controller typing is slow:
- [PizzaText](https://www.difeng.me/papers/18_PizzaText.pdf), a dual-stick circular keyboard: 8.6 words per minute for novices.
- [TwoStick](https://www.researchgate.net/publication/221474671_TwoStick_Writing_with_a_game_controller): 4.3 at first, 14.9 after five hours of practice.

Target: 10 wpm in the first session and 20 after a few hours, helped by suggestions. The 20 is an ambition above those results, not a promise. A built-in typing test measures it, and layouts are chosen by its numbers.

## 6. Pausing when a game uses the controller

**The limit:** No official call on Windows or macOS that I found answers "is this program reading the controller?". We combine signals about the program in front instead:

| Signal | Windows | macOS | Linux |
|---|---|---|---|
| Uses a controller library | XInput, GameInput, DirectInput or SDL among its files or loaded modules | Links GameController or SDL; declares controller support **[test]** | Same check |
| Has the controller open | No simple public route | System device registry lists who opened a device; undocumented, and may miss games that use Apple's own framework **[test]** | `/proc` lists who has the controller open: the one clear answer |
| Is full screen | `SHQueryUserNotificationState` plus window size | Window size against the display | Window state |
| Is a known game | Steam and other launcher folders **[test]** | App category "games" | Steam folder |

**Decision:**

| Program in front | Result |
|---|---|
| On your "always pause" / "never pause" list | Follow the list |
| Controller library **and** (full screen **or** known game) | Pause |
| Full screen, no sign of controller use (video, slides) | Stay active |
| Full screen, and it cannot be inspected (often anti-cheat) | Pause |
| Browser or other ordinary app | Stay active |

A controller library alone is not enough: browsers and many normal apps load one too. Cloud gaming in a browser therefore needs Back + Start or the list.

**When paused:** no input is sent, no overlay is shown, and held keys and buttons are released first. Only Back + Start is still watched. A wrong guess is fixed once with "always / never here" in the tray menu.

**Anti-cheat:** no drivers, no injection, no reading of game memory; prefer checking files on disk over opening the game's process. The risk is not zero: players have [reported bans](https://forums.ea.com/discussions/battlefield-franchise-discussion-en/ds4windows-detected-as-cheat/12318804) involving other controller tools. An option to quit fully when a listed game starts covers the cautious case.

## 7. Technology

**Rust, with SDL3 for controllers.**

- SDL3 covers Xbox, PlayStation and Switch controllers including gyro, and has a [documented option](https://wiki.libsdl.org/SDL3/SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS) for reading them in the background.
- Rust gives one small native program with no runtime and steady timing, and direct access to both systems' APIs. mormiPlayer is already Rust.
- Go, used by most mormi apps, would work but needs C bindings for nearly everything here.

    core        modes, bindings, hook maths, keyboard, prediction (no OS code, fully testable)
    input       SDL3: sticks, buttons, gyro, hot-plug
    platform    win / mac / linux: send input, foreground program, autostart, permissions
    overlay     transparent click-through window that never takes focus
    app         tray icon, settings, main loop

The loop runs at 125 to 250 Hz while the controller is in use and sleeps otherwise.

**Platform facts that shape this:**

- **It must be a login app, not a Windows service.** Services run in a separate session and cannot control your desktop.
- **Windows administrator windows** ignore input from normal programs. Since 0.2 the installer puts the program in Program Files and a scheduled task starts it with administrator rights. A code-signing certificate with the `uiAccess` flag could later replace that with fewer rights. UAC prompts and the login screen stay out of reach.
- **macOS** needs the Accessibility permission. A stable signature is needed so the permission survives updates.
- **Linux** works on X11 now. Wayland needs another way to send input (libei or uinput) and to show the overlay, and some desktops ask for permission.
- **Gyro** depends on the controller: DualSense, DualShock 4 and Switch Pro have it, standard Xbox controllers do not.
- **Doubled input:** we read the controller but do not take it away from other programs. Steam's desktop layout and some Windows screens also react to it. We detect Steam and explain how to turn its layout off. Hiding the controller needs a driver, so not in version 1.

## 8. Phases

Each phase ends in something you can use or decide on.

| # | Phase | Done when |
|---|---|---|
| 0 | **Risk tests:** background reading, sending input, overlay without focus, controller-use signals, on all systems | Every **[test]** item is answered; detection checked with at least 5 games and 5 ordinary apps per system |
| 1 | **Pointer:** movement curve, click, scroll, D-pad, bindings file, tray, manual pause | An hour of normal desktop use without touching the mouse |
| 2 | **Hook** with overlay and axis lock | Lining up two objects is measurably faster than with the plain stick |
| 3 | **Automatic pause** and autostart | No input leaks into the test games; video stays controllable |
| 4 | **Keyboard:** groups, suggestions, Hungarian, typing test | 10 wpm in a first session |
| 5 | **Gyro** and keyboard fast mode | Fast mode kept or dropped, based on the typing test |
| 6 | **Release 1.0:** settings window, installers, signing, idle use check | Installs cleanly on a fresh Windows, Mac and Linux |

Phase 0 comes first because section 6 is the only part that might not work as hoped. If the signals turn out weak, the full-screen rule plus your lists still give a usable product.

## 9. Not in version 1

- Virtual controllers, or remapping inside games
- Macros and scripting
- Phone as a controller

## 10. Open points

1. Tests with real controllers (Xbox, DualSense, Switch Pro) and real games.
2. A Windows code-signing certificate: it removes the SmartScreen warning and would allow
   controlling administrator windows without running as administrator.
