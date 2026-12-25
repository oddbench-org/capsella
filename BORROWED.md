# Borrowed code

Code from other repositories: what is copied here, and what was decided about
each source. A source is written as in the provenance line above a copy:
`<repository> <path>#L<first>-L<last> at <commit>, <license>`.

The last part, `Upstream changes`, says what was decided about later commits of
the sources. `cargo xtask upstream` lists those that touch a file whose code is
here or is to be taken, until each file of each commit has an item there:

```
- not needed, `<commit>`: `<path>`, `<path>`
  The reason, indented by two spaces.
```

An item begins with `carried over` or `not needed`, names the whole hash of one
commit of a source and the files it is about, and gives a reason. Nothing else
may stand in that part.

If code moved to another file, add an item for that file under `Decisions`, at
the first commit that has the code there; later changes there are not listed
otherwise. The same holds for a file that is split. That commit also needs a part
under `Sources`.

## In this repository

Each item names a file here and repeats every provenance line in it.

- `crates/cli/src/main.rs`: only one line is borrowed, the `#[cfg(...)]`
  attribute directly below the provenance line. The rest of the file is not.

  `// From oddbench-org/clatra crates/core/src/lib.rs#L9-L9 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.`

- `crates/disk/src/lib.rs`: the interface, which was a part of `real.rs`.

  `// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.`

- `crates/disk/src/real.rs`: the whole file was a copy.

  `// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.`

- `crates/disk/src/testing.rs`: the whole file was a copy.

  `// From oddbench-org/clatra crates/storage/src/testing.rs#L1-L971 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.`

- `crates/disk/tests/check/mod.rs`: what every disk has to do, which was a part of
  `tests/real.rs`.

  `// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.`

- `crates/disk/tests/failed_flushes.rs`: the test function, without its end.

  `// From oddbench-org/clatra crates/storage/tests/failed_flushes.rs#L13-L32 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.`

- `crates/disk/tests/real.rs`: the other tests of that file that need only the
  interface.

  `// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.`

- `crates/disk/tests/testing.rs`: the tests of that file.

  `// From oddbench-org/clatra crates/storage/src/testing.rs#L1-L971 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.`

## Permissions

- `oddbench-org/clatra crates/cli/src/keys.rs`: the file is under GPL-3.0-only.
  On 25 December 2026 its owner, who is its only author, allowed its release
  under Apache-2.0, so code from it may go into a library. This holds for this
  file alone. The line above a copy says Apache-2.0, and this one follows it:
  `// The source says GPL-3.0-only; its owner allowed Apache-2.0, see BORROWED.md.`

## Sources

The tests of each source at one commit. They ran on 25 December 2026 with Rust
1.100 on macOS 27 (arm64), in fresh clones. The authors have switched off the
ignored ones, most because they take minutes or only measure time. Where no
number stands, nothing runs by itself. A newer commit gets a part of its own: the
rows of an older one stay as long as code from it is here.

### `oddbench-org/clatra` at `8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1`

The BIP-39 words in `crates/core` and `crates/format-ref` are under MIT.
Commands: `cargo test --workspace --locked --no-fail-fast` and, with Python
3.15, `tools/check-vectors/test_check.py`.

| Folder | License | Passed | Failed | Ignored |
| --- | --- | ---: | ---: | ---: |
| `crates/cli` | GPL-3.0-only | 95 | 0 | 1 |
| `crates/core` | Apache-2.0 | 346 | 0 | 3 |
| `crates/core/src/words` | MIT | - | - | - |
| `crates/format-ref` | Apache-2.0 | 163 | 0 | 0 |
| `crates/format-ref/src/words` | MIT | - | - | - |
| `crates/manifest-sim` | GPL-3.0-only | 14 | 0 | 4 |
| `crates/storage` | Apache-2.0 | 131 | 0 | 0 |
| `crates/vfs` | Apache-2.0 | 385 | 0 | 2 |
| `crates/xtask` | GPL-3.0-only | 7 | 0 | 0 |
| `deny.toml` | GPL-3.0-only | - | - | - |
| `tools/check-vectors` | GPL-3.0-only | 5 | 0 | 0 |
| `vectors` | GPL-3.0-only | - | - | - |

### `oddbench-org/hikae` at `cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec`

The text of the `NOTICE` file there comes into this repository together with the
first code. Commands: `cargo test --locked --no-fail-fast -p hikae-wire -p
hikae-crypto -p hikae-model -p hikae-sim` and the same without packages for
`--manifest-path fuzz/Cargo.toml`.

| Folder | License | Passed | Failed | Ignored |
| --- | --- | ---: | ---: | ---: |
| `crates/crypto` | Apache-2.0 | 86 | 0 | 0 |
| `crates/model` | Apache-2.0 | 62 | 0 | 0 |
| `crates/sim` | Apache-2.0 | 418 | 0 | 15 |
| `crates/wire` | Apache-2.0 | 36 | 0 | 0 |
| `fuzz` | Apache-2.0 | 19 | 0 | 0 |
| `proto` | Apache-2.0 | - | - | - |

### `oddbench-org/kamori` at `fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918`

Command: `cargo test --locked --no-fail-fast -p kamori-crypto --features
vectors`.

| Folder | License | Passed | Failed | Ignored |
| --- | --- | ---: | ---: | ---: |
| `packages/kamori-crypto` | Apache-2.0 | 1064 | 0 | 0 |

## Decisions

Each item is a decision about one source, made from its code: `take` means an
exact copy, `with changes` an exact copy that later commits change, `anew` that
the source was read and no code is copied. The license is the one that the file
has at that commit. Whether code is here is said only in `In this repository`.

### 1. Secret types, encryption and key derivation

- with changes, for `crypto`: `oddbench-org/clatra crates/core/src/types.rs#L19-L37 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Random bytes must come from outside, through `Entropy`, and secrets of any
  length are needed as well.
- with changes, for `crypto`: `oddbench-org/clatra crates/core/src/aead.rs#L1-L39 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  The nonce must come through `Entropy`, opened data must wipe itself, and a
  refusal must not say why.
- anew, for `crypto`: `oddbench-org/clatra crates/core/src/keys.rs#L1-L82 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Capsella has its own keys and labels, and its derivation keeps the parts of
  the input apart by their lengths.

### 2. Double signature

- with changes, for `crypto`: `oddbench-org/clatra crates/core/src/header.rs#L26-L31 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  The lengths of keys and signatures become part of their types.
- with changes, for `crypto`: `oddbench-org/clatra crates/core/src/header.rs#L69-L188 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  A signature must work without the header of a file, with a label for each use
  and with randomness through `Entropy`.

### 3. X-Wing

- with changes, for `crypto`: `oddbench-org/clatra crates/core/src/identity.rs#L78-L107 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Keys must come from a given seed, and encoded keys need types of fixed length.
- with changes, for `crypto`: `oddbench-org/clatra crates/core/src/identity.rs#L165-L199 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Data of any length is sealed, under Capsella's labels. The key still depends
  on the ciphertext and on the recipient.

### 4. Canonical CBOR

- with changes, for `format`: `oddbench-org/clatra crates/core/src/cbor.rs#L1-L229 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Maps, limits on lengths and depth, and errors that tell a newer format from a
  damaged file are needed. The strict reading of numbers and lengths stays.

### 5. Access file, members, roles and requests to join

- anew, for `format`: `oddbench-org/clatra crates/core/src/people/form.rs#L1-L782 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  A member has several devices and factors, and several keys sign one change.
- anew, for `format`: `oddbench-org/clatra crates/core/src/people/ring.rs#L1-L111 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Keys belong to devices and factors inside a member.
- anew, for `format`: `oddbench-org/clatra crates/core/src/people/request.rs#L1-L151 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  A request holds the keys and the name of one device, and is sealed.

### 6. Ways to sign in

- anew, for `format`: `oddbench-org/clatra crates/core/src/people/ways.rs#L1-L623 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Ways with a YubiKey and with pairs of secrets are needed. One rule is kept in
  another form: a recovery sheet counts only after the owner has said that it is
  saved. The words are not typed back.
- anew, for `crypto`: `oddbench-org/clatra crates/core/src/people/ways.rs#L625-L632 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  A password is brought to NFC in its own place, with a limit on its length.
  These are a few lines, so there is no copy.
- anew, for `crypto`: `oddbench-org/clatra crates/core/src/names.rs#L84-L91 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  A new password must not have characters that this version of Unicode lacks.

### 7. Journal: header, sizes, chain and order of checks

- with changes, for `format`: `oddbench-org/hikae crates/crypto/src/entry.rs#L1-L380 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  The order of checks, the padding and the chain stay. The bytes are CBOR,
  hashes are SHA-256, and keys come from HKDF-SHA-512.
- anew, for `format`: `oddbench-org/hikae crates/wire/src/entry.rs#L1-L189 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  All of it reads and writes protobuf, and the entry has other fields.
- with changes, for `format`: `oddbench-org/hikae crates/wire/src/limits.rs#L3-L11 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  The four sizes stay. The limit on a body follows from Capsella's own header.
- anew, for `format`: `oddbench-org/hikae proto/entry.proto#L1-L751 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  The specification describes CBOR and other operations.

### 8. Versions, conflicts and deletions

- anew, for `model`: `oddbench-org/hikae crates/model/src/versions.rs#L1-L526 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  Versions belong to the fields of a record. There are no folders or pins.
- anew, for `model`: `oddbench-org/hikae crates/model/src/state.rs#L1-L735 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  The state is a set of records with fields and labels, not a tree of files.
- with changes, for `model`: `oddbench-org/hikae crates/model/src/log.rs#L1-L301 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  An entry waits for those that it names, in whatever order they arrive, and
  both branches of a log are kept. The rules for cut logs are others: no entry
  is written only to vouch for those of a removed device.
- with changes, for `model`: `oddbench-org/hikae crates/model/src/log.rs#L539-L626 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  This is how a waiting entry starts to act.
- with changes, for `model`: `oddbench-org/hikae crates/model/src/log.rs#L1299-L1339 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  An entry in a wrong place is refused, and what is known best about an entry
  stays. The rest of the file is written anew where it is needed.
- anew, for `model`: `oddbench-org/hikae crates/model/src/input.rs#L1-L90 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  An entry can be open, locked, damaged or of a newer format here too, but its
  content is different.
- anew, for `model`: `oddbench-org/hikae crates/sim/src/story.rs#L1-L769 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  Histories change fields. Steps have numbers here too, so one can be shortened.
- anew, for `model`: `oddbench-org/hikae crates/sim/src/scenarios.rs#L1-L4050 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  Branches, losses and late entries need cases for fields, worked out by hand.

### 9. Detecting hidden entries

- anew, for `model`: `oddbench-org/kamori packages/kamori-crypto/src/v2/log/client.rs#L1-L6746 at fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918, Apache-2.0`
  The rule is kept: the result does not depend on the order of arrival. There is
  no server whose word counts.
- anew, for `model`: `oddbench-org/kamori packages/kamori-crypto/src/v2/log/covered.rs#L1-L580 at fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918, Apache-2.0`
  A snapshot of Capsella names what it covers in its own format.
- anew, for `model`: `oddbench-org/kamori packages/kamori-crypto/src/v2/log/state.rs#L1-L771 at fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918, Apache-2.0`
  The order within a field is decided by a counter, the device and a hash.
- anew, for `store`: `oddbench-org/kamori packages/kamori-crypto/src/v2/log/pins.rs#L1-L290 at fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918, Apache-2.0`
  The device remembers the end of every log, the access file, the snapshot and
  the epoch, in a file of its own format.
- anew, for `store`: `oddbench-org/kamori packages/kamori-crypto/src/v2/log/client/stop.rs#L1-L652 at fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918, Apache-2.0`
  The causes are a model for the alarms: something is missing, there are two
  branches, or the storage went back.
- anew, for `model`: `oddbench-org/kamori packages/kamori-crypto/tests/log_scenarios.rs#L1-L367 at fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918, Apache-2.0`
  Every scenario must end the same in any order of arrival. The scenarios
  themselves are about a server, so Capsella needs its own.

### 10. Attachments: blocks and padding

- with changes, for `format`: `oddbench-org/clatra crates/core/src/blocks.rs#L1-L37 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  A block must also know how many there are, the nonce comes through `Entropy`,
  and opened data must wipe itself.
- with changes, for `format`: `oddbench-org/clatra crates/core/src/entry.rs#L303-L326 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  The steps stay. The smallest is one block, and the limit is 1 GiB.
- anew, for `format`: `oddbench-org/clatra crates/core/src/file.rs#L1-L473 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  An attachment has no place in a tree of folders and no signed header: the
  record names its hash.
- anew, for `format`: `oddbench-org/clatra crates/core/tests/allocations.rs#L34-L68 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  `unsafe` is only for `platform`. Tests count memory with a library.

### 11. Writing to disk without loss, and a disk for tests

- with changes, for `disk`: `oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  What only a tree of folders needs goes. New files are for their owner only.
  The tests come along, because they check each guarantee.
- with changes, for `disk`: `oddbench-org/clatra crates/storage/tests/failed_flushes.rs#L13-L32 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  The test of the count of failed flushes, which needs a program of its own. Its
  last lines are about a storage of files that is not here.
- with changes, for `disk`: `oddbench-org/clatra crates/storage/src/testing.rs#L1-L971 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  A full disk and a lost permission must be tested too, a lost permission also
  for reading a file and for listing a folder. All present faults stay.
- with changes, for `store`: `oddbench-org/clatra crates/storage/src/log.rs#L1-L241 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Edits must be on disk before the answer. Each is sealed, and several can be
  written as one.
- anew, for `store`: `oddbench-org/clatra crates/storage/src/journal.rs#L1-L435 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Not needed: sealed files are written whole, so no block is changed in place.

### 12. Memory against rollback

- anew, for `store`: `oddbench-org/clatra crates/core/src/memory.rs#L1-L610 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  The ends of journals are compared, not the versions of files.
- anew, for `store`: `oddbench-org/clatra crates/vfs/src/state.rs#L1-L610 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  The contents differ. One rule stays: a lost memory is an error, not an empty
  one.

### 13. 24 words and password rules

- with changes, for `crypto`: `oddbench-org/kamori packages/kamori-crypto/src/v2/words.rs#L1-L150 at fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918, Apache-2.0`
  The words carry the secret of the sheet and nothing else, the first four
  letters of a word are enough, and the word list is a file of this repository.
- with changes, for `crypto`: `oddbench-org/kamori packages/kamori-crypto/src/password_policy.rs#L1-L90 at fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918, Apache-2.0`
  There is no name of a user or a service to look for, one repeated character is
  refused, and the password comes in NFC already.

### 14. Fingerprints as words and as a link

- with changes, for `crypto`: `oddbench-org/clatra crates/core/src/fingerprint.rs#L1-L119 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  Labels and the link are Capsella's. The word list is the one of the 24 words.

### 15. QR code in the terminal and key store of the system

- with changes, for `cli`: `oddbench-org/clatra crates/cli/src/qr.rs#L1-L81 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  The code is for joining, with a warning before it.
- with changes, for `platform`: `oddbench-org/clatra crates/cli/src/keys.rs#L25-L33 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  The trait must also tell what kind of store it is.
- with changes, for `platform`: `oddbench-org/clatra crates/cli/src/keys.rs#L198-L285 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  A file for its owner only is needed where the system has no key store. The
  rest of the source is about names and marks that Capsella does not have.

### 16. Fuzzing, vector check in Python and dependency bans

- with changes, for `fuzz`: `oddbench-org/hikae fuzz/src/lib.rs#L36-L61 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  The limit on memory must grow with the length of the input.
- with changes, for `fuzz`: `oddbench-org/hikae fuzz/src/mutator.rs#L1-L362 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  Changing a tree of fields stays. Reading and writing it must be CBOR.
- with changes, for `fuzz`: `oddbench-org/hikae fuzz/run.sh#L1-L44 at cff6670c0ef6da927c21fd0fe955bb393f8913b85d11c8c51a9572c213906aec, Apache-2.0`
  Targets and the longest inputs are Capsella's.
- anew, for `tools`: `oddbench-org/clatra tools/check-vectors/check.py#L1-L904 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  The check must follow Capsella's specification and share no code with the
  crates. Fixed versions and hashes of the libraries are the model.
- anew, for `tools`: `oddbench-org/clatra tools/check-vectors/forms.py#L1-L1024 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  The files have other forms.
- anew, for `tools`: `oddbench-org/clatra tools/check-vectors/rules.py#L1-L239 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  The rules of access are different.
- anew, for `tools`: `oddbench-org/clatra tools/check-vectors/test_check.py#L1-L166 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  A changed vector must be noticed here too, and the vectors are different.
- anew, for `deny.toml`: `oddbench-org/clatra deny.toml#L1-L27 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  The allowed licenses and the banned crates are Capsella's own lists.

### 17. Which changes of access count

- anew, for `format`: `oddbench-org/clatra crates/format-ref/src/rules.rs#L1-L925 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  The rules are Capsella's, with several devices to a member. Following the
  specification sentence by sentence is the model.

### More sources

- anew, for `protocol-sim`: `oddbench-org/clatra crates/manifest-sim/src/sync.rs#L1-L102 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  The model of a cloud folder must also delay, reorder and drop files. The
  license allows no copy in a library.
- with changes, for `folder`: `oddbench-org/clatra crates/storage/src/layout.rs#L317-L410 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0`
  The names that programs for cloud folders give to their own files, to files on
  the way and to doubled folders are needed. Numbered copies must be known too.
- anew, for `crypto`: `oddbench-org/clatra vectors/v1/header.json#L1-L233 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, GPL-3.0-only`
  The license allows no copy in a library. That a signature stays the same
  through a change is tested with a fixed key and message.

## Lists

Lists of words and passwords, which are not code, for the crate `crypto`. A list
and the exact text of its license enter in one commit and lie in one folder.
From the first list on, the crate names the license `Apache-2.0 AND MIT`. The
texts also go with every program that contains the lists.

### Words of BIP-39

- list: `trezor/python-mnemonic src/mnemonic/wordlist/english.txt at b57a5ad77a981e743f4167ab2f7927a55c1e82a8, MIT`
  SHA-256 `2f5eed53a4727b4bf8880d8f3f199efc90e58503646d9ff8eff3a2ed3b24dbda`.
- notice: `trezor/python-mnemonic LICENSE at b57a5ad77a981e743f4167ab2f7927a55c1e82a8, MIT`
  SHA-256 `d5e3c7c62a84e80073201e2f6e5130e9e6804fa05f8ac4f8b26a13c7d3969697`.

### Common passwords

- list: `oddbench-org/kamori packages/kamori-crypto/data/common-passwords-15.bin at fd8025bb56bbc4af84b1ef086f82b324627f99918397ee1e05913697b262d918, MIT`
  SHA-256 `872a2059ac6a348daae5c56442474bf590ca06d9a82f4bcbb73b26bd244d5a16`.
  Made from `danielmiessler/SecLists Passwords/Common-Credentials/xato-net-10-million-passwords-1000000.txt at 2c7167351fd21706c6ea1cace7aef56d2b09361e, MIT`.
- notice: `danielmiessler/SecLists LICENSE at 2c7167351fd21706c6ea1cace7aef56d2b09361e, MIT`
  SHA-256 `3dbdc93d5f8829de0941744841730a09c106d0732e5ae0e98ca1d77be7ded66c`.

## Upstream changes

- not needed, `f4f4a427aaef7ec19b351a998495c130340038dfaba18c17cd1e29853e548375`: `crates/cli/src/keys.rs`, `crates/core/src/header.rs`, `crates/core/src/types.rs`
  One import and two comments have changed, none of them in the lines to be
  taken.
- not needed, `f4f4a427aaef7ec19b351a998495c130340038dfaba18c17cd1e29853e548375`: `crates/core/src/entry.rs`
  The size steps to be taken are the same. What has changed is the order in
  which an entry is opened, and that function is not taken.
- not needed, `f4f4a427aaef7ec19b351a998495c130340038dfaba18c17cd1e29853e548375`: `crates/storage/src/disk.rs`
  Failed reads are counted, for callers that take an error for a missing file.
  No caller may do that here. Files are read and written as before.
- not needed, `f4f4a427aaef7ec19b351a998495c130340038dfaba18c17cd1e29853e548375`: `crates/storage/src/testing.rs`
  The same count, and folders whose names cannot be read. Such folders are
  needed in tests here too, but with the error for a lost permission, so they
  are added here together with it.
- not needed, `d6dba33b5c85f20e2b591f77e7a6fa23f0c71c379d63444e847cdc7a3e03baa6`: `crates/core/src/header.rs`, `crates/core/src/lib.rs`, `crates/core/src/types.rs`, `crates/storage/src/layout.rs`
  The lines copied or to be taken are the same. Around them an earlier form of
  access is gone, and the labels have moved to a file of their own.
- not needed, `d6dba33b5c85f20e2b591f77e7a6fa23f0c71c379d63444e847cdc7a3e03baa6`: `crates/core/src/entry.rs`
  The size steps are the same. What has changed is the check of a length: there
  a storage can do without padding, so the exact size is taken as well. Here
  every attachment is padded, so one length fits a size.
- not needed, `d6dba33b5c85f20e2b591f77e7a6fa23f0c71c379d63444e847cdc7a3e03baa6`: `crates/core/src/fingerprint.rs`
  One label began another, so it has a new name. The labels here are Capsella's
  own, and none may begin another.
- not needed, `d6dba33b5c85f20e2b591f77e7a6fa23f0c71c379d63444e847cdc7a3e03baa6`: `crates/core/src/identity.rs`
  The function that makes a random key pair is now only for tests. Here keys
  come from a given seed, so it is not kept. The rest to be taken is the same.
- not needed, `d6dba33b5c85f20e2b591f77e7a6fa23f0c71c379d63444e847cdc7a3e03baa6`: `crates/storage/tests/failed_flushes.rs`
  Only lines outside the copied ones have changed: the imports and the end, which
  stores a file of that project.
- not needed, `8a738a23c1cc9d4fe77894ff96e9dddbc09956dbfff6edc13bfe5ccbbce0d239`: `crates/model/src/log.rs`
  Two of the three parts to be taken are the same, and the first one has new
  lines only for vouching. Here no entry is written only to vouch for those of a
  removed device: the owner is asked, and until then no entry names them.
- not needed, `f95db94a2af28b90ca0698f791c31b90b5fd8258b77d10140a60d4a5215781d3`: `crates/model/src/log.rs`
  None of the lines to be taken has changed. Which lost entries a device asks
  for, and when it may go on with its log, is written anew here.
