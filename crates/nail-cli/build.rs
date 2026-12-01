//! Embeds the build's git commit and date for About Nail (R9, ADR 0259;
//! `nail_build_info::build_info!` in `serve.rs`).

fn main() {
    nail_build_info::emit();
}
