Based on crates.io egui_dock 0.19.1 (MIT, see LICENSE).
Archive SHA-256 db51b9023b9d65cb4d561fd981946f987c54f25413c75b2c8e634c774c3d70ad.

Keep the upstream src, README and license. Cargo.toml comes from Cargo.toml.orig
without dev targets or paste. The separator code uses explicit Rect methods and
CursorIcon variants in the existing duplicate! tables. Recheck upstream on each
egui upgrade and return to crates.io when the dependency is gone.
Explicit f32 suffixes in stroke widths avoid Rust 1.100 fallback warnings.
