use std::fs;
use std::path::Path;

use sessions_chronicle_core::AiAssistant;

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

#[test]
fn each_assistant_symbolic_svg_is_installed_for_flatpak_export() {
    let root = repo_root();
    let meson = fs::read_to_string(root.join("data/icons/meson.build")).unwrap();
    assert!(
        meson.contains("rename: '@0@-@1@'.format(application_id, icon)"),
        "install each assistant SVG again as @application_id@-<file> so Flatpak exports $FLATPAK_ID-foo"
    );

    for assistant in AiAssistant::ALL {
        let file = format!("{}.svg", assistant.icon_name());
        assert!(
            assistant.icon_name().ends_with("-symbolic"),
            "{} must stay a symbolic icon name",
            assistant.icon_name()
        );
        assert!(
            root.join("data/icons").join(&file).is_file(),
            "missing data/icons/{file}"
        );
        assert!(
            meson.contains(&format!("'{file}'")),
            "data/icons/meson.build must list {file}"
        );
    }
}
