// TODO(Task 3): remove this allowance when the preferences dialog uses the module.
#[allow(dead_code)]
pub mod skill_command;
pub mod terminal;
pub use sessions_chronicle_core::utils::text_match;
use std::env;
use std::path::Path;

pub(crate) fn is_flatpak() -> bool {
    Path::new("/.flatpak-info").exists() || env::var("FLATPAK_ID").is_ok()
}
