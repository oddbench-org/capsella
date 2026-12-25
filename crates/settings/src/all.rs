//! The list itself, in the order of the tables of the design.

use std::sync::LazyLock;
use std::time::Duration;

use crate::{Level, On, Scope, Setting, Value, Values};

/// Every setting.
pub fn all() -> &'static [Setting] {
    static ALL: LazyLock<Vec<Setting>> = LazyLock::new(list);
    &ALL
}

/// What can be chosen and what is recommended.
type Offer = (Values, Value);

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// The numbers of the guessing cost. Their least is the minimum of Argon2id in
/// the format, and the most of the memory its upper bound.
const COST: Values = Values::Parts(&[
    ("memory-mib", within(64, 256)),
    // The most of these two is not in the design.
    ("passes", within(3, 64)),
    ("lanes", within(4, 16)),
]);

fn list() -> Vec<Setting> {
    use Level::{CommandLineOnly, Main, More};

    let on_off: &[_] = &["on", "off"];
    let unlock = |some| set(&["biometrics", "yubikey", "password"], some);
    // The least is ours: a day. A month is 30 days.
    let every = |period| time(DAY, None, true, Some(period));
    // The least of both is ours: one entry, one minute.
    let limit = |n| number(1, None, false, Some(n));
    let window = |period| time(MINUTE, None, false, Some(period));
    let interval = |one| {
        let all = &["15s", "30s", "1m", "5m", "15m", "30m", "60m", "manual"];
        choice(all, one)
    };
    let download = |one| choice(&["at-once", "on-request", "wifi-only"], one);

    vec![
        Main.device(
            "lock",
            // A named mode, or the parts of "Custom".
            either(
                choice(&["convenient", "normal", "strict"], "normal"),
                Values::Parts(&[
                    (
                        "idle",
                        Values::Time {
                            least_s: 10,
                            most_s: None,
                            never: true,
                        },
                    ),
                    // `reboot`: after a reboot the password is needed.
                    (
                        "events",
                        Values::Set(&[
                            "screen-lock",
                            "sleep",
                            "user-switch",
                            "key-removed",
                            "reboot",
                        ]),
                    ),
                ]),
            ),
        ),
        // On this device the password always opens too.
        Main.device("unlock", unlock(&["biometrics"]))
            .on(On::Linux, Value::Set(vec!["yubikey", "password"])),
        Main.device(
            "confirm-duration",
            // A time, where zero is "every time", or the event that ends it.
            either(
                time(0, Some(HOUR), false, Some(0)),
                Values::Choice(&["app-close", "screen-lock", "sleep", "vault-lock"]),
            ),
        ),
        Main.device(
            "clipboard",
            parts([
                ("after", time(5, None, true, Some(30))),
                ("on-paste", choice(on_off, "off")),
            ]),
        ),
        Main.device(
            "save-offer",
            parts([
                ("offer", choice(&["always", "never"], "always")),
                // The most is ours.
                ("except", texts(1000)),
            ]),
        ),
        Main.base(
            "address-form",
            choice(&["site", "host", "no-query", "full"], "host"),
        ),
        Main.device("keyboard-suggestions", choice(on_off, "on")),
        Main.device(
            "reminders",
            parts([("password", every(30 * DAY)), ("sheet", every(180 * DAY))]),
        ),
        Main.device(
            "update-check",
            choice(&["auto", "on-request", "never"], "auto"),
        ),
        Main.device("language", choice(&["system", "en", "ru"], "system")),
        Main.device("theme", choice(&["system", "light", "dark"], "system")),
        More.device("vaults", choice(&["together", "separately"], "together")),
        More.device(
            "handout-limit",
            either(
                parts([
                    ("short-entries", limit(10)),
                    ("short-time", window(5 * MINUTE)),
                    ("long-entries", limit(40)),
                    ("long-time", window(DAY)),
                ]),
                Values::Choice(&["off"]),
            ),
        ),
        More.device(
            "confirm-with",
            choice(&["yubikey", "biometrics", "either"], "either"),
        ),
        More.base(
            "confirm-new",
            parts([
                (
                    "types",
                    set(
                        &["login", "note", "card", "identity", "ssh-key", "passkey"],
                        &[],
                    ),
                ),
                // The most is ours.
                ("tags", texts(100)),
            ]),
        ),
        // No regular expression here: it is written for one address.
        More.base(
            "address-rule",
            choice(&["site", "host", "starts-with", "exact", "never"], "host"),
        ),
        More.device("fill-on-load", choice(&["off", "chosen", "all"], "off")),
        More.device(
            "cli-passwords",
            choice(&["window", "every-time", "no-questions", "off"], "window"),
        ),
        More.device(
            "input-emulation",
            parts([
                ("mode", choice(on_off, "off")),
                // The most is ours.
                ("delay", time(0, Some(10), false, Some(0))),
            ]),
        ),
        More.device("screenshots", choice(&["hide", "show"], "hide")),
        More.device(
            "storage-check",
            parts([
                ("open", interval("1m")),
                // The defaults of these two are ours.
                ("mobile", interval("1m")),
                ("background", interval("manual")),
            ]),
        ),
        More.device("attachment-download", download("at-once"))
            .on(On::Phone, Value::Choice("on-request")),
        More.base("trash", time(DAY, None, true, Some(30 * DAY))),
        More.base("password-history", number(0, None, true, Some(20))),
        CommandLineOnly.device("unlock-cost", either(choice(&["auto"], "auto"), COST)),
        CommandLineOnly.device(
            "batching",
            // Every bound is ours. The confirmations of one snapshot, up to 31
            // records, must not reach the next one by themselves.
            parts([
                ("gather", time(0, Some(MINUTE), false, Some(2))),
                ("records", number(64, Some(4096), false, Some(256))),
                (
                    "bytes",
                    number(512 << 10, Some(16 << 20), false, Some(1 << 20)),
                ),
            ]),
        ),
        CommandLineOnly.base(
            "silent-device",
            either(
                time(30 * DAY, None, false, Some(90 * DAY)),
                Values::Choice(&["always"]),
            ),
        ),
    ]
}

impl Level {
    fn device(self, id: &'static str, (values, recommended): Offer) -> Setting {
        Setting {
            id,
            scope: Scope::Device,
            level: self,
            values,
            recommended,
            recommended_on: None,
            base_key: None,
            since: 1,
        }
    }

    fn base(self, id: &'static str, offer: Offer) -> Setting {
        Setting {
            scope: Scope::Base,
            ..self.device(id, offer)
        }
    }
}

impl Setting {
    /// Recommends something else on one platform.
    fn on(self, platform: On, recommended: Value) -> Setting {
        Setting {
            recommended_on: Some((platform, recommended)),
            ..self
        }
    }
}

/// Either of two kinds of value. The recommended one is of the first.
fn either((first, recommended): Offer, other: Values) -> Offer {
    (Values::Either(vec![first, other].leak()), recommended)
}

const fn within(least: u64, most: u64) -> Values {
    Values::Number {
        least,
        most: Some(most),
        all: false,
    }
}

fn choice(all: &'static [&'static str], one: &'static str) -> Offer {
    (Values::Choice(all), Value::Choice(one))
}

fn time(least_s: u64, most_s: Option<u64>, never: bool, secs: Option<u64>) -> Offer {
    let values = Values::Time {
        least_s,
        most_s,
        never,
    };
    (values, Value::Time(secs.map(Duration::from_secs)))
}

fn number(least: u64, most: Option<u64>, all: bool, one: Option<u64>) -> Offer {
    (Values::Number { least, most, all }, Value::Number(one))
}

fn set(all: &'static [&'static str], some: &[&'static str]) -> Offer {
    (Values::Set(all), Value::Set(some.to_vec()))
}

/// No texts of the owner to begin with.
fn texts(most: usize) -> Offer {
    (Values::Texts { most }, Value::Texts(Vec::new()))
}

fn parts<const N: usize>(parts: [(&'static str, Offer); N]) -> Offer {
    let (values, recommended): (Vec<_>, Vec<_>) = parts
        .into_iter()
        .map(|(name, (values, one))| ((name, values), (name, one)))
        .unzip();
    // Leaked once: the list is built once and lives as long as the program.
    (Values::Parts(values.leak()), Value::Parts(recommended))
}
