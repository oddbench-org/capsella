//! A value against what can be chosen, on values made by hand.

use std::time::Duration;

use capsella_settings::{Value, Values};

const ON_OFF: Values = Values::Choice(&["on", "off"]);
const FROM_FIVE: Values = Values::Time {
    least_s: 5,
    most_s: Some(10),
    never: false,
};
const LETTERS: Values = Values::Set(&["a", "b", "c"]);
const PARTS: Values = Values::Parts(&[("switch", ON_OFF), ("wait", FROM_FIVE)]);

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

#[test]
fn a_choice_is_one_of_the_list() {
    assert!(ON_OFF.allows(&choice("off")));
    assert!(!ON_OFF.allows(&choice("maybe")));
}

#[test]
fn a_time_keeps_its_bounds() {
    assert!(!FROM_FIVE.allows(&secs(4)));
    assert!(FROM_FIVE.allows(&secs(5)));
    assert!(FROM_FIVE.allows(&secs(10)));
    assert!(!FROM_FIVE.allows(&secs(11)));
    assert!(!FROM_FIVE.allows(&Value::Time(None)));
    let open = Values::Time {
        least_s: 5,
        most_s: None,
        never: true,
    };
    assert!(open.allows(&secs(u64::MAX)));
    assert!(open.allows(&Value::Time(None)));
}

#[test]
fn a_number_keeps_its_bounds() {
    let few = Values::Number {
        least: 2,
        most: Some(3),
        all: false,
    };
    assert!(!few.allows(&number(1)));
    assert!(few.allows(&number(2)));
    assert!(few.allows(&number(3)));
    assert!(!few.allows(&number(4)));
    assert!(!few.allows(&Value::Number(None)));
    let open = Values::Number {
        least: 0,
        most: None,
        all: true,
    };
    assert!(open.allows(&number(u64::MAX)));
    assert!(open.allows(&Value::Number(None)));
}

/// The order of the list is the one form of a set.
#[test]
fn a_set_has_one_form() {
    assert!(LETTERS.allows(&set(&[])));
    assert!(LETTERS.allows(&set(&["a", "c"])));
    assert!(LETTERS.allows(&set(&["a", "b", "c"])));
    assert!(!LETTERS.allows(&set(&["c", "a"])));
    assert!(!LETTERS.allows(&set(&["a", "a"])));
    assert!(!LETTERS.allows(&set(&["d"])));
}

#[test]
fn texts_are_counted_and_not_blank() {
    let two = Values::Texts { most: 2 };
    let texts = |some: &[&str]| Value::Texts(some.iter().map(|s| s.to_string()).collect());
    assert!(two.allows(&texts(&[])));
    assert!(two.allows(&texts(&["one", " two "])));
    assert!(!two.allows(&texts(&["1", "2", "3"])));
    assert!(!two.allows(&texts(&[""])));
    assert!(!two.allows(&texts(&["one", " \t"])));
}

#[test]
fn parts_are_all_there_by_name_and_in_order() {
    let parts = |some: &[(&'static str, Value)]| Value::Parts(some.to_vec());
    let switch = ("switch", choice("on"));
    let wait = ("wait", secs(5));
    assert!(PARTS.allows(&parts(&[switch.clone(), wait.clone()])));
    assert!(!PARTS.allows(&parts(std::slice::from_ref(&switch))));
    assert!(!PARTS.allows(&parts(&[switch.clone(), wait.clone(), wait.clone()])));
    assert!(!PARTS.allows(&parts(&[wait.clone(), switch.clone()])));
    assert!(!PARTS.allows(&parts(&[switch.clone(), ("delay", secs(5))])));
    assert!(!PARTS.allows(&parts(&[switch, ("wait", secs(4))])));
}

#[test]
fn either_takes_what_one_alternative_takes() {
    let either = Values::Either(&[ON_OFF, FROM_FIVE]);
    assert!(either.allows(&choice("on")));
    assert!(either.allows(&secs(5)));
    assert!(!either.allows(&choice("maybe")));
    assert!(!either.allows(&secs(4)));
    assert!(!either.allows(&number(5)));
}

#[test]
fn a_value_of_another_kind_is_refused() {
    assert!(!ON_OFF.allows(&secs(5)));
    assert!(!FROM_FIVE.allows(&number(5)));
    assert!(!LETTERS.allows(&choice("a")));
    assert!(!PARTS.allows(&choice("on")));
}
