# Puppet MK — Project Context

> Base context. Load on each Claude Code Session.

---

## 1. Summary

This project is used to share a single keyboard and mouse between computers over the lan
network.

## 2. Requirements

Before each implementation, we must use the REA agents, to understand how the application at
/Applications/ShareMouse app works and implement a similar feature.

The application must work in:
- windows
- macos
- linux

## 3. Architecture

The project must be developed considering the concepts of the `Clean Architecture` and `DDD`.
Use it do create the folder structures and project definitions

## 3.1 Repository definitions

**repository:** `danillo-ao/puppet-mk`
**release repository:** `danillo-ao/puppet-mk-releases`

## 4. Builds

The build of the project will be runned at local machines. That means, the build are running at:
- Mac - runned in a MacOs device
- Windows - runned in a Windows device
- Linux - runned in a MacOs device
  
## 5. Releases

The releases will also works locally, and publish at the `release repository`.
to create the build and releases, we must use `make file` and `gh` cli.

## 5.1 Release worflow

Each release command must work following these steps:

- use the commando as `make release X.Y.Z`
- verify if the tag `vX.Y.Z` already exists
- if the tag doesn't exists, create it locally and push to remote
- if the tag already exists, ignore it
- sync the version tag at the `release repository`
- build the release, and push it to the `release repository` using `gh` 

## 6. Quality

To ensure the quality of the application, we must ensure that a couple
of features are working correctly. These are the mandatory features.

- The shift key must work as modifier in any device
- The capslock must sync between devices (if configured)
- If the process is running, the application must work even if the screen is blocked
- Block the display switching while mouse is pressed.
- After update the application, it must keep the autorizations to accessibility at macos - ensure the app signature
- The settings of the `clients` must always sync through the connected `clients`

## 7. Modes

The application must work in two modes. `master` and `puppet`.

**Master:** The master mode is the root computer, where the keyboard and mouse
are fisically plugged. Only one master can be defined as master over the network

**Puppet:** The puppet mode, is the computer that are been controlled. 

The application must have a visual difference when the computer is defined as `master` or `puppet`
But it must be possible to change this at the configs session at any time.

## 8. Features

Always read the features defined in `/specs/features/`, to get a complete context of whats going to be
implemented, and consider to avoid code duplicates e prioritizing the creation of reusable code. 

## 9. Namings

When implementing the features, these are the definitions of the names.

**client:** each computer/instance of the puppet mk over the LAN.
**master:** the root `client`
**puppet:** the controlled `clients`
**application:** puppet mk
**share mouse:** `/Applications/ShareMouse app`