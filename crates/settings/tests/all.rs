//! The list of settings against the design.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use capsella_settings::{Level, On, Scope, Setting, Value, Values, all};

const DAY: u64 = 24 * 60 * 60;

fn setting(id: &str) -> &'static Setting {
    let found = all().iter().find(|setting| setting.id == id);
    found.unwrap_or_else(|| panic!("no setting `{id}`"))
}

#[test]
fn counts_from_the_design() {
    let count = |level| all().iter().filter(|s| s.level == level).count();
    assert_eq!(count(Level::Main), 11);
    assert_eq!(count(Level::More), 13);
    assert_eq!(count(Level::CommandLineOnly), 3);

    let ids: BTreeSet<_> = all().iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), 27, "every id is used once");
}

/// A row of the tables in the section "Settings" of the design.
struct Row {
    level: Level,
    scope: Scope,
    /// The setting, what can be chosen and what is recommended.
    text: String,
}

fn design() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design.md");
    std::fs::read_to_string(path).expect("cannot read the design")
}

fn rows_of_the_design() -> Vec<Row> {
    let design = design();
    let (_, rest) = design.split_once("\n## Settings").expect("no section");
    let section = rest.split("\n## ").next().unwrap_or(rest);
    let mut rows = Vec::new();
    let mut level = None;
    for line in section.lines() {
        match line {
            "### In view" => level = Some(Level::Main),
            "### Advanced" => level = Some(Level::More),
            "### Command line only" => level = Some(Level::CommandLineOnly),
            _ if line.starts_with("### ") => level = None,
            _ => {}
        }
        if !line.starts_with('|') || line.starts_with("| Setting ") || line.starts_with("| ---") {
            continue;
        }
        let cells: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
        assert_eq!(cells.len(), 4, "{line}");
        let scope = match cells[3] {
            "On the device" | "On the device, the marker in the entry" => Scope::Device,
            "In the vault" => Scope::Base,
            applies => panic!("where does `{applies}` apply?"),
        };
        rows.push(Row {
            level: level.expect("a table under an unknown heading"),
            scope,
            text: cells[..3].join(" | "),
        });
    }
    rows
}

fn choice(one: &'static str) -> Value {
    Value::Choice(one)
}

fn secs(secs: u64) -> Value {
    Value::Time(Some(Duration::from_secs(secs)))
}

fn number(number: u64) -> Value {
    Value::Number(Some(number))
}

fn set(some: &[&'static str]) -> Value {
    Value::Set(some.to_vec())
}

fn parts<const N: usize>(parts: [(&'static str, Value); N]) -> Value {
    Value::Parts(parts.into())
}

/// What can be chosen, in a short form that shows every choice and bound.
fn short(values: &Values) -> String {
    let joined = |all: &[&str]| all.join(" | ");
    let end = |most: &Option<u64>| most.map_or(String::new(), |most| most.to_string());
    let or = |allowed: &bool, word| if *allowed { word } else { "" };
    match values {
        Values::Choice(all) => joined(all),
        Values::Time {
            least_s,
            most_s,
            never,
        } => format!("s {least_s}..{}{}", end(most_s), or(never, " | never")),
        Values::Number { least, most, all } => {
            format!("{least}..{}{}", end(most), or(all, " | all"))
        }
        Values::Set(all) => format!("any of {}", all.join(", ")),
        Values::Texts { most } => format!("texts ..{most}"),
        Values::Parts(parts) => {
            let part = |(name, values): &(&str, Values)| format!("{name}: {}", short(values));
            format!(
                "({})",
                parts.iter().map(part).collect::<Vec<_>>().join("; ")
            )
        }
        Values::Either(any) => any.iter().map(short).collect::<Vec<_>>().join(" or "),
    }
}

/// The recommendations are prose, so each value stands beside the words that it
/// was written from. A changed row fails until its setting is looked at again.
/// Scope, level and order are read from the design itself. The last column is
/// what can be chosen, as `short` writes it.
fn expected() -> Vec<(&'static str, &'static str, Value, &'static str)> {
    let no_texts = || Value::Texts(Vec::new());
    vec![
        (
            r#"Locking | "Convenient": together with the screen. "Normal": also on sleep, a user switch and after 10 minutes without input. "Strict": also when the YubiKey is removed, and after a reboot the password is needed. "Custom": any time from 10 seconds or no time, and any set of events, even an empty one | "Normal""#,
            "lock",
            choice("normal"),
            "convenient | normal | strict or (idle: s 10.. | never; events: any of screen-lock, sleep, user-switch, key-removed, reboot)",
        ),
        (
            "What to unlock with | Biometrics, YubiKey, password | Biometrics. On Linux YubiKey or password",
            "unlock",
            set(&["biometrics"]),
            "any of biometrics, yubikey, password",
        ),
        (
            "How long a confirmation lasts | Every time; 1, 3, 5, 10, 15, 30, 60 minutes or a time of your own up to 60 minutes; until the app is closed, the screen is locked, the device goes to sleep or the vault is locked | Every time",
            "confirm-duration",
            secs(0),
            "s 0..3600 or app-close | screen-lock | sleep | vault-lock",
        ),
        (
            r#"Clipboard clearing | From 5 seconds to "do not clear", right after pasting where the OS allows it | 30 seconds"#,
            "clipboard",
            parts([("after", secs(30)), ("on-paste", choice("off"))]),
            "(after: s 5.. | never; on-paste: on | off)",
        ),
        (
            "Offer to save a password | Always, never, a list of exceptions | Always",
            "save-offer",
            parts([("offer", choice("always")), ("except", no_texts())]),
            "(offer: always | never; except: texts ..1000)",
        ),
        (
            "Address form of a new entry | Site domain, host name, address without parameters, full address | Host name",
            "address-form",
            choice("host"),
            "site | host | no-query | full",
        ),
        (
            "Suggestions above the iPhone keyboard | On, off | On",
            "keyboard-suggestions",
            choice("on"),
            "on | off",
        ),
        (
            r#"Reminders | Enter the password; find the sheet and the spare YubiKey. Each has its own period or "never" | The password once a month, the sheet and YubiKey once in 6 months"#,
            "reminders",
            parts([("password", secs(30 * DAY)), ("sheet", secs(180 * DAY))]),
            "(password: s 86400.. | never; sheet: s 86400.. | never)",
        ),
        (
            "Update check | By itself, on request, never | By itself",
            "update-check",
            choice("auto"),
            "auto | on-request | never",
        ),
        (
            "Language | As in the system, English, Russian | As in the system",
            "language",
            choice("system"),
            "system | en | ru",
        ),
        (
            "Theme | As in the system, light, dark | As in the system",
            "theme",
            choice("system"),
            "system | light | dark",
        ),
        (
            "Several vaults | Open all together, each separately | All together",
            "vaults",
            choice("together"),
            "together | separately",
        ),
        (
            "Limit on frequent handing out | The number of entries and the time, off | 10 entries in 5 minutes and 40 different ones in a day",
            "handout-limit",
            parts([
                ("short-entries", number(10)),
                ("short-time", secs(5 * 60)),
                ("long-entries", number(40)),
                ("long-time", secs(DAY)),
            ]),
            "(short-entries: 1..; short-time: s 60..; long-entries: 1..; long-time: s 60..) or off",
        ),
        (
            "What to confirm an entry with | YubiKey, biometrics, either of them | Either",
            "confirm-with",
            choice("either"),
            "yubikey | biometrics | either",
        ),
        (
            "New entries with confirmation | For chosen types and tags | Off",
            "confirm-new",
            parts([("types", set(&[])), ("tags", no_texts())]),
            "(types: any of login, note, card, identity, ssh-key, passkey; tags: texts ..100)",
        ),
        (
            "Rule for an address without its own | Site with subdomains, host name, starts with, exact address, never | Host name",
            "address-rule",
            choice("host"),
            "site | host | starts-with | exact | never",
        ),
        (
            "Fill on page load | Off, for chosen entries, for all | Off. If needed, then for chosen entries",
            "fill-on-load",
            choice("off"),
            "off | chosen | all",
        ),
        (
            "Passwords through the command line | Permission for a terminal window, ask every time, without questions, off | Permission for a terminal window, until the lock",
            "cli-passwords",
            choice("window"),
            "window | every-time | no-questions | off",
        ),
        (
            "Input emulation | Off, on, delay | Off",
            "input-emulation",
            parts([("mode", choice("off")), ("delay", secs(0))]),
            "(mode: on | off; delay: s 0..10)",
        ),
        (
            "The window in screenshots | Hide, show | Hide where the OS can do that",
            "screenshots",
            choice("hide"),
            "hide | show",
        ),
        (
            "Storage check | 15 or 30 seconds; 1, 5, 15, 30 or 60 minutes; manually. Separately for a mobile network and the background | 1 minute while the app is open",
            "storage-check",
            parts([
                ("open", choice("1m")),
                ("mobile", choice("1m")),
                ("background", choice("manual")),
            ]),
            "(open: 15s | 30s | 1m | 5m | 15m | 30m | 60m | manual; mobile: 15s | 30s | 1m | 5m | 15m | 30m | 60m | manual; background: 15s | 30s | 1m | 5m | 15m | 30m | 60m | manual)",
        ),
        (
            "Downloading attachments | At once, on request, only over Wi-Fi | Computer: at once. Phone: on request",
            "attachment-download",
            choice("at-once"),
            "at-once | on-request | wifi-only",
        ),
        (
            r#"Trash | From 1 day to "do not purge" | 30 days"#,
            "trash",
            secs(30 * DAY),
            "s 86400.. | never",
        ),
        (
            r#"Password history | From 0 to "all" | 20"#,
            "password-history",
            number(20),
            "0.. | all",
        ),
        (
            "Guessing cost of unlocking on this device | From the minimum of the format and higher | Picked so that unlocking takes about a second",
            "unlock-cost",
            choice("auto"),
            "auto or (memory-mib: 64..256; passes: 3..64; lanes: 4..16)",
        ),
        (
            "Gathering of edits and frequency of snapshots | Time, number of records, volume | 2 seconds; 256 records or 1 MiB",
            "batching",
            parts([
                ("gather", secs(2)),
                ("records", number(256)),
                ("bytes", number(1024 * 1024)),
            ]),
            "(gather: s 0..60; records: 64..4096; bytes: 524288..16777216)",
        ),
        (
            r#"How long to wait for a silent device | From 30 days to "always" | 90 days"#,
            "silent-device",
            secs(90 * DAY),
            "s 2592000.. or always",
        ),
    ]
}

#[test]
fn recommended_values() {
    let (rows, expected) = (rows_of_the_design(), expected());
    assert_eq!(rows.len(), expected.len(), "rows of the design");
    assert_eq!(all().len(), rows.len(), "one setting for each row");
    for ((row, (text, id, value, values)), setting) in rows.iter().zip(expected).zip(all()) {
        assert_eq!(row.text, text, "the design changed, look at `{id}`");
        assert_eq!(setting.id, id, "settings are in the order of the design");
        assert_eq!(setting.level, row.level, "{id}");
        assert_eq!(setting.scope, row.scope, "{id}");
        assert_eq!(setting.recommended, value, "{id}");
        assert_eq!(short(&setting.values), values, "{id}");
        // "On Linux ..." and "Phone: ..." in the rows of these two.
        let elsewhere = match id {
            "unlock" => Some((On::Linux, set(&["yubikey", "password"]))),
            "attachment-download" => Some((On::Phone, choice("on-request"))),
            _ => None,
        };
        assert_eq!(setting.recommended_on, elsewhere, "{id}");
        // No key is fixed yet, and this is the first version of the list.
        assert_eq!((setting.base_key, setting.since), (None, 1), "{id}");
    }
}

#[test]
fn combined_settings_fit() {
    // "256 records or 1 MiB"
    let Values::Parts(batching) = setting("batching").values else {
        panic!("batching is not parts");
    };
    let names: Vec<_> = batching.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, ["gather", "records", "bytes"]);
    assert!(matches!(batching[0].1, Values::Time { .. }));
    assert!(matches!(batching[1].1, Values::Number { .. }));
    assert!(matches!(batching[2].1, Values::Number { .. }));

    // "New entries with confirmation: for chosen types and tags"
    let Values::Parts(new) = setting("confirm-new").values else {
        panic!("confirm-new is not parts");
    };
    let types = &["login", "note", "card", "identity", "ssh-key", "passkey"];
    assert_eq!(new[0], ("types", Values::Set(types)));
    assert!(matches!(new[1], ("tags", Values::Texts { .. })));
    assert_eq!(new.len(), 2);
}

/// A part of a setting that has parts, or has them as one alternative.
fn part(id: &str, name: &str) -> Values {
    let parts_of = |values: &Values| match values {
        Values::Parts(parts) => Some(*parts),
        _ => None,
    };
    let values = setting(id).values;
    let parts = match values {
        Values::Either(any) => any.iter().find_map(parts_of),
        _ => parts_of(&values),
    };
    let parts = parts.unwrap_or_else(|| panic!("{id} has no parts"));
    let found = parts.iter().find(|(part, _)| *part == name);
    found.unwrap_or_else(|| panic!("{id} has no `{name}`")).1
}

#[test]
fn recommended_is_allowed() {
    for setting in all() {
        let (id, values) = (setting.id, setting.values);
        assert!(values.allows(&setting.recommended), "{id}");
        if let Some((_, recommended)) = &setting.recommended_on {
            assert!(values.allows(recommended), "{id}");
        }
        assert!(!values.allows(&choice("no-such-choice")), "{id}");
    }

    // The check says no to what the design does not offer.
    let allows = |id, value| setting(id).values.allows(&value);
    let never = || Value::Time(None);

    assert!(allows("lock", choice("strict")));
    assert!(!allows("lock", choice("custom")));
    assert!(!part("lock", "idle").allows(&secs(9)));
    assert!(part("lock", "idle").allows(&secs(10)));
    assert!(part("lock", "idle").allows(&never()));

    assert!(allows("confirm-duration", secs(60 * 60)));
    assert!(!allows("confirm-duration", secs(60 * 60 + 1)));
    assert!(allows("confirm-duration", choice("vault-lock")));
    assert!(!allows("confirm-duration", never()));

    let clipboard = part("clipboard", "after");
    assert!(!clipboard.allows(&secs(4)));
    assert!(clipboard.allows(&secs(5)));
    assert!(clipboard.allows(&never()));
    assert!(!clipboard.allows(&number(5)));

    assert!(allows("handout-limit", choice("off")));
    assert!(!part("handout-limit", "short-entries").allows(&Value::Number(None)));

    assert!(!allows("trash", secs(DAY - 1)));
    assert!(allows("trash", never()));
    assert!(allows("password-history", number(0)));
    assert!(allows("password-history", Value::Number(None)));

    assert!(!allows("silent-device", secs(29 * DAY)));
    assert!(allows("silent-device", choice("always")));
    assert!(!allows("silent-device", never()));

    assert!(allows("unlock-cost", choice("auto")));
    let cost = part("unlock-cost", "memory-mib");
    assert!(!cost.allows(&number(63)));
    assert!(cost.allows(&number(256)));
    assert!(!cost.allows(&number(257)));
    assert!(!part("unlock-cost", "passes").allows(&number(2)));
    assert!(!part("unlock-cost", "lanes").allows(&number(3)));
    // The design still says what the least and the most above come from.
    let text = design().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains("Argon2id: 64 MiB, 3 passes, 4 lanes; this is the minimum"));
    assert!(text.contains("The format also sets an upper bound, 256 MiB of memory"));

    // Fewer would make snapshots without end out of confirmations alone.
    assert!(!part("batching", "records").allows(&number(63)));
    assert!(!part("batching", "bytes").allows(&number(512 * 1024 - 1)));
    assert!(!part("input-emulation", "delay").allows(&never()));

    assert!(!part("confirm-new", "types").allows(&set(&["file"])));
    let Values::Texts { most } = part("confirm-new", "tags") else {
        panic!("tags are not texts");
    };
    let tags = |count| Value::Texts(vec!["tag".to_string(); count]);
    assert!(part("confirm-new", "tags").allows(&tags(most)));
    assert!(!part("confirm-new", "tags").allows(&tags(most + 1)));
}

/// Alternatives of different kinds take values of different kinds, so no value
/// belongs to two of them.
fn assert_apart(values: Values) {
    match values {
        Values::Either(any) => {
            let kinds: Vec<_> = any.iter().map(std::mem::discriminant).collect();
            for (i, kind) in kinds.iter().enumerate() {
                assert!(!kinds[..i].contains(kind), "one kind twice: {values:?}");
            }
            for alternative in any {
                assert!(!matches!(alternative, Values::Either(_)), "{values:?}");
                assert_apart(*alternative);
            }
        }
        Values::Parts(parts) => parts.iter().for_each(|(_, values)| assert_apart(*values)),
        _ => {}
    }
}

#[test]
fn alternatives_never_overlap() {
    let either = all()
        .iter()
        .filter(|s| matches!(s.values, Values::Either(_)));
    let ids: Vec<_> = either.map(|setting| setting.id).collect();
    let expected = [
        "lock",
        "confirm-duration",
        "handout-limit",
        "unlock-cost",
        "silent-device",
    ];
    assert_eq!(ids, expected);
    all()
        .iter()
        .for_each(|setting| assert_apart(setting.values));
}
