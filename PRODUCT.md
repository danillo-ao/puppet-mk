# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(Tauri v2 desktop app on macOS, Windows and Linux; the UI is a web view, so `web` design language with each OS's window chrome.)

## Users

The author and power users with multi-OS desks: developers and creators running a Mac next to a Windows or Linux machine, one physical keyboard and mouse. They configure it once, then expect it to disappear; they come back to the UI to rearrange displays, switch profiles, add a machine or fix a permission.

## Product Purpose

Share one keyboard and mouse between computers on a LAN. The mouse crosses screen edges onto other computers as if they were one desktop; keyboard, Caps Lock, clipboard and files follow. Success is the user forgetting there are several machines.

## Positioning

- Reliable where comparable tools fail: Shift works as a modifier on every OS, Caps Lock stays in sync, it keeps working on the lock screen, macOS Accessibility permission survives updates, and the display never switches while a mouse button is held.
- Free, open releases: no demo limits, no license nags.
- A display layout and profiles UI that is obvious to use.

## Operating Context

- Two roles per machine: **master** (the one with the keyboard and mouse plugged in; only one per LAN) and **puppet** (controlled). Mode can change at any time from settings.
- The master manages the puppets: discovers them, adds them manually, configures them, restarts their service. Settings sync from the master to every connected client.
- A background service keeps running when the window is closed, including on the lock screen.
- macOS requires Accessibility (and input monitoring) permissions; the UI must show their status.

## Capabilities and Constraints

- Terminology (binding): **client** = each Puppet MK instance; **master** = root client; **puppet** = controlled client; **application** = Puppet MK.
- Master and puppet must look visibly different.
- Sections: Clients, Displays (layout + profiles, per-display ignore), Network (interface filter), Settings (startup, lock screen, shortcuts, prevent switch, panic key, updates), About (self-update).
- Languages: English and Portuguese (pt-BR).
- Releases are built locally and published to `danillo-ao/puppet-mk-releases`.

## Brand Commitments

Name: Puppet MK. No logo or brand assets yet; the design must be original, not a copy of ShareMouse.

## Evidence on Hand

None: no users, testimonials or benchmarks. Do not fabricate any.

## Product Principles

1. Invisible when working, unmissable when broken: problems (missing permission, lost peer) surface loudly; normal operation stays quiet.
2. Always know which machine is in charge: the master/puppet role is legible at a glance.
3. Spatial truth: the display layout on screen matches the desk.
4. Every setting is reversible and safe to try.
