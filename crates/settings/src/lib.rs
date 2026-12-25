//! Every setting of Capsella, described once. The app, the command line and the
//! document are built from this list.

mod all;
mod item;

pub use all::all;
pub use item::{Level, On, Scope, Setting, Value, Values};
