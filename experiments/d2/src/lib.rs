//! Hand-written codecs for the D2 experiment.
//!
//! These parsers measure the source a `packet` declaration would have to
//! replace. They are not a Sting compiler and they do not implement `packet`.

#![forbid(unsafe_code)]

pub mod elf;
pub mod http;
pub mod tlv;
