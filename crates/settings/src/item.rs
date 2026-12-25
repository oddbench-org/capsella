//! What describes one setting.

use std::time::Duration;

/// Where a setting applies and is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// One device, in its local copy.
    Device,
    /// The vault, the same on every device.
    Base,
}

/// Where a setting is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// In view.
    Main,
    /// Under "Advanced".
    More,
    CommandLineOnly,
}

/// A platform that has a recommendation of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    Linux,
    Phone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    /// The name that users type and scripts store, so it never changes.
    pub id: &'static str,
    pub scope: Scope,
    pub level: Level,
    pub values: Values,
    pub recommended: Value,
    /// What is recommended instead on one platform.
    pub recommended_on: Option<(On, Value)>,
    /// The key in the vault. The format specification has not fixed the keys
    /// yet, so it is `None` everywhere: nothing can be stored under a guess.
    pub base_key: Option<u16>,
    /// The version of the list that brought the setting.
    pub since: u32,
}

/// What can be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Values {
    Choice(&'static [&'static str]),
    /// From `least_s` to `most_s` seconds; `never` allows no time at all.
    Time {
        least_s: u64,
        most_s: Option<u64>,
        never: bool,
    },
    /// From `least` to `most`; `all` allows no limit.
    Number {
        least: u64,
        most: Option<u64>,
        all: bool,
    },
    /// Any of these, each at most once.
    Set(&'static [&'static str]),
    /// Up to `most` texts of the owner, none of them blank.
    Texts {
        most: usize,
    },
    /// Several named values in one setting.
    Parts(&'static [(&'static str, Values)]),
    /// A value of one of these. No two are of the same kind, so a value
    /// belongs to one of them at most.
    Either(&'static [Values]),
}

/// One choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Choice(&'static str),
    /// `None` is "never".
    Time(Option<Duration>),
    /// `None` is "all".
    Number(Option<u64>),
    /// In the order of [`Values::Set`].
    Set(Vec<&'static str>),
    Texts(Vec<String>),
    /// Every part of [`Values::Parts`], in its order.
    Parts(Vec<(&'static str, Value)>),
}

impl Values {
    /// Whether `value` is one of these values.
    pub fn allows(&self, value: &Value) -> bool {
        match (self, value) {
            (Values::Either(any), _) => any.iter().any(|values| values.allows(value)),
            (Values::Choice(all), Value::Choice(one)) => all.contains(one),
            (
                &Values::Time {
                    least_s,
                    most_s,
                    never,
                },
                &Value::Time(time),
            ) => time.map_or(never, |time| {
                time >= Duration::from_secs(least_s)
                    && most_s.is_none_or(|most| time <= Duration::from_secs(most))
            }),
            (&Values::Number { least, most, all }, &Value::Number(number)) => {
                number.map_or(all, |n| n >= least && most.is_none_or(|most| n <= most))
            }
            (Values::Set(all), Value::Set(some)) => {
                // Each is looked for after the one before it, so the order is
                // that of the list and nothing comes twice.
                let mut rest = all.iter();
                some.iter().all(|one| rest.any(|next| next == one))
            }
            (Values::Texts { most }, Value::Texts(texts)) => {
                texts.len() <= *most && texts.iter().all(|text| !text.trim().is_empty())
            }
            (Values::Parts(parts), Value::Parts(given)) => {
                parts.len() == given.len()
                    && (parts.iter().zip(given))
                        .all(|((name, values), (of, value))| name == of && values.allows(value))
            }
            _ => false,
        }
    }
}
