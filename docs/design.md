# A password manager in Rust: design document

This document describes the design of Capsella, not a finished program. Nothing
works yet. The format is not frozen and has had no outside review, so do not use
Capsella for real passwords.

## Why and for whom

Capsella is a password manager whose vault belongs to its owner. It syncs
through any storage, needs no server and can be recovered even after all devices
are lost, if the owner has set up a YubiKey or a recovery sheet.

- **Who it is for:** first the author of the project, then an open product.
- **Success:** the author of the project keeps all their passwords in the
  manager, uses it on all devices and has checked recovery on a clean machine.

### Goals

1. Security and privacy come first, but the app must be pleasant to use: an
   inconvenient protection gets turned off or abandoned. Every extra step closes
   a named threat. If something else already closes it, the step is off by
   default.
2. Work on macOS, Linux, Windows, Android and iOS, extensions for Chrome and
   Firefox.
3. Autofill on every platform. On Linux outside the browser, copying and input
   emulation are enough.
4. Rust everywhere the OS allows it. The desktop interface is in Slint. No
   webview and no Electron.
5. Our own openly described format: compact, fast, with no compatibility modes
   for old cryptography.
6. Post-quantum protection of data from the first version.
7. Full operation without a network and without a server.
8. The owner configures the behavior of the app. The app only recommends values
   and explains the risk.

### Not in the first version

- Sharing for a family and teams. The format is ready for it from the start, see
  the section "Sharing".
- Attachments in the interface. Their format is described and tested from the
  start, see the section "Attachments".
- A web version and our own server.
- Moving Hikae, Clatra and Kamori to a shared core.

### What must not happen

- An entry or an edit is lost silently.
- A title, a site address or a password leaves the device in plaintext, even for
  a site icon or a leak check.
- Other people use the product before an outside cryptographic review.
- There is a way into the vault that the owner does not know about.

## Approaches

Capsella has its own edit log, and the code it needs is taken from Hikae, Clatra
and Kamori. First the code is copied; a core shared by all the projects is
separated out later.

Copying does not stop the development of the three projects. Its price: a bug in
borrowed code has to be fixed in two places while the core is not shared.

## Threat model

We trust only the devices of the owner. The storage, the network and the sites
are considered hostile.

| Attacker | What we guarantee | What remains |
| --- | --- | --- |
| The storage or whoever broke into it | Does not read the contents; substitution, reordering and rollback are noticed by a device that saw the vault before; a new device tells a forged vault by the identifier | Sees the number of edits, devices, members, YubiKeys, recovery sheets and attachments, which unlock methods are allowed, the time and the approximate size of files; can delete data or withhold new data |
| A thief of a copy of the vault | Two of the three things are needed: the password, a YubiKey, the recovery sheet; guessing the password alone is useless | An old copy opens with the unlock methods that were in force then |
| A thief of a locked device | The password, biometrics or a YubiKey are needed; the device secret is in hardware storage where there is one | If a YubiKey stayed in the device, only its PIN and eight attempts to enter it stand in the thief's way; on Windows the computer PIN stands in for biometrics, and whoever knows it opens the vault; the device has to be removed from the vault by hand; on Linux with the fingerprint turned on, the keys stay in the memory of the locked agent |
| Someone who has both a device and the password | Does not open entries with confirmation without a YubiKey touch or biometrics; the app tells the owner about every added device and about every added or removed YubiKey and sheet | Reads the other entries, can add their own device, YubiKey or sheet and remove your YubiKey and sheet until you undo it; on Windows the computer PIN stands in for biometrics, and if it is known, entries with confirmation open too; an access change with a new password cuts them off from new edits |
| A program with the user's rights while the vault is open | The agent stops frequent handing out of passwords and asks the owner; entries with confirmation require a touch or biometrics | Sees what the owner opened, and keyboard input; while a confirmation is in force, takes entries with confirmation too; can trick the owner out of a YubiKey touch and its PIN; having learned the password, can add its own device, and the app reports it; on Linux process isolation is weaker |
| A malicious site | Does not get the password of another domain, cannot trigger filling by itself while fill on page load is off | The owner can paste the password by hand or pick an entry of another subdomain themselves; on iPhone the system can offer it in the suggestions above the keyboard; on Android an entry is also offered to another service on the same host name, because the port is not known; if fill on page load is on, a compromised site gets its password at once |
| A compromised dependency or build | Pinned versions, few dependencies, signing outside CI | The risk is reduced but not excluded |
| A removed device | Does not read new data and cannot write in someone else's name | What is already downloaded stays with it; it reads the edits of those who have not yet received the new access file; if it still has the storage sign-in, it can download old attachments or erase files: the other devices will put back what was erased |
| Someone who collects encrypted copies until a quantum computer appears | Keys and signatures are protected by hybrid algorithms from the first version | The cloud itself chooses the sign-in to it and the protection of the channel to it |

We do not defend against an attacker with administrator rights on an unlocked
device, against coercion of the owner or against a compromised OS.
