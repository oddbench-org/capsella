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

## Structure

On a computer, separate processes run: only the agent has the keys, and only
sync has the network. On a phone, the app and the autofill module use the same
Rust core inside their own processes.

```mermaid
flowchart LR
  subgraph computer["Computer: separate processes"]
    clients["cli, desktop<br>clients of the agent"]
    extension["extension"]
    host["browser-host<br>bridge"]
    agent["agent<br>the only process with the keys"]
    sync["sync<br>the only process with the network"]
    clients --> agent
    extension --> host
    host --> agent
  end
  subgraph phone["Phone"]
    app["app<br>Rust core inside its process"]
    autofill["autofill module<br>Rust core inside its process"]
  end
  storage[("storage")]
  sync <-->|sealed files| storage
  app <-->|sealed files| storage
  autofill -->|sealed files| storage
```

### Parts of the repository

| Crate or folder | What it is responsible for |
| --- | --- |
| `crypto` | Encryption, signatures, key derivation, secret types. Knows nothing about passwords as a product, so that it can later become a shared core |
| `format` | Bytes: access files, unlock methods, log, snapshots, attachments. No input or output |
| `model` | Entries, operations, merge rules |
| `store` | A local copy that survives failures; the memory of what the device has already seen |
| `disk` | Writing to disk without loss on a failure; a test disk that breaks on a chosen operation |
| `sync` | Exchange of sealed files with the storage through a common interface; the storage implementations themselves are in providers/. Does not depend on `crypto` |
| `agent` | The process around `vault`: locking, client checks, handing out entries |
| `cli`, `desktop` | Clients of the agent |
| `browser-host`, `extension/` | A bridge in Rust and an extension in TypeScript |
| `ffi`, `android/`, `apple/` | UniFFI bindings, shells in Kotlin and Swift |
| `format-ref`, `fuzz`, `vectors/`, `tools/` | A second implementation of the format, fuzzing, test vectors, a check in Python |
| `settings` | A single list of settings: allowed values, recommendation, explanation of the risk |
| `vault` | Opening the vault, snapshots and cleanup, putting back missing files, access change, confirmation, recovery. A library with no process and no network, shared by the command line, the agent and the phones |
| `platform` | YubiKey and the keystores of each OS |
| `exchange` | Import and export. Everything that was not carried over is listed in a report. After an import it offers to delete the plaintext export file |

The libraries are licensed under Apache 2.0, the applications and the extension
under GPL-3.0. The repository is new, in the oddbench-org organization.

## Keys and unlocking

No way into the vault rests on a single secret. Any two of the three things are
needed: the password, a YubiKey, the recovery sheet. On your own device the
second thing is the device itself, so there the password, biometrics or a
YubiKey are enough.

```mermaid
flowchart LR
  subgraph here["On this device"]
    m1["Password + device secret"]
    m2["Biometrics"]
    m3["YubiKey + device secret"]
    m4["Password + device key"]
  end
  subgraph any["On any device"]
    m5["Password + YubiKey"]
    m6["Password + recovery sheet"]
    m7["YubiKey + recovery sheet,<br>if the vault has both"]
  end
  device["Device key"]
  owner["Owner key"]
  m1 --> device
  m2 --> device
  m3 --> device
  m4 --> owner
  m5 --> owner
  m6 --> owner
  m7 --> owner
  device -->|receives| epoch["Epoch key"]
  epoch -->|derives| keys["Log and snapshot keys"]
  owner -->|receives| epoch
  owner -->|signs| lists["Device list and unlock methods"]
```

### Algorithms

There is one set for the whole format version. There is no choice of algorithm
and no downgrade.

| Purpose | Algorithm |
| --- | --- |
| Encryption | XChaCha20-Poly1305, a random 24-byte nonce |
| Hash and key derivation | SHA-256, HKDF-SHA-512 |
| Password | Argon2id: 64 MiB, 3 passes, 4 lanes; this is the minimum |
| Signature | Ed25519 and ML-DSA-65, both are required |
| Passing a key to a recipient | X-Wing (X25519 and ML-KEM-768) |
| Encoding | Canonical CBOR: data has one representation in bytes |

### Post-quantum protection

The data of the vault is protected against a future quantum computer from the
first version. There is no mode without this protection.

| What we protect | With what |
| --- | --- |
| The contents of the vault and attachments | 256-bit symmetric keys: their margin is sufficient |
| Passing keys to devices, members and unlock methods | X-Wing: both X25519 and ML-KEM-768 have to be broken |
| Signatures of edits, snapshots and access files | Ed25519 and ML-DSA-65, both are checked |
| YubiKey and recovery sheet | A 32-byte secret each, from which an X-Wing key pair is derived |

These stay on classical algorithms for now:

- The protection of the device secret in the Secure Enclave, TPM or Windows
  Hello. This matters when a disk is stolen, not a vault from the cloud.
  Starting with iOS and macOS 26 the Secure Enclave [can do
  ML-KEM](https://developer.apple.com/documentation/cryptokit/secureenclave/mlkem768),
  and there we will move to it.
- The exchange between a computer and a YubiKey.
- The protection of the channel to the cloud, the sign-in to it, the signatures
  of app stores and the passkey algorithm: the site chooses it.

We sign program releases twice: with a key on a YubiKey and with ML-DSA-65.

ML-KEM and ML-DSA are standardized by NIST (FIPS 203 and 204). X-Wing is so far
described by an [IETF draft, version 11 of September
2026](https://datatracker.ietf.org/doc/draft-connolly-cfrg-xwing-kem/). So the
format specification fixes the exact variant of X-Wing with its own vectors, and
future changes to the draft will not break the vault.

### Keys

- **Epoch key:** 32 random bytes. The keys of the log and of snapshots are
  derived from it. The access file holds its check value, so a foreign key will
  not be taken for the right one.
- **Device key:** a key pair created on the device. It signs edits and access
  changes and receives the epoch key.
- **Owner key:** a key pair that signs the device list and the unlock methods.
  The agent opens it only for the time of such an operation and erases it at
  once. In a shared vault every member will have such a key.
- **Factor keys:** an X-Wing key pair and a signing key are derived from the
  secret of a YubiKey used for unlocking and from the secret of a sheet. Only
  the public halves go into the access file. So new unlock methods can be
  created without plugging in all YubiKeys.
- **Device secret:** 32 bytes protected by the Secure Enclave, TPM or Android
  Keystore. It seals the device key on disk and does not get into backups. On
  Linux the TPM is often not available to an ordinary program; then the secret
  is in the desktop keystore. If there is no keystore either, the secret is in
  an owner-only file, and the app warns about it.

### Unlock methods

| Method | What it opens | Where it works |
| --- | --- | --- |
| Password + device secret | Device key: daily work | On this device |
| Biometrics | Device key | On this device |
| YubiKey + device secret | Device key: daily work without a long password | On this device; the app offers it when the key is added |
| Password + device key | Owner key: access change | On this device |
| Password + YubiKey | Owner key | On any |
| Password + recovery sheet | Owner key | On any |
| YubiKey + recovery sheet | Owner key | On any, if the vault has both |

A YubiKey and a sheet are optional: one of them, both or neither. If there is
neither, the app warns: "If you lose all devices, the vault cannot be
recovered". While there is only one device, it says it more precisely: "The
vault opens only here. If this device is lost, reset or replaced, the vault
cannot be recovered, and a backup will not help". The app shows a line that
offers to create a sheet or connect a second device; it can be hidden. The vault
cannot be recovered also when the only YubiKey is lost together with the
devices, so with it the app advises a second key or a sheet. Whoever does not
want the vault to be openable without the password creates no sheet and keeps
two YubiKeys. A forgotten password is changed on a device that still opens, see
the section "Forgotten password".

Rules:

1. The key of a method = HKDF of two parts in a set order, with a label of its
   own for each method. The password part comes from Argon2id. The part of a
   YubiKey, a sheet or a device is a random secret passed through X-Wing for
   their public key; it is new in every version.
2. The public owner key is checked against its identifier in the access file. If
   it does not match, the method did not work.
3. The methods that open the owner key are stored in the storage as one file.
   The access file names its hash, so they cannot be replaced one by one.
4. Before the computation the password is brought to one Unicode form, otherwise
   the same password would give different keys on different OSes.
5. The guessing cost is the same for all methods that work on any device, and it
   is sized for a phone. Only a new version of the program can raise it, during
   an access change. The local unlock method on each device has a cost of its
   own. The format also sets an upper bound, 256 MiB of memory: the storage
   cannot slip in a method too heavy to compute.
6. Biometrics open a key only where the OS gives it out after the check. Linux
   has nothing like this: there a fingerprint only lifts the lock until the
   agent is restarted, and the keys stay in memory all this time. So on Linux it
   is off by default, and a YubiKey opens the vault instead of a long password.
   Biometrics work only for the fingerprints and faces that were on the device
   when it was turned on. If their set has changed, the password opens the
   vault. A YubiKey, a confirmation on another device or the password together
   with the sheet allow confirming entries with biometrics again. On Windows the
   computer PIN will do instead of a fingerprint, and the app says so when it is
   turned on.

YubiKey:

- Works through FIDO2 `hmac-secret`. The key itself verifies the owner: it asks
  for its PIN, or for a fingerprint if it has a sensor. Capsella has no PIN of
  its own. If no PIN is set on the key, the app offers to create one. Two keys
  are recommended, each with its own methods.
- The salt is transformed by the rules of WebAuthn PRF. Otherwise
  [Windows](https://learn.microsoft.com/en-us/windows/win32/api/webauthn/ns-webauthn-webauthn_hmac_secret_salt)
  and Linux would get different secrets from one key. By the same rules [only
  the secret that the key gives after verifying the owner is
  taken](https://www.w3.org/TR/webauthn-3/#prf-extension). The salt can also be
  passed without the transformation; then a browser could not request the same
  secret. But then, judging by the documentation, only keys with firmware 5.8
  and newer would work over a cable on iPhone and iPad. A trial before the
  specification will confirm the choice.
- Each role of a YubiKey has its own salt, so the secrets of the roles differ
  too: unlock methods and signing, confirmation of entries, daily unlock on this
  device. The secret of the daily unlock does not confirm entries and signs
  nothing.
- When a key is added, the app makes sure that without owner verification the
  key gives a different secret or none at all. An old key that has only one
  secret is not accepted: its PIN protects nothing.
- The app offers daily unlock with a YubiKey right when the key is added, on
  each device separately. It advises a PIN of at least 6 characters. If the key
  is removed from the vault, the device erases this unlock method.
- A YubiKey is bound to the domain capsella.oddbench.org. The domain is chosen
  once and does not change, even if the product is renamed: otherwise every
  YubiKey would have to be registered anew. In a browser a page of this domain
  or of its subdomain can request the secret, so no third-party content and no
  third-party hosting is placed there. In Chrome and Firefox an [extension with
  access to this
  domain](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Use_the_web_authn_api)
  can do it too, and on a computer any program of the user. A YubiKey will not
  answer without a touch and owner verification, but one cannot tell from it who
  is asking.

### Access change

Changing the password, replacing or removing a YubiKey or a sheet, and removing
a device are done the same way. Adding a new one can be simpler, see the section
"A new device, YubiKey or sheet".

1. First the app collects everything it needs from the owner: the password, a
   YubiKey, a place for the new sheet. The password opens the owner key; if it
   is forgotten, a YubiKey and the sheet open the key together. If storage is
   connected, access does not change without a connection to it. Before sending,
   the agent checks that another device is not changing access, see the section
   "When a lock is needed".
2. The agent shows everyone who will get access: devices, YubiKeys, the sheet,
   with the date and the device that added them. Unlock methods are created only
   for the ticked ones. Everything that the device being removed has added, by
   itself or through others, is not ticked by default. At a password change,
   what was added after the previous change comes first and is not ticked
   either: the owner ticks their own. If a YubiKey or a sheet is left without a
   tick, the app says: "It will no longer open the vault" and asks to confirm.
3. A new owner key, epoch key and unlock methods are created. A new confirmation
   key is created only when a YubiKey, a sheet or a device with biometrics is
   removed from access. The vault is written as a new snapshot; the sealed
   fields of entries with confirmation pass into it byte for byte.
4. The finished files are first saved on the device. Then the unlock methods,
   the snapshot and last the access file go to the storage: it names the hashes
   of the first two and puts the change into effect. Before sending the access
   file, and on a repeat after a failure too, the device downloads the access
   files once more. If a new one has appeared, the sending is canceled: the app
   shows the other change and offers to start over. If there is no new one, the
   sending is repeated with the same bytes. If an access file that the device
   has already accepted has disappeared from the list, a newer one may be
   missing from it too. The device then waits at least 10 minutes by its own
   clock before it sends the access file, even if it has put the missing one
   back itself. The owner can continue sooner; the app warns about the risk.
5. The agent reads all three files back from the storage and compares them. Only
   after this are the previous unlock methods deleted, and previous snapshots
   and log records are deleted when the other devices have confirmed the new
   snapshot. For a folder this is not enough: the cloud client may not have sent
   the new files yet. So there the old data is deleted only when at least one
   other device has received the new access file, unlock methods and snapshot.
   If there is no such device, the old data stays whole until one appears.

The new access file is signed by the previous and the new owner keys and by the
key of the device on which the change was made. It holds the previous epoch keys
and, if the confirmation key has changed, the previous one too, encrypted with
the new ones. Access files are never deleted.

Limits that the app tells the owner about:

- The old methods will still open a copy of the vault taken before the change.
  The same holds for the previous files as long as they are in the storage.
- Whoever had the device and the password could have opened the owner key. So
  when a lost device is removed, the app offers to change the password too.
- If there was malware on the device, it could have remembered the secret of a
  YubiKey or a sheet. Then the app advises a full replacement: every YubiKey is
  registered anew, and a new sheet is created.
- Until another device has received the new access file, its edits are available
  to the removed device.
- Until the access change is sent, the app keeps in plain sight: "The lost
  device still has access".
- Until the password change is sent, the app keeps in plain sight: "The password
  change has not been sent yet: the previous password is still in force on the
  other devices". Until then both passwords open this device, after that only
  the new one. After a cancellation the previous one is in force; the new one
  also opens this device until the owner has read about the cancellation.

### Access change on other devices

1. A device first downloads the access files and only then sends edits.
2. Before the password is entered, it writes in one line what has changed, for
   example "The password was changed on phone X", and offers to enter the
   password or to press "It wasn't me". Under "Details" everything is visible:
   devices, YubiKeys, the sheet, the confirmation key and the device that did
   this, as the accepted access file knows it, who added it and when. This shows
   a stolen phone too, and a device that a thief connected under someone else's
   name. If only a YubiKey or a sheet was removed or replaced, no password is
   needed: the device accepts the change by itself and shows a line for 7 days,
   for example "YubiKey Blue was removed on laptop X", with the buttons "It was
   me" and "It wasn't me". Until the password is entered on this device, the
   change is provisional: the device keeps the previous access file and unlock
   methods so that the change can be undone. It sends its edits as usual, sealed
   with the key of the new epoch. Once a second variant appears, it keeps them
   to itself until the owner has chosen.
3. If a device was removed or the password was changed, it asks for the password
   and accepts the change only if the password opened the new owner key. Then it
   seals its local key with the new password too. If the previous password
   works, the app writes: "The password was not changed". An owner who did
   change it will understand that the change is forged. The change can be
   rejected. Then the app offers to remove the device that made it. If the
   previous password is forgotten and the new one does not open this device, the
   app says: "The password was changed on another device" and offers to get in
   with two of the three things or to connect anew with a code. Unsent edits are
   kept.
4. If the change needs the password, the device works with its own copy until it
   is entered and keeps its edits to itself. The log records of devices that the
   new access file removes are not applied until the decision. After the
   password is entered, it seals its edits with the key of the new epoch. Edits
   whose sending has already begun are sent to the end with the same bytes.
5. The log records of the remaining devices are always counted, in whatever
   epoch they are sealed. The exception is the epochs of a discarded variant: a
   device repeats its own edits from there itself, see below.
6. The log records of a removed device after the last accepted one are not
   applied by themselves: the app shows them and asks. If an edit of a remaining
   device already builds on such a record, the record is counted, but only new
   vault entries and field values are applied from it at once, except addresses
   and their matching rules. Everything else waits for the owner's consent.
   Decisions in it about the records of removed devices are never counted. The
   owner's answer is written to the log, so the app asks once. If consent has
   already been given but the record waits for another one, the app does not ask
   again and writes into the vault check what is missing. Answers and edits of a
   device that was removed later are in force up to its last accepted record.
7. The records of a removed device make nobody wait. The removed device itself
   erases nothing: it shows who removed it and can issue its own variant of
   access with a YubiKey or the sheet, or, if the vault has neither, with the
   password. Otherwise a thief with the password would erase the vault by
   "removing" all your devices. Such an answer always sets a new password. A
   device that sees both variants and has not yet accepted either does not
   choose by itself. It writes: "The device list was changed in two places",
   shows where and when each was made and whom it removes, and asks for the
   password only after the owner has chosen. Otherwise the previous password,
   entered out of habit, would lead it away to the thief.

If access was changed on two devices at once, each stays on its own variant, and
nothing is deleted until the decision. The app shows the differences. The
removals from both variants add up. The owner confirms each addition separately.
A suspicious variant can be discarded as a whole. To reconcile the variants, a
YubiKey or the sheet is needed: a thief could know the password too. If the
vault has neither, the owner chooses one variant and connects the devices with
the other to it anew: they bring their edits with them. Reconciling keeps the
edits from both variants. Log records sealed in the epochs of a discarded
variant are counted only if they are already in the snapshot of the accepted
access file. No device counts the others, even if it knows their key: records of
a thief can be among them, and a new device does not have that key. A remaining
device that worked under such a variant starts from this snapshot after the
choice, like a device that returns after a long silence: it closes its log
generation and repeats its own edits in a new one, sealed with the key of the
accepted variant. A provisional change that was undone is a discarded variant
too. A variant that only adds something new gives way to an access change: all
devices accept the latter as usual, and the addition is repeated.

### Which access file is accepted

A device accepts only a file that continues the accepted one and meets the
conditions below. The rest is rejected without a question. If a rejected file
was signed by a device from the accepted one, the app reports it. Otherwise it
is visible only in the vault check. The exception is the answer of a device that
the accepted file removed: the app reports it once with the line "Removed device
X changed the device list by itself". If it was the owner who did the removing,
they choose their own change on the other devices. If it was not the owner, the
app offers to connect this device anew through X.

1. There are signatures of the previous owner key and of a device from the
   accepted file. If the change was made on a new device, the second signature
   is replaced by one from the YubiKey or sheet used to get in on that device.
2. Without new keys a file can only add a device, biometrics, a YubiKey or a
   recovery sheet. The unlock methods file changes in this case: the previous
   methods stay byte for byte, and new ones are accepted only for what was added
   by this same access file. Other devices check this. Any other difference
   requires an access change. A device name is set at connection. It does not
   change afterwards and cannot match the name of another device of the vault.
3. Only an access file with a signature of a YubiKey or sheet from the accepted
   one reconciles two variants. On that signature a device also leaves the
   variant it accepted earlier. If one variant only adds something new and the
   other changes access, the second is accepted. If both variants only add
   something new, a YubiKey and a sheet are not needed: the password with which
   the owner key is opened for signing is enough.
4. A variant that continues an older file is considered only if a device from
   the accepted one signed it.
5. If a device has missed several changes, the signatures are checked on each
   access file in order, and the password and unlock methods only on the last
   one: the previous methods are no longer in the storage. If all the missed
   changes only added something new, the previous methods are compared with the
   last accepted file. Without the password only a chain is accepted in which
   each file adds something new or removes or replaces a YubiKey or sheet. The
   device itself determines what changed by comparing the files: the previous
   devices with their keys and the list of removed ones must stay the same. If
   at least one file does something else, the password is needed. Without it
   there is no way to learn whether the password was changed along the way, so
   such a change stays provisional. If the password does not work the next time
   it is entered, the app writes: "The vault password was changed on laptop X
   together with the YubiKey" and offers "It wasn't me".

### A new device, YubiKey or sheet

- **A new phone.** The existing device, a computer or another phone, asks for
  biometrics or a YubiKey, and if there are none or they are unavailable, for
  the password, and shows a QR code; the new one scans it. The code holds the
  storage address and the sign-in to it, the server fingerprint, the vault
  identifier, the code of its state, the fingerprint of the existing device's
  key and a one-time key. While scanning, it says: "Scan a code only from the
  screen of your own device". The new device puts a request into the storage:
  its public keys and name. The request is authenticated with the one-time key
  and encrypted for the device that showed the code. The vault password is
  entered on the new one, and the existing one checks it, see "Password check"
  below.
- **How the code is protected.** Whoever has peeked at the code will not open
  the vault: without the password their device will not be added. They will only
  be able to guess the password on their side. But the code holds the storage
  sign-in, so before showing it the app warns that it must not be shown to
  others. The code works once and only while this screen is open. For one code
  the existing device answers one request. If a second one has arrived, the code
  is closed, and the app says that someone else has seen it. The new device
  signs in by itself to a cloud with browser sign-in, for example Dropbox. While
  the screen is open, both devices check the storage every 2–3 seconds.
- **A new computer and a phone.** The computer shows the code, and the phone
  scans it. First the storage is connected on the computer: a folder is chosen,
  or one signs in through a browser, or enters a server address, name and
  password. Then the computer puts a request with its public keys into the
  storage and shows a code: the fingerprint of these keys and a one-time key.
  The phone scans the code, finds the request with this fingerprint and asks for
  biometrics or a YubiKey, and if there are none or they are unavailable, for
  the password. While scanning, it says: "Scan a code only from the screen of
  your own computer". It adds the computer only after checking that the vault
  password has been entered on it. The phone passes the vault identifier and the
  code of its state through the storage. The answer is encrypted for the key of
  the computer and authenticated with the one-time key and the vault password,
  which the owner enters on the computer. So the computer will not accept a
  forged vault. There is no storage sign-in in this code, and a photo of it
  gives nothing.
- **Without an existing device.** Any two of the three things will do: the
  password, a YubiKey, the recovery sheet. Decryption by itself does not prove
  that the vault is genuine: anyone can encrypt a secret to the public key of a
  YubiKey. So when a YubiKey or a sheet is added, a marker authenticated with
  their secret is written into the access file: the identifiers of the vault and
  of the member and the hash of the previous access file. The new device
  compares it and the whole chain of access files. There is no need to type in
  the identifier by hand. This does not prove that the copy is the latest, so
  the app shows the date of the last edit and says: the storage could have given
  an old one or a variant created by someone who once had your device and
  password. If the password did not open this copy, but the YubiKey and the
  sheet did, the app says so separately and does not consider the password
  forgotten. If the chain has two ends, the app says: "There are two different
  device lists in the storage", shows where and when each was made, and the
  owner chooses one or reconciles them.
- **The last access change did not arrive whole.** This happens with a folder:
  the computer was lost before the cloud client sent all the files. Then the new
  device opens the last access file for which everything needed is there, and
  says: "The password or the device list was changed, but the change was saved
  only in part. If the password does not work, enter the previous one". After
  getting in it offers at once to change access.
- **A new computer without a phone: six digits.** The storage is connected on
  the new computer and the vault password is entered, and on the existing one it
  is confirmed with biometrics or a YubiKey, and if there are none or they are
  unavailable, with the password. The new one shows a number of six digits, and
  the owner types it on the existing one. The number is computed from the keys
  of both devices and their random numbers. First the new one sends only a hash
  of its data, the existing one answers with its keys and a random number, and
  only then does the new one reveal its own. So the storage cannot pick keys for
  the needed number: it can only guess, with a chance of one in a million per
  attempt. In one attempt the existing device answers one request, and the new
  one accepts one answer. After a wrong number the attempt is closed. After
  three in a row the app offers to connect through a file. The right number is
  not enough: the existing device also checks that the vault password has been
  entered on the new one. Next to the input field it says: "Type only the number
  from the screen of your own computer". Both devices must be online. If the
  vault is in a synced folder, the number will appear when the cloud program
  passes the files.
- **Through a file, for the most careful.** The new computer saves a file that
  holds the same as its QR code. The owner carries it to the existing device by
  hand, for example on a flash drive. The file holds the full fingerprint of the
  keys, so the check does not rest on six digits. The password and the check are
  the same.
- **Password check** is the same for the QR code, the six digits and the file.
  The existing device does not store the password, only a value by which it can
  be checked. With its help it sends a number sealed with the key of the new
  device and the vault password. The new one opens the number with the password
  and returns it. Then the existing one gives its half of the "Password + device
  key" key. Together with the password, the new one opens the owner key with it,
  signs the addition of itself only and erases this key at once. The new device
  sends neither the password nor anything computed from it anywhere: they will
  reach neither the storage, nor a stolen device, nor whoever showed a fake
  code. If there is no value for the check, for example after getting in with a
  YubiKey and a sheet, the existing device asks for the password. All this is
  tied to one connection. Forwarding it to another device is useless. So someone
  whose code or number the owner accepted at someone else's request will not
  connect without the password. But they will be able to guess the password on
  their side, and only a strong password will withstand that. If the password
  did not match, the new device asks to enter it once more and tells nobody
  about it. If there is no right answer while the screen is open, the existing
  one writes: "The new device did not confirm the password. If you were
  connecting a device that is not yours, change the vault password".
- **A new YubiKey or sheet.** The password on any of your devices is enough. The
  owner and epoch keys do not change, and other devices do not ask for the
  password.
- **Entries with confirmation.** So that a new device, YubiKey or sheet opens
  them too, the existing device asks for confirmation once while adding. Without
  it the app says at once that such entries will not open on it.
- **A line about what is new.** Every existing device shows for 7 days the line
  "Phone X was added from laptop Y" and the buttons "It was me" and "It wasn't
  me". A notification also comes once. "It was me" removes the line only where
  it was pressed: otherwise a stranger who knows the password and has sat down
  at an open vault would remove it everywhere. Only the days on which a person
  opened the vault on this device are counted: a call from a script shows the
  line to nobody. The date from the file is not taken into account: whoever did
  the adding writes it.
- **"It wasn't me"** starts an access change, so the password is needed. It
  removes what was added, requires a new password and offers to remove also the
  device from which it was added. The app says it plainly: the added device
  could already have read every entry that is not protected by confirmation.
  Important passwords on sites must be changed too. If a YubiKey or a sheet was
  removed, "It wasn't me" returns the previous list: the previous password,
  YubiKey and sheet are in force in it. Your other devices will show both
  variants, and you choose yours. Edits that they had already sent under the
  undone change reach the rest of your devices after that choice. Until then the
  app names the device on which the choice has not been made.
- After a recovery without existing devices, the app offers at once to remove
  them and change access.

### Confirmation for an entry

This is an optional protection for the most important entries, for example a
bank or the main mail. An open vault gives out an ordinary entry at once. An
entry with confirmation opens only after a YubiKey touch or biometrics, even
when the vault is already open.

The protection is aimed at malware on a computer: it will not be able to take
such passwords unnoticed while the vault is open. Confirmation is off by
default. It can be turned on for any entry.

The title, address and user name stay visible for search. The password, TOTP,
notes, passkey, attachments and hidden fields are sealed once more with the
confirmation key.

- **What to confirm with:** a YubiKey, Touch ID, Windows Hello or phone
  biometrics. In iPhone autofill only biometrics are available, on Linux only a
  YubiKey.
- **How long it lasts:** the owner chooses, the same on all systems. By default
  confirmation is needed every time: it opens one entry, after which the agent
  erases the key. One can choose 1, 3, 5, 10, 15, 30 or 60 minutes, a time of
  one's own up to 60 minutes or an event: until the app is closed, the screen
  is locked, the device goes to sleep or the vault is locked. All this time
  such entries are available to malware too. The app says so when the choice is
  made. At export and at a move to a new vault one confirmation opens all such
  entries. An access change needs confirmation only if the confirmation key
  itself changes.
- **On iPhone** one Face ID check opens both the vault and the chosen entry: the
  system [allows
  this](https://developer.apple.com/documentation/security/ksecuseauthenticationcontext).
- **A new entry without a touch:** such an entry can be added, or a new field
  value written, at once. It is sealed with the public key.
- **An existing entry:** when confirmation is turned on, the previous passwords
  from its history are sealed too, and attachments get new keys. Old copies
  remain without the second protection, so the app advises changing the password
  on the site.
- **Site addresses:** each secret field is sealed in one block together with
  the entry identifier and the addresses for which it was saved, each with the
  rule that was in force then. The agent gives out the field only if the page
  matched by them too. So a compromised device will not attach an existing
  password to its own address. A new address can be added at once, but for the
  previous password it starts to work after confirmation: the app will show who
  added it and when.
- **Turning off** confirmation, when it comes from another device, takes effect
  only after confirmation on this one.
- **A computer without a YubiKey and biometrics** does not open the secret
  fields of such entries. The app warns about this when confirmation is turned
  on. Biometrics of a new device are allowed at connection, with one
  confirmation on an existing one. Later a YubiKey, a confirmation on another
  device or the password together with the sheet allows them.
- **If there is nothing to confirm with,** confirmation cannot be turned on: the
  vault must have a YubiKey or a device with biometrics. If there is only one
  such thing or only one is left after a removal, and there is no sheet, the app
  warns: "Only phone X opens these passwords. If you lose it or change the
  fingerprints or face, they cannot be opened. Add a sheet, a YubiKey or a
  second device".

Changing the confirmation key:

- The key changes when a YubiKey, a sheet or a device with biometrics is removed
  from access. The previous private key is in the new access file, encrypted
  with the new one. So the sealed fields are not re-encrypted: the old ones stay
  readable, and new ones are sealed with the new key.
- If there is nothing to confirm with now, the key stays the previous one, and
  the app reminds to change it. If there is nothing left at all to open it with,
  the app says plainly: "These entries can no longer be opened" and offers to
  create new ones instead. While there is nothing to confirm with, nothing is
  sealed with this key: a new value cannot be written into such entries, and the
  setting "New entries with confirmation" does not work.
- If the vault has a sheet, at recovery the owner key and the sheet together
  open the confirmation key. At each access change the agent moves this
  protection to the new owner key. No confirmation is needed for that.
- A device checks a new confirmation key at the first confirmation: the previous
  one must be inside. Until then new entries are sealed with the previous public
  key. If the previous one is not inside, the app reports tampering: a thief
  could have written such a key in.

Limits:

- A program that reads the agent's memory at the moment of confirmation can get
  the key to all such entries. The rule "one confirmation, one entry" and the
  chosen period rest on the agent, not on encryption.
- On a computer any program of the user can address the YubiKey, and one cannot
  tell from the key who is asking. Windows shows the program name, but it can be
  forged. If the program has tricked out both the key's PIN and a touch, the
  confirmation key opens to it.

## Data format

The vault is stored as a set of immutable files: the edit log of each device and
periodic snapshots. Anything can be changed only by a new file, so cloud clients
create no conflicting copies.

```
<storage>/<vault id>/
  access/<hash>                               access files: members, devices, epoch
  ways/<hash>                                 unlock methods of a member
  join/<hash>                                 join requests
  lock/<device>-<random number>               marker "access change in progress"
  log/<device>/<generation>-<number>-<hash>   log records
  snap/<hash>                                 vault snapshots
  blob/<id>                                   attachments
```

### Access file

The access file says to whom the vault is open. Each new file names the hash of
the previous one, so they form a chain. The hash of the first file is the vault
identifier: by it the genuine vault is told from a forged one.

- **Unencrypted part:** format version, vault, number, hashes of the previous
  access files, epoch number and its check value, snapshot hash.
- **Members:** a permanent identifier, public keys, role, hash of the unlock
  methods file. A personal vault has one member, and that is the owner.
- **Devices:** identifier, whose it is, public keys, date added. The names of
  devices and members are encrypted.
- **Factors:** the public keys of each YubiKey, separate for each role, and of
  each sheet, whose they are, date added, data for addressing the YubiKey and a
  marker about the vault authenticated with the factor's secret. Who added them
  is seen from the signature of the access file in which they appeared.
- **Guessing cost** for unlock methods: each member has their own. It cannot be
  changed by an ordinary edit.
- **Epoch key,** encrypted separately for each member and each device. Next to
  it are the keys of past epochs, encrypted with the new one.
- **Confirmation key:** the public half and the private one, encrypted for
  YubiKeys, for device biometrics and for recovery.
- **Removed devices** and the last accepted record of each of their logs.
- **Witness:** room for an address and a key, empty for now.
- **Signatures:** the previous and new keys of whoever changed access, and the
  key of their device. A signature of a YubiKey or sheet from the previous
  access file is also needed in the cases from the section "Which access file is
  accepted".

### Log record

A log record holds one or more edits and always takes exactly 4, 16, 64 or 256
KiB.

- **Unencrypted header:** version, vault, device, generation, number, hash of
  the previous record, epoch and its check value.
- **Encrypted body:** records of other devices applied since its own previous
  record, a version counter, the confirmed snapshot, a time for display, the
  list of operations, padding up to the size. A record that waits, cannot be
  read or still has no answer from the owner is not named here: otherwise the
  device's own edit would stop together with it or would make it count without
  the owner's answer.
- **Two signatures of the device** on the hash of all of the above, 3373 bytes.
  About 500 bytes remain for content in the smallest record. That is enough for
  an ordinary edit, because only the other logs that changed are listed, not all
  of them.
- Edits made one after another are gathered into one record, within 2 seconds by
  default. Each edit reaches the disk at once.

The order of checks: size, header, whether the author is known, signatures,
place in the chain, epoch, role of the author, decryption. An error before the
signature check says nothing about the device. Such a file is simply not used.

A record with a valid signature that cannot be decrypted or understood stops its
log and everything that refers to it. A snapshot ends before such a record, so
it is not deleted, and the rest of the work and the access change go on. The app
asks to update: this way an old version of the program will not lose an edit of
a new one. If this did not help, the author repeats the edits in a new
generation, and the owner closes the old log at the last readable record. A
record of an unknown epoch is not an error: it waits for an access file. A
record from an epoch of a discarded variant waits for nothing: if a remaining
device made it, that device repeats the edit itself.

A "generation" is a random number. Before the first sending after a start, a
device compares the end of its log with the storage and the snapshot. If more is
known there, for example after a restore from a backup, it takes a new
generation and carries over to it its edits that are not in the snapshot. It
does the same at any time if a record of this generation that is neither in its
copy nor in the snapshot is remembered by the device itself or named by a record
of another device of the vault: otherwise two records with one number would
appear. A device remembers its own record as soon as it has reached the disk,
before it is sent.

### Operations and merging

The operations: create an entry, set a field, delete, return from the trash,
purge, turn confirmation on or off, set a vault setting, decide the fate of the
records of removed devices, announce a new storage address or a move to a new
vault. An operation on a field names the versions of the field that were in the
author's vault. A log record is applied after the previous record of its log and
all records that it names.

A version counter is in every log record and is signed together with it. It is
one greater than the largest counter among the author's own earlier records and
the records of other devices that the author has applied. A record of another
device that waits, cannot be read or still has no answer from the owner does not
count here: otherwise a removed device could raise the counters of all the
others to the limit with a single record. The counter is needed for one thing
only: to decide which of two independent versions to show as current. The second
stays as a conflict anyway. So the receiving device does not check the counter
and does not stop a log because of it. Otherwise existing devices would reject a
record that a new one accepted, and the vaults would diverge. A value that is
too large is taken as equal to the limit of the format.

1. Edits of different fields are both kept. Lists, that is addresses, tags and
   custom fields, are merged element by element.
2. A new value replaces the versions of the field that are named in the
   operation.
3. If two devices changed a field independently, both versions remain. The
   current one is the one with the larger counter, on a tie the larger device
   identifier, then the hash of the log record. The second is marked as a
   conflict and is kept until the owner chooses one; the history setting does
   not touch it. The version not chosen goes into the history of the entry. The
   app asks only about the password, TOTP, keys and notes; in other fields the
   second version is in the history at once.
4. An edit is stronger than a concurrent deletion: the entry stays.
5. What is deleted stays in the trash for a set period, 30 days by default.
   "Purge" names the versions it removes; an edit or a return that is not among
   them is stronger.
6. A device erases content only when the deletion has been in force on the
   device itself for no less than this period and when the others have confirmed
   it. Until then a purged entry is visible in the trash with a note of who
   purged it, and it can be returned. A device that is silent longer than a set
   period, 90 days by default, is not waited for.
7. If a device was changing or is returning an already purged entry, it creates
   it anew as a whole from its own copy, together with the attachments.
8. Clocks and periods do not affect the computation of the vault. Only erasing
   depends on them. Shortening a period does not act on what is already deleted.
   If devices have set different periods, the longer one is in force.

The same set of operations gives the same vault in any order of delivery.

### Entries

- **Types:** login, note, card, personal data, SSH key, passkey. TOTP is stored
  as a field of a login.
- **Login:** title, user name, password, addresses with a matching rule, TOTP,
  notes, custom fields, tags.
- **Addresses:** each can have a rule of its own, see the section "Address
  matching". The address of an Android app consists of the package name and the
  fingerprint of its signature.
- **History:** the previous passwords of each entry with dates, the last 20 by
  default. Extra previous passwords are removed by the "purge" operation, so the
  contents of the vault do not depend on clocks. It does not touch a password
  younger than the trash period.
- **Attachments:** the entry holds the name, size, key and hash of the file. The
  file itself is stored separately.
- **Limits:** an entry is up to 64 KiB, and the vault is designed for 10,000
  entries.
- A field or type from a newer version is kept as it is and is shown with a
  request to update the app.

### Snapshot

A snapshot holds the state of the vault at the given ends of the logs. It is
encrypted, signed by a device and padded to a multiple of 64 KiB. For 1000
entries this is 256 KiB by a calculation on synthetic data, without history.

- A snapshot is created at every access change and when the log has grown since
  the previous snapshot, by default by 256 records or 1 MiB. It is made by the
  device whose record crossed the threshold.
- For each field it keeps the current versions and their numbers, so a late edit
  merges the same way as before the log was compacted.
- Each device computes the state at the same point by itself and compares the
  hash. The snapshot carries over the sealed fields of entries with confirmation
  byte for byte, so they are compared too. On a mismatch the snapshot is not
  used, and the app reports it.
- A new or returned device cannot recompute a snapshot. It takes only the
  snapshot named by the access file in force, or a later snapshot of the same
  epoch that the other devices that are not removed have confirmed, except the
  long silent ones. Who has been silent for long is seen from the signed header
  of the snapshot: it records when each device last wrote. If someone has not
  confirmed the snapshot, the app shows who it is and when they were online.
  When connecting by QR code there is no such warning: the state code covers the
  snapshot too.
- In its next log record, a device confirms a snapshot and the deletions that it
  has applied. If there are no edits, it writes a record with only the
  confirmation. Old records are deleted when all have confirmed the snapshot. In
  a folder this needs at least one other device, see step 5 in the section
  "Access change".
- A device confirms a snapshot only if it covers everything that the device has
  already confirmed or done; the snapshot from an accepted access file counts as
  confirmed. So of two snapshots made at the same time, all will confirm no more
  than one, and cleanup goes only by it. If neither is confirmed, the old
  records remain, and the next snapshot will cover both. A "later" snapshot
  means exactly this everywhere: it covers the previous one.
- A device silent longer than the set period is not waited for. On returning, it
  starts from the snapshot and adds its edits that are not in it. A record of
  another device that it has, but the snapshot does not, it considers purged: it
  shows it in the trash and erases it after the trash period.

### Attachments

An attachment is stored as a separate encrypted file. The format is described
and tested in the first subproject. Attachments appear in the interface in
subproject 9.

- **Key:** each attachment has its own random key and identifier. In an entry
  with confirmation the attachment key is sealed together with the secret
  fields.
- **Blocks of 64 KiB:** the block number and the total file length are part of
  the check. So blocks cannot be reordered, repeated or cut off.
- **The hash** of the encrypted file is in the entry and is compared before
  showing. So a removed device that knows the old key will not slip in another
  file.
- **The size** is padded up to a step, not less than 64 KiB and not more than
  12% on top for large files. The storage does not see the exact length of a
  file.
- **Identical files are not merged:** otherwise the storage would learn of the
  match.
- **Order:** the record about an attachment gets into the log only after the
  file is uploaded and checked. Other edits do not wait for it.
- **Replacement and deletion:** a new version is a new file. The previous one is
  deleted when the record about it is finally purged on all devices.
- **Opening:** the decrypted file goes into a temporary folder with owner-only
  permissions and is deleted on closing or locking. The program that opened it
  may keep a copy of its own, and the app says so.
- **An access change** does not re-encrypt attachments. A removed device could
  have downloaded them earlier and will be able to download them later if it
  still has the storage sign-in. It will not get the keys of new attachments.
- **Format limit:** 1 GiB per file.

## Sync

The storage only accepts and returns sealed files. Each device keeps a full
local copy and works without a network.

### Exchange

- The sync process works with any storage through one interface, see the section
  "Storage interface".
- First the access files are downloaded, then its own edit goes out. Edits of
  other devices are requested as soon as the vault is opened or the app is
  returned to, and after that as the storage allows.
- **How the app learns of the edits of other devices.** It asks WebDAV, SFTP, S3
  and B2 itself, once a minute by default. Dropbox reports a change almost at
  once: the app keeps a [pending
  request](https://docs.dropboxapi.com/dropbox-api/docs/detecting-changes) open.
  If that fails, the timer works. In a folder on a computer the OS reports a
  change, but on a network drive [there may be no
  messages](https://docs.rs/notify/latest/), so in any folder the timer always
  works.
- **The interval** is changed in the settings. It applies only to the timer:
  where the storage reports by itself, the waiting goes on while the app is
  open. The app does not offer to check more often than the storage allows.
  "Manually" turns off both the timer and the waiting. What remains is the check
  on opening the vault, the "Check now" button, the check before one's own edit
  and the connection screen.
- A file counts as sent when it has been read back or the hash reported by the
  storage has been compared. For a folder the app writes "written to the
  folder", not "sent": from there the cloud client carries the file.
- A file that has not arrived yet or has not arrived whole is considered not
  arrived. The device waits for it and works with its own copy. The author of
  such a file uploads it again.
- Identical names and folders, which happen in Google Drive, are merged.
- The local copy is separated from the synced folder. A cloud client cannot
  spoil the only instance.
- Files of the local copy are for their owner only: on macOS and Linux 0600,
  folders 0700. New files and folders in a storage folder get the rights of the
  folder they lie in, as far as the system and the server allow it, so everyone
  for whom that folder was opened can use the vault there. A storage holds only
  sealed files and is not trusted anyway.
- Symbolic links inside a storage folder are not followed: otherwise whoever
  writes there could lead the app to files elsewhere. On Windows a link put
  there at the very moment of an operation can still do that. The chosen folder
  itself may be a link, so whoever can replace it, that is, write in the folder
  above it, is trusted.
- Only the agent deletes files, through a list for deletion, and only what has
  entered a checked snapshot. Exceptions: previous unlock methods, join
  requests, markers of an access change, its own partly downloaded files, and
  attachments whose record is finally purged on all devices. Previous unlock
  methods are removed by any device that has accepted the new access file.
- At every exchange a device checks that the storage has everything needed for
  recovery: access files, the unlock methods in force, the snapshot on which the
  log rests, the records after it and the attachments that are on this device.
  What is missing or has a different size, it puts back from its copy and writes
  about this into the vault check. While it sees a newer access file that it has
  not yet accepted and has not rejected, it puts nothing back. Once a week it
  reads these files, except attachments, again as a whole and compares the hash.
  For this the local copy keeps them byte for byte. If the storage did not
  answer or some of the files could not be read, the vault check writes "Not
  everything was checked" and does not call the vault sound.
- At a move to another storage the new address is written into the log of the
  old one. The other devices see it and offer to switch. Otherwise one vault
  would live in two places.

### When a lock is needed

Ordinary edits go without a lock file. Each device writes only into its own log
and only new files, so nothing can overwrite another device's data. A lock would
do harm here: without a network it cannot be checked, and after a failure it
would be left hanging.

A lock is needed in two cases:

- **Access change.** If access is changed on two devices at once, two variants
  result, and they can be reconciled only with a YubiKey or the sheet. So a
  device, when it has collected from the owner everything needed and is ready to
  send, puts its signed marker into `lock/` and lists this folder. If there is a
  fresh marker of another device there, it removes its own and shows which
  device is changing access. If there is none, it downloads the access files
  once more, performs the change and removes the marker. It does the same when
  it adds a device, a YubiKey or a sheet and when it repeats a change after a
  failure.
- **Local copy.** Only one program writes into it at a time. A file lock by
  means of the OS sees to this. If a program has crashed, the OS releases the
  lock itself. The lock is held only for the time of one write: iOS terminates
  an app that fell asleep holding it.

Rules for the marker:

1. It prevents an accidental coincidence but does not protect against an attack.
   Security rests on the rules of accepting an access file, even if the storage
   hid the marker or returned an old one.
2. A marker that a waiting device has seen for longer than 10 minutes by its own
   clock is considered abandoned. If the sending takes longer than 5 minutes,
   the device puts a new marker and removes the previous one. The owner can
   continue sooner; the app warns about the risk.
3. If two markers appeared at the same time, both devices step back, and the
   owner repeats the attempt.
4. A conditional write "create only if there is no file" is not required: not
   all storage supports it. For example, Backblaze B2 [answers it with an
   error](https://github.com/ClickHouse/ClickHouse/issues/127483).
5. In a cloud client's folder a marker arrives with a delay and does not save
   from a simultaneous change. The app says so before an access change.

### Storage

On a phone the app connects to the cloud directly. A folder is supported only on
a computer, so when the storage is chosen it says at once: "computers only" or
"computers and phones".

**The first set:**

| Storage | Computer | Phone | Particulars |
| --- | --- | --- | --- |
| A local folder, a network drive, a folder of any sync program | Yes | No | The sync program decides when a file reaches the other devices |
| WebDAV: Nextcloud, NAS | Yes | Yes | No need to register an app with the service |
| S3: AWS, R2, MinIO and others | Yes | Yes | The same |
| Backblaze B2 | Yes | Yes | The same code as for S3, with ready settings. [By default B2 keeps deleted files as old versions](https://www.backblaze.com/blog/backblaze-b2-lifecycle-rules/). With a rule that hides files by age the vault does not work: it will hide the live ones too |
| Dropbox | Yes, as a folder too | Yes | Permission only for the [app folder](https://www.dropbox.com/developers/reference/devguide); the folder on the computer must lie inside it, otherwise the phone will not see it |
| SFTP | Yes | Yes | Any server of your own with SSH will do. The server key is compared at the first connection and remembered. A command line on the server is not needed |

**The expansion list.** No order is set. Each is added separately through the
storage interface:

| Storage | Through what | What is in the way or what to keep in mind |
| --- | --- | --- |
| Proton Drive | [The official SDK](https://github.com/ProtonDriveApps/sdk) or [the command-line tool](https://proton.me/blog/proton-drive-cli) | The SDK is not yet ready for third-party apps; Proton asks not to poll the service often |
| Google Drive | OpenDAL | The `drive.file` permission [sees only the files of the app itself](https://developers.google.com/drive/about-auth); identical names are possible |
| OneDrive | OpenDAL | Permission only for the [app folder](https://support.keepassium.com/kb/sync-onedrive/) |
| iCloud Drive | Code in Swift | Apple devices only; iOS [does not download files by itself](https://developer.apple.com/library/prerelease/ios/documentation/General/Conceptual/iCloudDesignGuide/Chapters/DesigningForDocumentsIniCloud.html) |
| pCloud, Koofr, Yandex Disk | OpenDAL | Not tested |
| Box, MEGA | Our own code | Not tested |

The owner manages the access to the storage, its trash and old versions of
files. The app does not interfere with other services and gives no advice about
them. This does not open the vault: a removed device will not read new entries,
and the files it has erased will be put back by the others.

### Storage interface

All storage is connected through one narrow interface. A storage knows nothing
about the vault and the keys, and the rest of the code does not know which
storage is connected.

```
pub trait Provider: Send + Sync {
    /// What this storage can do, see the "Properties" table.
    fn facts(&self) -> &Facts;

    /// Names and sizes of the files of a folder, in pages. `next` continues
    /// from the place where the previous page ended.
    async fn list(&self, dir: Dir, next: Option<Next>) -> Result<Page, Failure>;

    /// A whole file. If it is longer than `limit`, the download is aborted.
    async fn get(&self, name: &Name, limit: u64) -> Result<Vec<u8>, Failure>;

    /// A part of a file. Needed only by attachments.
    async fn get_part(&self, name: &Name, from: u64, len: u64) -> Result<Vec<u8>, Failure>;

    /// Puts a file. Under its name it appears only as a whole. Where the
    /// service does not promise this, the storage writes under a temporary
    /// name and renames by itself. A repeat is safe: one name always means
    /// the same bytes.
    async fn put(&self, name: &Name, body: Body<'_>) -> Result<Stored, Failure>;

    /// Deletes a file. If it is already gone, that is success.
    async fn remove(&self, name: &Name) -> Result<(), Failure>;

    /// Waits for changes after the mark `since` no longer than `limit`.
    /// Without a mark it returns the current one at once: it is taken before
    /// `list`, so as to miss nothing. One that cannot wait says so in `facts`.
    /// `limit` is a request: the service may answer later and ask for a pause.
    async fn wait(&self, since: Option<Mark>, limit: Duration) -> Result<Waited, Failure>;
}
```

This is a sketch. The exact types will be defined in subproject 1. A `Name` is
created only from the names of our format, so a storage cannot go outside its
folder. There is deliberately no renaming, replacement or conditional write in
the interface: servers behave differently here, and some WebDAV servers [accept
a condition and do not honor
it](https://github.com/apache/opendal/blob/main/core/services/webdav/src/docs.md).

**Properties.** The differences between storage are described by data, not by
checks like "if this is Dropbox":

| Property | What it affects |
| --- | --- |
| When a file is visible to others: right after the answer or unknown when | Whether to write "sent" or "written to the folder"; when to delete the previous unlock methods |
| Whether a new file is visible in the list at once | Whether the access change marker works |
| How often it can be asked and how many requests to send at once | The default check frequency |
| Whether it reports changes by itself | Whether to wait for a message or check by a timer |
| Which hash it reports | Confirming a sending without downloading again |
| The largest file | The limit for attachments |
| Whether it gives the list of the whole vault in one request | How many requests each check takes |

The app does not take the declared properties on trust. On connection it puts a
probe file, lists, reads and deletes it.

**Errors.** A storage translates any answer of its own into one of these kinds:
no connection, wait this long, sign-in expired, no permission, no space, no such
file, file too long, the wrong server, storage unavailable, other (with the text
from the service). The reaction to each kind is one for all storage. "The wrong
server" means that its key or certificate has changed: the exchange stops and
does not repeat by itself. "Storage unavailable" means that a drive is not
connected or there is no vault folder: the app puts nothing back there and
deletes nothing.

**The common layer.** Repeats with a growing pause and a limit on their number,
a limit on simultaneous requests, timeouts, OAuth sign-in with PKCE, keeping of
access keys and checking of the file list are written once. A storage only
translates the actions of the interface into requests of its service. Storage
passwords and keys are in the OS keystore and are tied to the server address, so
that a substituted address does not send them to a foreign server; they are read
by the sync process, the QR code screen after the owner's confirmation, and on
iPhone the autofill module too. If there is no keystore, they are in an
owner-only file, and the app warns.

**How to add a new storage:**

1. Implement `Provider` as a separate crate in `providers/`.
2. Describe it: name, connection fields, sign-in method, supported OSes. The
   form in the app and the command in the command line are built from this
   description.
3. Pass the common test suite.
4. Add a line to the registry. Nothing else in the program changes.

The interface can also be implemented in Swift or Kotlin through UniFFI. This is
needed for iCloud Drive and, possibly, the Proton SDK.

**What we use.** The [Apache OpenDAL](https://github.com/apache/opendal) library
already handles S3, B2, WebDAV, Dropbox and most of the expansion list. It works
behind our interface and only in sync. The price: more than a hundred crates and
incompatible changes in almost every 0.x version, so the version is pinned. If
it does not fit some service, we write our own code for it. We write the local
folder and SFTP ourselves, SFTP on top of the russh library. Over SFTP, OpenDAL
writes straight into the final file, and a broken connection can spoil it, and
it looks for the server key in the system known_hosts file, which a phone does
not have.

### What is taken from Clatra for storage

From Clatra we take code and experience of working with a folder that another
program syncs.

| What | Where | How we use it |
| --- | --- | --- |
| A narrow disk interface with the guarantees of each operation described | `storage/disk.rs` | A model for `Provider`; the code itself goes into the `disk` crate, which the "local folder" storage uses |
| A test disk that breaks on a chosen operation | `storage/testing.rs` | The same kind of test storage: a break at every step |
| A model of a cloud client with conflict copies | `manifest-sim/sync.rs` | Folder tests. The code is under GPL: it is read, not copied, and we write it anew. We add: files leave one at a time in any order, deletions go through but uploads do not |
| Service files of clients, stubs of files not downloaded, names of partly downloaded ones | `storage/layout.rs` | Not to consider them foreign, lost or spoiled |
| Names are compared exactly, including case | `storage/layout.rs` | A copy like "name (1)" is not used but is shown in the vault check |
| A lesson from the fix `f5bb9b3`: an extra file cannot be told from one that has not arrived yet | Clatra history | Nothing is deleted because it looks unneeded. Only what has entered a checked snapshot is deleted, apart from the exceptions in the section "Exchange" |
| A folder that the client created anew must be written to disk once more | Fix `b30fb45` | The same rule in the "local folder" |

### Why not through "Files" on iOS

A vault is a folder with many files, and not all clouds let one choose a folder.

- **iOS:** Dropbox [answered that choosing a folder is not
  supported](https://www.dropboxforum.com/t5/Dropbox-API-Support-Feedback/iOS-Document-Picker-greyed-out/td-p/374480).
  Google Drive and OneDrive [are not available for
  choosing](https://github.com/dongdongbh/Mindwtr/issues/210), according to
  reports of users of one of the apps.
- **Android:** Google Drive [does not give apps access to a
  folder](https://community.cryptomator.org/t/cryptomator-not-usable-without-webdav-or-not-listed-cloud-storages/11933/16),
  according to a message on the Cryptomator forum.

The information about choosing a folder is partly old and taken from forums.

The fallback is an "exchange file": the whole contents of the storage as one
file that can be opened through "Files" from any cloud. Vault files are
immutable, so two variants of such a file are combined without loss. What is
already covered by a snapshot or replaced by a new access file does not come
back on combining. We are not making it now: the storage of the first set
connects to a phone directly.

### Sync on a phone

- Entries are available at once from the local copy. Changes are downloaded in
  parallel.
- An edit leaves at once. While it has not left, the app shows the number of
  unsent edits.
- Background checking is turned on in the settings. The OS does not promise when
  it will run, and the app says so.
- The autofill module saves a new password into the local copy and at once sends
  it by itself: it is one small file. If that failed, the app will send it, in
  the background or at the next opening. While the password is only on this
  phone, the module reminds of this at every opening.
- The autofill module has its own log generation. So it and the app cannot
  create two records with one number.
- The cloud sign-in goes by OAuth with PKCE if the cloud supports it. The cloud
  access key is in the OS keystore apart from the vault keys. Its leak does not
  open the vault but lets one delete files.
- If the password is needed after an access change, the autofill module goes on
  filling from its copy until the owner enters it. If biometrics are
  unavailable, the module asks to open Capsella and enter the password there:
  the iPhone module does not have enough memory for Argon2id and a large vault
  together.

### Device memory

A device stores outside the storage: the end of each log, the current access
file, the last snapshot, the epoch number. By these data it notices tampering.

| What the device saw | What it does |
| --- | --- |
| A log is shorter than the known one, but a checked snapshot covers everything missing, and the snapshot itself is in place | Nothing: this is ordinary compaction |
| The snapshot on which the log rests is not in the storage | Puts it back from its copy and writes about this into the vault check |
| Records are missing that are not in the snapshot either | Checks once more, then reports a rollback, works with its own copy and offers to put the missing ones back into the storage |
| A record that the device has already applied is gone from its copy or damaged, and it is not in the snapshot | Downloads it again. If it is not in the storage either, checks once more, then reports whose record is missing |
| A record with a number that is already covered by a snapshot | Does not apply it a second time |
| A record of another device refers to a record that does not exist | Reports that the storage is not giving something; waits |
| Two different records with one number | Keeps both branches, reports |
| Unfamiliar records under its own name appear even after switching to a new generation | Reports and connects anew |
| A file with a wrong signature or from an unknown author | Does not use it, does not delete it, shows it in the vault check. Checks a file from an unknown author again after every accepted access file: a record of a new device may arrive before the access file that adds it |
| An old or a second variant of the access file | Stays on the accepted one and reports by the rules of the section "Which access file is accepted" |
| Its own memory is gone | Reports and connects anew, as a new device |
| A record of an unknown epoch without an access file, or other devices have long not named the records of this one | Reports: the storage may be hiding an access change |

An alarm does not block reading passwords and deletes nothing.

### Witness

A device that sees the vault for the first time has nothing to compare with.

- **In the first version:** at connection through an existing device, that
  device passes the state of the vault itself. At recovery without it, the new
  device shows the date of the last edit and who made it, and the owner decides
  whether this is an old copy.
- **Later:** a separate witness service stores the number and hash of the last
  state and signs the answer. It does not see the contents. Room for its address
  and key in the access file is provided from the start.

## Sharing

Sharing will appear in subproject 10, but the format is designed for it from the
first version. What is shared is not a single entry but a vault: a shared vault
has its own keys, log, members and place in the storage.

### What is built in from the start

- **Several vaults.** From the first version the agent, the app and the command
  line tell vaults apart by identifier. An owner can have a personal vault and
  any number of shared ones. One unlock opens all the vaults of this device,
  unless the owner has chosen otherwise.
- **Members and roles.** They are in the access file, and the role of the author
  is checked for every log record. The roles: owner, manager, editor, reader. In
  the first version only one member is possible, the owner.
- **Separate unlocking.** Each member has their own unlock methods file, their
  own password, their own YubiKeys and sheet. Members do not learn each other's
  secrets.
- **Refusal by an old program.** If an access file with a valid signature
  continues the accepted one and names a second member or an unfamiliar role,
  the first version asks to update and works with its own copy. A file without a
  valid signature affects nothing.

### How it will work

1. A new member puts a request with their keys into the storage, and both sides
   compare the fingerprint.
2. A manager assigns a role and writes a new access file.
3. To share an entry, it is copied or moved into a shared vault.
4. Excluding a member is an access change: new keys and a new snapshot. They
   could have kept what they read, so the app offers to change the passwords
   themselves.

A server of one's own is not needed, but all members need access to one storage:
WebDAV, S3 or a shared folder. A permission only for the app folder may not do
for this: in OneDrive it [does not open others' files and shared
ones](https://support.keepassium.com/kb/sync-onedrive/). The format
specification includes rules for roles in advance: who can confirm snapshots and
change settings, what happens to edits when a role is lowered, how a member's
request differs from a device's request, what a member changes themselves and
how the others accept an access change made by someone else. A dispute between
two managers is described in subproject 10.

## Recovery

Recovery needs the storage or a full copy of the vault and any two of the three
things: the password, a YubiKey, the recovery sheet. The owner sets up a YubiKey
and a sheet if they wish. The vault itself is not in them. If it is on only one
device, with neither storage nor a full copy, the sheet and the YubiKey will not
bring it back. The app says so when they are added and offers to connect storage
or save a full copy.

### Recovery sheet and YubiKey

- **Recovery sheet:** one PDF. It is saved, printed or both. On it are a QR code
  and 24 words with one secret, 32 random bytes, and the storage address. What
  will be needed for recovery is printed there too: the sign-in to the storage
  at this address and the sheet itself together with the vault password or a
  YubiKey. Nothing needs to be filled in on the sheet. After a move to another
  storage the app offers to create the sheet anew. The old sheet works until the
  next access change, at which it is not ticked by default, so the app asks to
  destroy it. Neither the vault nor the password is on the sheet, so it need not
  be updated after ordinary edits.
- **YubiKey:** better two, a main one and a spare one, or one together with the
  sheet.

Keep the sheet apart from the YubiKey: together they open the vault without the
password, only the key's PIN remains. The app warns if the sheet is saved to the
same place where the vault is: next to it, it protects almost nothing.

### Scenarios

| What is lost | What is needed | How it ends |
| --- | --- | --- |
| One device | The password on another device | The device is removed, access is changed |
| The device secret, the device itself is intact: the TPM was reset, data was moved to a new phone | Another device of your own or two of the three things: the password, a YubiKey, the sheet. If there is neither, the vault is lost | The local copy is opened in place together with the unsent edits, the device is connected anew |
| All devices | The storage and two of the three things | The vault is opened on a new device, the previous ones are removed, access is changed |
| All devices and the YubiKey | The storage, the password, the sheet | The same |
| The password | A device that still opens with biometrics or a YubiKey; if there is none, a YubiKey and the sheet | A new password, see the section "Forgotten password" |
| The sheet or one YubiKey | The password on your own device | A new sheet or key; the old one does not work |
| The YubiKey PIN is forgotten or blocked | The same as for a lost YubiKey | After eight errors the key can only be reset; its logins to other sites will be gone with it |
| All YubiKeys and the sheet, the device is intact | The password on the device | A new YubiKey or a new sheet is added; the old ones do not work. Only biometrics saves the entries with confirmation |
| The storage | Any device | The vault is uploaded to a new storage; the attachments that are not on the device are listed |
| All devices and any two of the three things: the password, a YubiKey, the sheet; or all devices, the storage and the full copy | Nothing will help | The vault is lost |

If the app has found a copy of the vault, but there is no device secret, for
example after data was moved to a new phone, the first thing it writes is: "This
copy will not open here. If you still have the previous device, do not erase it:
connect this one through it".

For a loss there is one button, "I lost a device", and two screens. On the first
the owner ticks everything that is gone: a device, a YubiKey, the sheet. On the
second they enter the password and answer whether it could have been seen; if
yes, they set a new one at once.

### So that this works

1. The first start takes three screens: password, storage, recovery sheet or
   YubiKey. A ready password of six words can be taken. The storage can be put
   off: "only here for now". The third screen can be skipped. The rest waits in
   the "What else to set up" list and does not pop up by itself, and the app
   will offer biometrics at the first lock.
2. The app itself checks the sheet: it reads the saved file, downloads the vault
   from the storage and makes sure that it opens. Once in 6 months it asks to
   find the sheet and the spare YubiKey and check them. A full trial recovery is
   available by a button.
3. So that the password is not forgotten, the app sometimes asks for it instead
   of biometrics or a YubiKey: a day after a change, after a week, after two,
   then once a month. A mistake returns to the start. The request can be put
   off: a forgotten password must not lock a working device. After a reboot the
   password is not needed. Only the "Strict" lock set requires it.
4. On request it exports a full encrypted copy of the vault as one file to keep
   without a cloud. The copy is ready only when it has all the attachments.
   After an access change an old copy opens only with the previous methods. The
   app writes this next to the date of the copy.
5. The app asks a question only if it cannot go on without an answer. If there
   is something for the owner to do, it shows one line, the most important one.
   The rest it silently writes into the vault check.

### Forgotten password

On a device that still opens with biometrics or a YubiKey there is a "Forgot
password" button. The owner confirms once more that it is them and sets a new
password. If both a YubiKey and the sheet are at hand, they open the owner key,
and the password is changed in the usual way. If not, the owner key cannot be
opened, so a new vault is created inside. For the owner it looks like a password
change, but there is a difference: the previous YubiKey and sheet will not open
the new vault. The app says so before the start: "After the password change the
sheet of 3 May and YubiKey Blue will stop opening the vault. They will have to
be added again".

1. The new vault gets a new password and new keys. The YubiKey and the sheet, if
   there were any, are added again. Until this is done, the app shows a line
   about it. The old sheet is destroyed.
2. Before the transfer the device downloads everything new from the storage. If
   storage is connected, the transfer does not start without a connection to it.
   Entries, history, trash, attachments, settings and the device list pass into
   the new vault: their public keys are already known. The owner sees the list
   and ticks, as at a password change. Entries with confirmation pass after one
   confirmation. If there is nothing to confirm with, they are listed in a
   report.
3. A record of the move, signed by this device, goes into the log of the
   previous vault. The others show: "The password was changed on phone X" and
   switch to the new vault only when the owner enters the new password on them.
   They bring with them their edits made before that. The edits that stayed in
   the previous vault are picked up by any device of the new one: the keys for
   reading them pass into it. Only the edits of the devices that the owner
   ticked are applied by themselves. About the edits of the others the app asks,
   as about the records of a removed device. If the previous password opened the
   new vault, the device writes "The password was not changed" and waits for an
   answer: the owner set a different one. A device that opened only with the
   forgotten password is connected anew. Its edits are kept too. Without the new
   password the other devices do not switch: this way a thief with one unlocked
   device of yours will not lead them away.
4. The previous vault stays until the owner deletes it. Before the deletion the
   app lists the devices that have not switched yet and the entries that were
   not transferred.
5. The vault is transferred the same way if the format has changed before the
   freeze. The whole procedure is first checked by a protocol model.

## Platforms and autofill

The Rust core is one for all. Swift, Kotlin and TypeScript remain only where the
system or the browser does not accept Rust.

| Platform | Interface | Autofill | Limitations |
| --- | --- | --- | --- |
| macOS 14+ | Slint | Browser extension; an AutoFill module in Swift for Safari and apps | Apple signing and notarization are needed; a new password from Safari is saved by hand: there is no system request for third-party programs |
| Linux | Slint | Browser extension; copying and input emulation | There is no system interface for password managers |
| Windows 11 | Slint | Browser extension; later a passkey plugin; input emulation | The plugin accepts only passkeys |
| Android 11+ | Jetpack Compose | Autofill for forms in apps and on sites: [Chrome fills them through it](https://android-developers.googleblog.com/2024/10/chrome-3p-autofill-services.html). On Android 14+ also Credential Manager for passkeys and the apps that call it | A shim in Kotlin; the system does not report the port and path of a page; in Chrome third-party autofill has to be turned on in its settings, the app leads there |
| iOS 17+ | SwiftUI | Credential Provider | About 120 MB of memory is available to the module, NFC is not available in it. The system can offer to save a password [since iOS 26.2](https://developer.apple.com/documentation/authenticationservices/assavepasswordrequest). A YubiKey in the app works over NFC, and over a cable it depends on the key firmware and the iOS version |

**The suggestions above the iPhone keyboard** are on. They can be turned off.
For them the app gives the system [site addresses and user names, but not
passwords](https://support.apple.com/guide/security/sec6319ac7b9/web), and this
list is stored on the phone. Without suggestions every login requires extra
taps. The app explains this with a line under the switch, and on turning off
erases the list. Which entry to show is decided by the system itself, and it
compares [only the common domain of the
site](https://bitwarden.com/help/uri-match-detection/), and it does not tell the
app the page address when a suggestion is chosen. So the rule "host name" works
there as "site with subdomains". Entries with the rules "starts with", "exact
address", "regular expression" and "never" do not get into the suggestions. They
are chosen in the window of the app. AutoFill on macOS needs such a list too.

### Desktop interface

Slint is chosen: it has fewer dependencies, uses less memory and keeps a stable
API longer. The comparison with the closest alternative, GPUI Kit, was made on
24 December 2026 from source code and others' measurements.

| What we compare | Slint 1.19 | GPUI Kit 1.1 on GPUI 0.3 |
| --- | --- | --- |
| Ready elements | The basic ones: lists, a table, fields, menus | [More than 75](https://github.com/longbridge/gpui-kit): also forms, notifications, a settings screen, a command palette |
| Language | `.slint` markup and Rust | Only Rust |
| Password field and screen readers | [Gives out the password as it is](https://github.com/slint-ui/slint/blob/v1.19.1/internal/compiler/widgets/fluent/lineedit.slint#L14) | Hides it, there is a test |
| Interface tests | There is a library, but it is internal and has no promise of stability | Included in the kit, they check accessibility too |
| Proven in large desktop programs | Little, the main use is embedded screens | GPUI in the Zed editor, Kit in Longbridge Pro |
| Idle memory on Slint 1.18.1 and GPUI Component 0.13, [an independent measurement](https://github.com/HeyVasily/rust-desktop-comparison) | 10 MiB Windows, 16 macOS, 17 Linux | 23 MiB Windows, 28 macOS, 155 Linux without a graphics card |
| API stability | 1.x since 2023 | Kit 1.x since 14 December; GPUI has [53 notes on breaking changes](https://github.com/zed-industries/gpui/tree/main/release_notes/breaking) for the next release |
| Third-party crates | From 239 to 334 depending on the OS | From 368 to 499 |
| Tray icon | Built in | A third-party crate is needed |
| Without a graphics card | Draws by itself | Only through software emulation |
| License | GPLv3, or a free one with attribution, or a paid one | Apache 2.0 without conditions |

Input in different languages and screen reader support are in both, and both
take almost no processor when idle. We rejected egui: new releases break
compatibility. We rejected iced: there is no screen reader support. We rejected
separate interfaces in SwiftUI, GTK and WinUI: three would have to be written.

Rules:

1. **A trial before the start.** Subproject 2 begins with a small trial of Slint
   on macOS, Windows and Linux: a list of 10,000 entries, search, an entry card,
   a password field. Screen reader support, input in different languages and
   memory are checked. There are no keys and no rules in the window, so the
   interface can be replaced without touching the rest of the code.
2. **Our own password field.** The standard field of Slint 1.19.1 [passes the
   entered
   password](https://github.com/slint-ui/slint/blob/v1.19.1/internal/compiler/widgets/fluent/lineedit.slint#L14)
   to screen readers as it is, although [AccessKit requires passing only the
   mask](https://github.com/AccessKit/accesskit/blob/main/accesskit/src/lib.rs).
   Our field passes the mask.
3. **A separate process for the vault password.** Neither Slint nor GPUI erases
   the entered text from memory. So the vault password is entered in a small
   separate window, and its process ends right after the input. The window shows
   the keyboard layout and Caps Lock and lets one look at what was entered. The
   YubiKey PIN on macOS and Linux is entered there too. On Windows the system
   window asks for it.

### Browser extension

1. Does not store the vault or the keys. Asks the agent for a list of matching
   entries without passwords, then for one chosen entry.
2. Shows the list in its own window, not inside the page. So a site cannot
   substitute a click.
3. Takes the address from the browser, not from the page, and passes it to the
   agent. The agent decides which entries match, by the rules of the section
   "Address matching".
4. By default it fills only after an action of the owner. Fill on page load is
   turned on in the settings. Does not fill frames of other sites. Fills pages
   without HTTPS only if the owner has allowed it for a particular entry, for
   example for a home router.
5. At the first connection the app and the extension show the same code, and the
   owner compares it.
6. Does not load site icons and sends nothing to the network.
7. Does not use prebuilt third-party JavaScript libraries.

### Address matching

Each address in an entry can have a rule of its own. On import from Bitwarden
[its rules](https://bitwarden.com/help/uri-match-detection/) are kept.
Addresses without a rule of their own get the rule from the settings. The
import screen shows this and lets one choose "site with subdomains" for them:
it is the default rule in a Bitwarden export. Changing the rule in the settings
acts at once on all such addresses, also in entries saved earlier, so the app
first shows how many entries it concerns. In an entry with confirmation, a
wider rule lets the earlier password be used on the new addresses only after a
confirmation.

| Rule | What matches | What for |
| --- | --- | --- |
| Site with subdomains | `example.com` and any of its subdomains | One login for all subdomains |
| **Host name** | The same name and port; an address without a port means the standard port. `www.example.com` and `example.com` count as one name | We recommend it for new entries |
| Starts with | The same protocol, name and port, and the path starts with the given one | Several services on one name |
| Exact address | The whole address together with path and parameters | Rare cases |
| Regular expression | An address that matched the expression | For the experienced, with a warning about the risk |
| Never | Nothing | Do not offer the entry on this address |

When the app offers to save a new password, the owner sees the address as it
will go into the entry. One button saves. Another form and editing by hand are
under the "Change" link. The default form is set in the settings. An example for
the page `https://login.shop.example.com:8443/auth/signin?next=cart`:

| Form | What will go into the entry | What for |
| --- | --- | --- |
| Site domain | `https://example.com` | One login for all subdomains |
| **Host name** | `https://login.shop.example.com:8443` | We recommend it: short and nothing extra |
| Address without parameters | `https://login.shop.example.com:8443/auth/signin` | The "Open site" button leads straight to the login page |
| Full address | Everything, with `?next=cart` and the part after `#` | The login page does not open without parameters |

1. Before saving, the agent checks that the entry will match the page from which
   it is saved. If not, it offers another matching rule. For example, a site
   domain needs the rule "site with subdomains".
2. In the parameters and in the part after `#` there are sometimes one-time
   codes, for example in a password reset link. So when the full address is
   chosen, the app shows them and warns.
3. The protocol is always saved, the port only if it is not standard. A name and
   password written into the address itself are dropped.
4. If the form is in a frame of another site, the address of that frame goes
   into the entry: the password goes there.
5. If there is already an entry on this site with the same user name, the app
   offers to update it or to add the address to it, not to create a second one.
   The previous addresses do not change by themselves.
6. The address form of an existing entry is changed in its card. After an import
   many entries can be brought to one form at once: the app shows a "was → will
   be" list and changes only what is ticked. Addresses with the rules "starts
   with", "exact address" and "regular expression" do not get into this list.
7. On Android the system does not report the port and path. So only the first
   two forms are available there, a saved address means the standard port, and
   the rule "host name" does not compare ports. Entries with the rules "starts
   with", "exact address" and "regular expression" are not offered there by
   themselves; they are chosen in the window of the app.

### Fill on page load

Off by default. The owner can turn it on for chosen entries or for all. Then the
extension puts in the user name and password as soon as the page has loaded, but
does not press the login button. Phones have no such setting: there filling
always starts with a tap.

The price of the convenience: if the site itself is compromised, malicious code
on the page will get the password without the owner taking part. The app says so
when it is turned on and asks for the vault password.

Even in the turned-on mode all the conditions must be met:

1. The vault is open, the page is loaded over HTTPS, the address matched by the
   rule "host name" or "exact address". The other rules do not work here.
2. The form is on the page itself, not in a frame, and its fields are visible.
3. Exactly one entry matches. If there are several, the owner chooses.
4. The entry does not require confirmation: such ones still wait for a touch or
   biometrics.
5. It is a login form, not a sign-up or password change form. A TOTP code is not
   put in by itself.
6. For one opening of a page each field is filled once: many sites ask for the
   user name and the password one after the other. If the vault was opened after
   the page had loaded, filling also happens.
7. The tab is open in front of the owner now. In background tabs filling waits
   until they are opened.

The "fill at once" marker is stored in the entry, and the mode itself is enabled
on each device separately. So a compromised device will not enable it on the
others.

### Agent

- **Locking:** by time and by events that the owner chooses, see the section
  "Settings".
- **Who can address it:** only programs of the same user. On macOS and Windows
  the agent checks the signature of the program. On Linux there is no reliable
  check, and the documentation says so.
- **Frequent handing out:** if many different entries are requested within a
  short time, by default more than 10 in 5 minutes or more than 40 in a day, the
  agent asks to confirm that it is the owner. Fill on page load is counted too.
- **Command line:** gets passwords only after a permission for this terminal
  window. The permission lasts until the vault is locked. Without it any program
  of the user would read passwords through our own command. Everything that runs
  in this window gets the permission, including the install script of someone
  else's package, and the app warns about this.
- **Network:** closed to the agent by means of the OS where they exist, not only
  by a ban on network crates.
- **Memory:** pages with keys do not get into the swap file, process dumps are
  forbidden, reading of memory by other programs is closed by the means of each
  OS.
- **Clipboard:** cleared after a set time. The item is marked as secret where
  the OS can do that.
- **Search** runs in the memory of the agent. Titles and addresses are not
  written to disk in plaintext, except the list for the iPhone suggestions and
  AutoFill on macOS.

## Settings

The owner controls the behavior of the app. The values below are
recommendations: next to a setting the app explains in one sentence the risk of
the others, but does not forbid the choice. Eleven settings are in view, the
rest are in "Advanced", and three technical ones are available only from the
command line.

### In view

| Setting | What can be chosen | We recommend | Applies |
| --- | --- | --- | --- |
| Locking | "Convenient": together with the screen. "Normal": also on sleep, a user switch and after 10 minutes without input. "Strict": also when the YubiKey is removed, and after a reboot the password is needed. "Custom": any time from 10 seconds or no time, and any set of events, even an empty one | "Normal" | On the device |
| What to unlock with | Biometrics, YubiKey, password | Biometrics. On Linux YubiKey or password | On the device |
| How long a confirmation lasts | Every time; 1, 3, 5, 10, 15, 30, 60 minutes or a time of your own up to 60 minutes; until the app is closed, the screen is locked, the device goes to sleep or the vault is locked | Every time | On the device |
| Clipboard clearing | From 5 seconds to "do not clear", right after pasting where the OS allows it | 30 seconds | On the device |
| Offer to save a password | Always, never, a list of exceptions | Always | On the device |
| Address form of a new entry | Site domain, host name, address without parameters, full address | Host name | In the vault |
| Suggestions above the iPhone keyboard | On, off | On | On the device |
| Reminders | Enter the password; find the sheet and the spare YubiKey. Each has its own period or "never" | The password once a month, the sheet and YubiKey once in 6 months | On the device |
| Update check | By itself, on request, never | By itself | On the device |
| Language | As in the system, English, Russian | As in the system | On the device |
| Theme | As in the system, light, dark | As in the system | On the device |

On this device the password always opens the vault, whatever is chosen in
"What to unlock with".

The password generator is set up in its own window: length, character sets,
words. By default 20 characters or 6 words.

### Advanced

| Setting | What can be chosen | We recommend | Applies |
| --- | --- | --- | --- |
| Several vaults | Open all together, each separately | All together | On the device |
| Limit on frequent handing out | The number of entries and the time, off | 10 entries in 5 minutes and 40 different ones in a day | On the device |
| What to confirm an entry with | YubiKey, biometrics, either of them | Either | On the device |
| New entries with confirmation | For chosen types and tags | Off | In the vault |
| Rule for an address without its own | Site with subdomains, host name, starts with, exact address, never | Host name | In the vault |
| Fill on page load | Off, for chosen entries, for all | Off. If needed, then for chosen entries | On the device, the marker in the entry |
| Passwords through the command line | Permission for a terminal window, ask every time, without questions, off | Permission for a terminal window, until the lock | On the device |
| Input emulation | Off, on, delay | Off | On the device |
| The window in screenshots | Hide, show | Hide where the OS can do that | On the device |
| Storage check | 15 or 30 seconds; 1, 5, 15, 30 or 60 minutes; manually. Separately for a mobile network and the background | 1 minute while the app is open | On the device |
| Downloading attachments | At once, on request, only over Wi-Fi | Computer: at once. Phone: on request | On the device |
| Trash | From 1 day to "do not purge" | 30 days | In the vault |
| Password history | From 0 to "all" | 20 | In the vault |

### Command line only

| Setting | What can be chosen | We recommend | Applies |
| --- | --- | --- | --- |
| Guessing cost of unlocking on this device | From the minimum of the format and higher | Picked so that unlocking takes about a second | On the device |
| Gathering of edits and frequency of snapshots | Time, number of records, volume | 2 seconds; 256 records or 1 MiB | On the device |
| How long to wait for a silent device | From 30 days to "always" | 90 days | In the vault |

The owner does not change the guessing cost for the methods that work on any
device. A new version of the program raises it. It cannot be lowered.

### Rules for settings

1. There are no hard-wired periods and limits of behavior in the code, except
   those named in the section "What cannot be configured", the storage check
   every 2–3 seconds on the connection screen and the first password reminders.
   Each setting is described once in the `settings` crate: allowed values,
   recommendation, explanation, where it applies.
2. The app, the command line and the help are built from this list. A test makes
   sure that no setting is lost.
3. Before weakening protection the app always asks for the password. This cannot
   be turned off. Otherwise a random person at an open computer would turn off
   the locking.
4. Vault settings are stored as edits in the log. A weakening that came from
   another device is shown to the owner by the app.
5. Device settings are in its encrypted local copy. In plaintext only what is
   needed before unlocking is stored: language, theme, storage address and the
   frequency of its check, the unlock methods. Substituting these values opens
   no keys.
6. A new feature with a choice of behavior is added together with its setting.

### What cannot be configured

- **Format rules:** algorithms, record sizes, the order of signature checks, the
  Argon2id minimum. They must match on all devices, and a switch would become a
  way to weaken someone else's vault.
- **Checks against tampering:** QR code, six digits or a file and the password
  at connection, rollback alarms, the check of a snapshot before deletion, the
  server certificate or key. The owner compares a home server's own certificate
  by fingerprint once, and the app remembers it.
- **Agent protection:** the check of the programs that address it, and the
  protection of its memory.
- **Protection against a malicious site:** the address check (the owner chooses
  only the rule), the ban on filling in frames of other sites, the conditions
  of fill on page load.
- **Site icons** are never loaded: the request would give away on which sites
  there are accounts.
- **Protection periods:** the line about a new device and about an added or
  removed YubiKey or sheet is visible for 7 days, we wait for another device's
  access change marker or for a missing access file for 10 minutes, we renew our
  own marker after 5 minutes. For one code and in one attempt with six digits
  the existing device answers one new device. There can be three wrong numbers
  in a row. Once a week we read the files in the storage again. Softer values
  would stop protecting.
- **There is no telemetry:** the app does not collect or send statistics.

## What we take from other projects

Hikae, Clatra and Kamori go on changing, so the table shows where to look, not
what to copy. What is copied and what is written anew is recorded in
`BORROWED.md`. For example, on the evening of 23 December 2026 version and
conflict rules appeared in Hikae (`6ac3456`), and members and unlock methods in
the Clatra core (`e956e28`). The Kamori code was looked through at `b66f974`.

Everything that goes into the libraries is under Apache 2.0 in its sources,
except `keys` from clatra, see the table. The BIP-39 word list and the SecLists
list of common passwords are under MIT. Their notices are copied together with
them.

| What | Where to look | Where to | What we change |
| --- | --- | --- | --- |
| Secret types, encryption, HKDF | clatra `core`: `types`, `aead`, `keys` | `crypto` | Key purpose labels; we write key derivation anew |
| Signature with two algorithms | clatra `core/header` | `crypto` | Separate from the code of the file header |
| Passing a key through X-Wing | clatra `core/identity` | `crypto` | Labels |
| Canonical CBOR | clatra `core/cbor` | `format` | Add maps, limits on length and nesting, a separate error for a newer format |
| Access file, members, roles, join requests | clatra `core/people`: `form`, `ring`, `request` | `format` | Devices inside a member, our own rules of key change |
| Unlock methods | clatra `core/people/ways` | `format` | Add YubiKey and pairs of secrets |
| Log: header, sizes, chain, order of checks | hikae `crypto/entry`, `wire`, `proto/entry.proto` | `format` | CBOR instead of protobuf, HKDF and SHA-256 instead of BLAKE3, our own operations. From `wire` we take only `limits`; `wire/entry` and `proto` are read, not copied |
| Versions, conflicts, deletions | hikae `model`: `versions`, `state`, `log`; tests in `sim` | `model` | Entry fields instead of files. We take `log` with changes; `versions` and `state` are read, not copied: we write them anew |
| Detection of hidden records | kamori-crypto `v2/log` | `model`, `store` | Rules and test scenarios |
| Attachments: blocks, size padding | clatra `core`: `blocks`, `entry`, `file` | `format` | Separate from the directory tree |
| Writing to disk without loss on a failure, a test disk | clatra `storage`: `disk`, `journal`, `log`, `testing` | `disk`, `store` | Remove the directory tree. `journal` is not needed: our files are written as a whole |
| Rollback memory | clatra `core/memory`, `vfs/state` | `store` | Logs instead of files |
| 24 words, rules of password strength | kamori-crypto `v2/words`, `password_policy` | `crypto` | The words encode the sheet secret, not the master key |
| Fingerprints as words and a link | clatra `core/fingerprint` | `crypto` | Labels |
| QR in the terminal, the OS keystore | clatra `cli`: `qr`, `keys` (GPL-3.0) | `cli`, `platform` | Add biometrics. The owner of the code has allowed the release of only `keys.rs` under Apache 2.0: the `platform` library needs it. `qr` stays under GPL and goes only into `cli` |
| Fuzzing, the vector check in Python, cargo-deny bans | hikae `fuzz`; clatra `tools`, `deny.toml` | `fuzz`, `tools` | For the new format. What comes from clatra here is under GPL: it is read, not copied, and we write it anew |
| Which access changes count and who has which role | clatra `format-ref/rules` | `format` | One member with several devices |

### Borrowing rules

1. **Check that it is current.** Before a module is carried over, the source is
   updated. We look at what has changed since the last check, which bugs were
   fixed and what is in open branches.
2. **Run the tests of the source** on this fresh commit.
3. **Decide:** take, take with changes or write anew. The decision and the
   reason are recorded in `BORROWED.md`.
4. **Compare with our specification** and our vectors, not with the behavior of
   the source.
5. **Copy and changes separately:** the first commit holds an exact copy, the
   changes come next.
6. At the start of a copied file or above a taken piece stands a line:
   repository, path, line numbers, full commit hash, license.
7. Once a week and before each release CI shows what has changed in the sources.
   What is needed is carried over. About what is not needed it is recorded why
   it was not taken. A security fix is carried over before any other change in
   that crate.
8. A bug found by us is fixed in the source too.
9. The `crypto` crate does not know about entries and site passwords. It will
   become the basis of the shared core.
10. Code under GPL does not get into the libraries under Apache 2.0.

### What we do not carry over

- **A signature of every vault entry:** that is about 3.2 MiB per 1000 entries.
  A batch of edits and a snapshot are signed.
- **The password change from Clatra:** here the procedure is our own, see the
  section "Access change".
- **The recovery scheme of Kamori:** Capsella has its own, see the section
  "Recovery".
- **The interfaces of Kamori:** Capsella has its own, see the section "Platforms
  and autofill".

## Quality

Every important guarantee is checked by something besides the author of the
code: a second implementation, test vectors, fuzzing and an outside
cryptographer.

### Checks

- **Specification before code.** `docs/format.md` describes every byte. A change
  of the format or the cryptography starts with it.
- **Two implementations.** `format-ref` is written from the specification
  separately, without access to the code of `format`. Both are compared on
  vectors, and the vectors are recomputed by a program in Python.
- **Cryptography.** Each algorithm is compared with official vectors: NIST for
  ML-KEM and ML-DSA, the IETF draft for X-Wing, the RFCs for the rest.
- **Protocol model.** Merging, snapshots, cleanup, access change and a new
  device are first checked on a small program without cryptography: events go in
  random order, and the cloud folder loses uploads. Checked separately are two
  snapshots at once, a device after half a year of silence and a vault with two
  members, one of whom was excluded.
- **Merging.** Random sets of edits in any order of delivery give one and the
  same vault.
- **Failures.** A write is cut off at every step on a test disk, and not one
  confirmed edit is lost.
- **Hostile storage.** A test storage rolls back, hides, reorders and
  substitutes files. The device notices everything that the threat model
  promises.
- **Same behavior of storage.** A folder, WebDAV, S3 and cloud APIs pass one
  common test suite.
- **Settings.** Each setting from the list is in the command line and the help,
  and all except the three technical ones are in the app too.
- **Fuzzing** of all parsers every night.
- **Recovery.** Every scenario from the section "Recovery" is carried out by a
  test on a clean directory.

### Development rules

1. **Small parts.** One merge request solves one task, usually up to 300 changed
   lines. Tests, vectors and exact copies of others' code are not part of this
   number.
2. **A commit is a finished step:** it builds and passes the tests. Requests are
   merged without squashing commits, so that the history keeps the steps.
3. First a failing test, then code.
4. Documentation changes in the same request as the behavior. It is in `docs/`
   and is written in English.
5. Ready libraries instead of our own primitives. Exact versions for
   cryptographic dependencies.
6. Changes in `crypto`, `format` and `vault` pass two independent reviews.
7. Secret types are not copied and not printed. In our own code the memory for a
   secret is allocated in full at once, and input and output go without an
   intermediate buffer: both a growing buffer and an intermediate one leave a
   copy that is not erased. The logs of the program hold no contents of entries.
8. `cargo-deny` forbids network crates in the agent. Sync has no vault keys and
   no `crypto` crate; cryptography is needed there only for TLS, SSH, signing of
   S3 requests and cloud sign-in.
9. A release build does not pass until the format is frozen. The technique is
   taken from Clatra.

### Release

- One release signing key is on a YubiKey. The second, ML-DSA-65, is kept
  offline. There are no keys in CI. The builds of the agent and the CLI for
  Linux are reproducible.
- An update is checked for and downloaded by the sync process, and both
  signatures are checked by the agent. The search for updates can be turned off,
  the signature check cannot.
- Until the outside cryptographic review of the format, nobody but the author of
  the project uses the product, and it never holds the only copy of a password.
- Slint is used under GPLv3 together with the app under GPL-3.0.
- An agreement with contributors from outside is ready before the first pull
  request from outside. Without it the license cannot be changed.

### Target figures

These are goals for development, not measurements and not limits in the program.

| What | Goal |
| --- | --- |
| Unlocking with a password on a computer | up to 1.5 s |
| Unlocking with biometrics | up to 0.3 s |
| Filling a password in a browser | no more than two actions |
| Saving a new password | one action where the browser or the system offers to save |
| Creating a vault together with a recovery sheet | up to 5 minutes |
| Connecting a second device by QR code | up to 2 minutes, not counting installation and the cloud sign-in |
| Search over 10,000 entries | up to 50 ms |
| Memory of the iOS autofill module | up to 60 MB with 10,000 entries, without counting Argon2id; the usual unlock in the module is by biometrics |

## Order of work

These are eleven subprojects. Each has its own plan, and the subprojects from
the 2nd on also have their own short description before the start. The first
plan covers only the core and the command line.

| No. | Subproject | Done when |
| --- | --- | --- |
| 1 | Core and command line | Two computers share a vault through a folder; all recovery scenarios pass except "Forgot password" by biometrics and the transfer of attachments; the format of attachments and members is checked by vectors; there is import from Bitwarden and KDBX, export to KDBX and JSON |
| 2 | Agent and app for macOS and Linux | Everyday work without the command line, biometrics, all settings in the app |
| 3 | Extension for Chrome and Firefox | Login and saving of a new password on sites; click substitution and foreign domains are checked |
| 4 | Network storage | WebDAV, S3, B2, Dropbox and SFTP pass the same test suite as the folder; a new storage is added without changes to the rest of the code |
| 5 | Android | Autofill in the browser and apps; direct connection to the storage from item 4 |
| 6 | Windows | The same as in items 2 and 3 |
| 7 | iOS and AutoFill on macOS | Autofill in Safari and apps within the memory limits of the module; direct connection to the storage from item 4 |
| 8 | Passkeys | Creation and sign-in on all platforms where there is a system interface; transfer through CXF |
| 9 | Attachments | Add, open, replace and delete a file on all platforms |
| 10 | Sharing | Two people work with one vault; an excluded member does not read new data |
| 11 | Witness | Described separately |

- Subproject 2 rests on 1. Subprojects 3 and 4 rest on 2, and 5 rests on 4.
  Subproject 6 needs 2, 3 and 4, subproject 7 needs 2, 4 and 5. Subprojects 8, 9
  and 10 come after all the platforms.
- Before the specification there is a short trial of YubiKey: whether it gives
  one and the same secret after verifying the owner on macOS, Linux, Windows,
  iPhone and Android. Before the format freeze a second one: whether a vault of
  10,000 entries opens within the memory limits of the autofill module and
  whether it manages to send an edit.
- The outside review of the format starts after subproject 1, while it is still
  cheap to change. So members and attachments enter the format at once.
- The format is frozen after this review and before daily use. If the review is
  delayed, every change of the format comes with a transfer of the vault.
- After subproject 3 the manager is tried in daily work, in parallel with a
  proven one.
- Storage from the expansion list is added one at a time at any time after
  subproject 4. Google Drive and OneDrive appear before the public release.

### For the future

- **GPUI Kit.** Compare with Slint anew when GPUI reaches version 1.0 or if
  Slint cannot do something.
- **Linked sites.** A ready list of sites with one login, for example Apple and
  iCloud. For now several addresses are added to an entry.
- **Connection over a local network.** Two computers find each other by
  themselves. The check is the same: six digits and the password. The storage
  sign-in will not have to be entered on the new one. It does not work in every
  network, so connection through the storage stays.
- **Messages from Nextcloud.** If the [Client
  Push](https://github.com/nextcloud/notify_push) app is installed on the
  server, it reports changed files by itself, and the timer can run less often.

### Contents of the first subproject

1. The format specification, including members, attachments, the local copy and
   the full copy as one file. Together with it, a protocol model.
2. `crypto`, `format`, `format-ref` and common vectors. Post-quantum algorithms
   at once.
3. `model` with merging, `settings`, several vaults.
4. `store` and sync through a folder.
5. `vault`: unlock methods, access change, confirmation, recovery; YubiKey on
   macOS and Linux.
6. Command line: entries, trash, history, conflicts, password generator, TOTP,
   settings, access and devices, vault check, import and export.

In this subproject there is no separate agent yet: the command line opens the
vault through `vault` for the time of one command. The device secret is in the
OS keystore, and in subproject 2 it moves under the protection of the Secure
Enclave or TPM. Confirmation by a YubiKey touch already works, biometrics appear
in subproject 2.

## Decisions

### Main principles

- Our own product and our own format. Code is taken from oddbench-org projects
  after checking that it is current. A shared core comes later.
- On a new device an existing device or two of the three things are needed: the
  password, a YubiKey, the recovery sheet. One is never enough.
- The owner sets up a YubiKey and a recovery sheet if they wish. Without them
  the loss of all devices cannot be fixed, and the app says so plainly.
- Confirmation is turned on for any entry.
- Post-quantum protection from the first version.
- The format is designed for sharing and attachments from the start.
- The desktop interface: Slint. GPUI Kit is put off for the future.
- On a phone a direct connection to the cloud. A folder only on a computer. Any
  storage is connected through one interface.
- The behavior of the app is configurable, but only what is changed often is in
  view. Without need the app does not ask and does not remind.
- Development in small parts: many commits and merge requests.
- The app does not interfere with the work of other services: the owner manages
  the access to the storage.
- On Linux outside the browser, copying and input emulation are enough.

The project name is Capsella, "small box" in Latin. It is part of the domain for
YubiKey, of key labels and of crate names. If the product is ever renamed, the
domain and the labels stay the same.
