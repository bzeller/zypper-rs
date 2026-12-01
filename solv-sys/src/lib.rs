#![allow(non_upper_case_globals)]
#![allow(non_camel_case_types)]
#![allow(non_snake_case)]
// bindgen emits declarations for C runtime symbols (memcpy, strlen, ...) taken
// from the system headers. They are correct C prototypes, not conflicting Rust
// definitions, so the newer rustc lint about runtime symbols does not apply.
#![allow(suspicious_runtime_symbol_definitions)]

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
