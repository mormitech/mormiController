# Phase 0: results

2026-12-30. The question was whether the risky parts of [the plan](../PLAN.md) work at all. The
tests used a **virtual controller**: SDL treats it like a real one, and from there on everything
is real: the pointer, the clicks, the typed text, the overlay. No physical controller and no
commercial game has been tried yet.

## What the self-test covers

`mormicontroller selftest` checks that the stick moves the pointer, that the hook stretches in a
straight line, springs back, and stays put when LT is released, that the keyboard opens without
taking the focus, that "Hi ő" arrives in a window as typed text, and that Back + Start pauses.

| System | How | Result |
|---|---|---|
| macOS 27, Apple silicon | on a real desktop | all passed |
| Windows | GitHub's Windows machine, from the installed program | all passed; screenshots show the overlay |
| Linux, X11 | GitHub's Ubuntu machine, Xvfb and openbox | all passed, but the overlay does not show in the screenshots |

On Windows the installer was checked too: it installs without admin rights, starts the program at
login, and uninstalls cleanly. At rest, without a controller, the program uses about 0% of the
processor and 5 MB of memory. The same checks run on every
[build](https://github.com/mormitech/mormiController/actions/workflows/build.yml).

Found on the way: on macOS the program must declare itself a menu bar ("accessory") app, or its
windows can never become active.

## Recognising games that use the controller

The file check was run on the 87 programs installed on one Mac:

* 16 mention a controller library, and all 16 are games or game engines. No ordinary program was
  flagged.
* 6 are browsers or built like one (Electron), and are treated as such.
* Some games have no sign of a controller library. For those the controller stays active, which
  is right for mouse-only games and wrong if the check missed something.
* The slowest program took 0.5 s to read, once, on a background thread.

This says that the file check is a usable signal. It does not yet say that the whole decision is
right with a game running.

## Still open

* Real controllers: background reading, reconnecting, gyro directions and speed.
* Real games on Windows, with and without anti-cheat; full-screen video.
* macOS: whether the system's list of who opened a device helps (needs a real controller).
* Linux: whether the overlay is really missing or only absent from the screenshots; Wayland.
