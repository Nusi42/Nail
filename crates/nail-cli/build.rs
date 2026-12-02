//! Embeds the build's git commit and date (R9, ADR 0259) and the
//! third-party licence list (R11, ADR 0269) for About Nail
//! (`nail_build_info::build_info!` / `third_party_licences!` in `serve.rs`
//! and `mcp.rs`).

fn main() {
    nail_build_info::emit();
}
