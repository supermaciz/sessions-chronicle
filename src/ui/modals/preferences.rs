use std::path::PathBuf;

use adw::prelude::{
    ActionRowExt, AdwDialogExt, AlertDialogExt, ComboRowExt, PreferencesDialogExt,
    PreferencesGroupExt, PreferencesPageExt,
};
use gettextrs::gettext;
use gtk::gio;
use gtk::glib;
use gtk::prelude::{
    AccessibleExtManual, ButtonExt, DisplayExt, SettingsExt, SettingsExtManual, WidgetExt,
};
use relm4::{ComponentParts, ComponentSender, SimpleComponent, adw, gtk};
use sessions_chronicle_core::skills::{SKILLS, Skill};

use crate::config::APP_ID;
use crate::utils::skill_command::{SkillCommandContext, skill_command};
use crate::utils::terminal::Terminal;

const TERMINALS: &[Terminal] = &[
    Terminal::Auto,
    Terminal::Ptyxis,
    Terminal::Ghostty,
    Terminal::Foot,
    Terminal::Alacritty,
    Terminal::Kitty,
];

pub struct PreferencesDialog {
    root: adw::PreferencesDialog,
}

pub struct PreferencesInit {
    pub db_path: PathBuf,
    pub is_override: bool,
}

struct AgentSkillRow {
    row: adw::ActionRow,
    command_button: gtk::Button,
    copy_button: gtk::Button,
}

#[derive(Debug)]
pub enum PreferencesInput {
    ResetClicked,
    ResetConfirmed,
}

#[derive(Debug)]
pub enum PreferencesOutput {
    ReindexRequested,
}

impl SimpleComponent for PreferencesDialog {
    type Init = PreferencesInit;
    type Widgets = ();
    type Input = PreferencesInput;
    type Output = PreferencesOutput;
    type Root = adw::PreferencesDialog;

    fn init_root() -> Self::Root {
        adw::PreferencesDialog::builder().build()
    }

    fn init(
        PreferencesInit {
            db_path,
            is_override,
        }: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let settings = gio::Settings::new(APP_ID);
        let current_terminal = settings.string("resume-terminal");

        let combo_model = gio::ListStore::new::<gtk::StringObject>();
        let mut selected_index = 0u32;
        for (i, terminal) in TERMINALS.iter().enumerate() {
            combo_model.append(&gtk::StringObject::new(terminal.display_name()));
            if current_terminal.as_str() == terminal.to_str() {
                selected_index = i as u32;
            }
        }

        let page = adw::PreferencesPage::builder().title("General").build();

        // Session Resumption group
        let resumption_group = adw::PreferencesGroup::builder()
            .title("Session Resumption")
            .build();

        let combo_row = adw::ComboRow::builder()
            .title("Terminal")
            .subtitle("Terminal emulator for resuming sessions")
            .model(&combo_model)
            .selected(selected_index)
            .build();

        let terminal_settings = settings.clone();
        combo_row.connect_selected_notify(move |row| {
            let selected = row.selected();
            if let Some(terminal) = TERMINALS.get(selected as usize) {
                let _ = terminal_settings.set_string("resume-terminal", terminal.to_str());
            }
        });

        resumption_group.add(&combo_row);
        page.add(&resumption_group);

        // System Search group
        let (system_search_group, _, _) = build_system_search_group(&settings);
        page.add(&system_search_group);

        // Advanced group
        let advanced_group = adw::PreferencesGroup::builder().title("Advanced").build();

        // Database location row with copy button
        let db_path_str = db_path.to_string_lossy().to_string();
        let db_row = adw::ActionRow::builder()
            .title("Database Location")
            .subtitle(format!(
                "<tt>{}</tt>",
                glib::markup_escape_text(&db_path_str)
            ))
            .subtitle_lines(1)
            .activatable(false)
            .build();

        let copy_button = gtk::Button::builder()
            .icon_name("edit-copy-symbolic")
            .valign(gtk::Align::Center)
            .tooltip_text("Copy path to clipboard")
            .css_classes(["flat"])
            .build();

        {
            let db_path_str = db_path_str.clone();
            let root = root.clone();
            copy_button.connect_clicked(move |button| {
                let clipboard = button.display().clipboard();
                clipboard.set_text(&db_path_str);
                let toast = adw::Toast::new("Path copied to clipboard");
                toast.set_timeout(2);
                root.add_toast(toast);
            });
        }

        db_row.add_suffix(&copy_button);
        advanced_group.add(&db_row);

        let reset_row = adw::ActionRow::builder()
            .title("Reset session index")
            .subtitle("Clear and rebuild the entire session index from source files")
            .build();

        let reset_button = gtk::Button::builder()
            .label("Reset")
            .valign(gtk::Align::Center)
            .css_classes(["destructive-action"])
            .build();

        let input_sender = sender.input_sender().clone();
        reset_button.connect_clicked(move |_| {
            input_sender.send(PreferencesInput::ResetClicked).ok();
        });

        reset_row.add_suffix(&reset_button);
        advanced_group.add(&reset_row);

        let ctx = SkillCommandContext::detect(APP_ID);
        let (agent_skills_group, _) =
            build_agent_skills_group(SKILLS, |name| skill_command(name, &ctx), is_override, &root);
        page.add(&agent_skills_group);
        page.add(&advanced_group);

        root.add(&page);

        // Do NOT present here — the parent controls visibility.

        let model = Self { root: root.clone() };
        let widgets = ();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            PreferencesInput::ResetClicked => {
                let dialog = adw::AlertDialog::builder()
                    .heading("Reset session index?")
                    .body("This will clear and rebuild the entire session index from source files.")
                    .build();
                dialog.add_response("cancel", "Cancel");
                dialog.add_response("confirm", "Reset");
                dialog.set_response_appearance("confirm", adw::ResponseAppearance::Destructive);
                dialog.set_default_response(Some("cancel"));
                dialog.set_close_response("cancel");

                let input_sender = sender.input_sender().clone();
                dialog.connect_response(None, move |_, response| {
                    if response == "confirm" {
                        input_sender.send(PreferencesInput::ResetConfirmed).ok();
                    }
                });

                dialog.present(Some(&self.root));
            }
            PreferencesInput::ResetConfirmed => {
                sender.output(PreferencesOutput::ReindexRequested).unwrap();
            }
        }
    }

    fn update_view(&self, _widgets: &mut Self::Widgets, _sender: ComponentSender<Self>) {}
}

fn build_system_search_group(
    settings: &gio::Settings,
) -> (adw::PreferencesGroup, [adw::SwitchRow; 4], adw::ActionRow) {
    let group = adw::PreferencesGroup::builder()
        .title("System Search")
        .description("Details shown in Activities search results")
        .build();

    let rows = [
        adw::SwitchRow::builder().title("Project").build(),
        adw::SwitchRow::builder().title("Assistant name").build(),
        adw::SwitchRow::builder().title("Last activity").build(),
        adw::SwitchRow::builder()
            .title("Matching text")
            .subtitle("May reveal private session content")
            .build(),
    ];
    for (key, row) in [
        "search-provider-show-project",
        "search-provider-show-assistant",
        "search-provider-show-date",
        "search-provider-show-excerpts",
    ]
    .into_iter()
    .zip(&rows)
    {
        settings.bind(key, row, "active").build();
        group.add(row);
    }

    let signpost = adw::ActionRow::builder()
        .title("Turn system search on or off in Settings")
        .subtitle("Open Settings ▸ Search to manage search providers.")
        .activatable(false)
        .build();

    group.add(&signpost);

    (group, rows, signpost)
}

fn build_agent_skills_group(
    skills: &[Skill],
    command_for: impl Fn(&str) -> String,
    is_override: bool,
    toast_target: &adw::PreferencesDialog,
) -> (adw::PreferencesGroup, Vec<AgentSkillRow>) {
    const OVERRIDE_NOTE: &str =
        "Not tied to this window's database. Prefers the stable index by default.";

    let group = adw::PreferencesGroup::builder()
        .title("Agent Skills")
        .description("Instructions an AI assistant can follow to read your sessions. Copy one here, or print it with the command shown on its row.")
        .build();
    let mut rows = Vec::with_capacity(skills.len());

    for skill in skills {
        let name = skill.name;
        let command = command_for(name);
        let mut subtitle = format!(
            "{} · schema {}\n<tt>{}</tt>",
            glib::markup_escape_text(&gettext(skill.summary)),
            skill.schema,
            glib::markup_escape_text(&command)
        );
        if is_override {
            subtitle.push('\n');
            // Fixed constant with no `&` or `<`, so it is safe as markup.
            subtitle.push_str(OVERRIDE_NOTE);
        }

        let row = adw::ActionRow::builder()
            .title(name)
            .subtitle(subtitle)
            .subtitle_lines(0)
            .activatable(false)
            .build();
        let command_button = gtk::Button::builder()
            .icon_name("utilities-terminal-symbolic")
            .valign(gtk::Align::Center)
            .tooltip_text("Copy command")
            .css_classes(["flat"])
            .build();
        command_button.update_property(&[gtk::accessible::Property::Label(&format!(
            "Copy command for {name}"
        ))]);
        command_button.connect_clicked(glib::clone!(
            #[weak]
            toast_target,
            move |button| {
                button.display().clipboard().set_text(&command);
                let toast = adw::Toast::new("Command copied");
                toast.set_timeout(2);
                toast_target.add_toast(toast);
            }
        ));

        let copy_button = gtk::Button::builder()
            .label("Copy SKILL.md")
            .valign(gtk::Align::Center)
            .build();
        copy_button.update_property(&[gtk::accessible::Property::Label(&format!(
            "Copy SKILL.md for {name}"
        ))]);
        let text = skill.text;
        copy_button.connect_clicked(glib::clone!(
            #[weak]
            toast_target,
            move |button| {
                button.display().clipboard().set_text(text);
                let toast = adw::Toast::new(&format!("Skill \"{name}\" copied"));
                toast.set_timeout(2);
                toast_target.add_toast(toast);
            }
        ));

        let skill_row = AgentSkillRow {
            row,
            command_button,
            copy_button,
        };
        skill_row.row.add_suffix(&skill_row.command_button);
        skill_row.row.add_suffix(&skill_row.copy_button);
        group.add(&skill_row.row);
        rows.push(skill_row);
    }

    (group, rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use adw::prelude::PreferencesRowExt;
    use gtk::prelude::ListBoxRowExt;
    use sessions_chronicle_core::skills::{SKILLS, Skill};

    const OVERRIDE_NOTE: &str =
        "Not tied to this window's database. Prefers the stable index by default.";

    #[gtk::test]
    fn agent_skill_rows_match_design() {
        let dialog = adw::PreferencesDialog::new();
        let (group, rows) = build_agent_skills_group(
            SKILLS,
            |name| format!("sessions-chronicle --print-skill {name}"),
            false,
            &dialog,
        );
        assert_eq!(group.title().as_str(), "Agent Skills");
        assert_eq!(
            group.description().as_deref(),
            Some(
                "Instructions an AI assistant can follow to read your sessions. Copy one here, or print it with the command shown on its row."
            )
        );
        assert_eq!(rows.len(), SKILLS.len());
        let r = &rows[0];
        assert_eq!(r.row.title().as_str(), "query-sessions");
        assert!(!r.row.is_activatable());
        assert_eq!(r.row.subtitle_lines(), 0);
        assert_eq!(
            r.row.subtitle().as_deref(),
            Some(
                "Search indexed sessions, transcripts, and tool calls · schema 24\n<tt>sessions-chronicle --print-skill query-sessions</tt>"
            )
        );
        assert_eq!(
            r.command_button.icon_name().as_deref(),
            Some("utilities-terminal-symbolic")
        );
        assert_eq!(
            r.command_button.tooltip_text().as_deref(),
            Some("Copy command")
        );
        assert!(r.command_button.has_css_class("flat"));
        assert_eq!(r.copy_button.label().as_deref(), Some("Copy SKILL.md"));
    }

    #[gtk::test]
    fn agent_skill_row_shows_override_note_only_in_override_mode() {
        let dialog = adw::PreferencesDialog::new();
        let (_, rows) = build_agent_skills_group(SKILLS, |_| "cmd".into(), true, &dialog);
        assert!(
            rows[0]
                .row
                .subtitle()
                .unwrap()
                .ends_with(&format!("\n{OVERRIDE_NOTE}"))
        );
        let (_, rows) = build_agent_skills_group(SKILLS, |_| "cmd".into(), false, &dialog);
        assert!(!rows[0].row.subtitle().unwrap().contains(OVERRIDE_NOTE));
    }

    #[gtk::test]
    fn agent_skill_row_escapes_markup() {
        let skills = [Skill {
            name: "x",
            summary: "A & B <c>",
            schema: 23,
            text: "",
        }];
        let dialog = adw::PreferencesDialog::new();
        let (_, rows) = build_agent_skills_group(
            &skills,
            |_| "/tmp/a&b<c>/s --print-skill x".into(),
            false,
            &dialog,
        );
        assert_eq!(
            rows[0].row.subtitle().as_deref(),
            Some(
                "A &amp; B &lt;c&gt; · schema 23\n<tt>/tmp/a&amp;b&lt;c&gt;/s --print-skill x</tt>"
            )
        );
    }

    #[gtk::test]
    fn system_search_rows_match_schema_and_design() {
        if gio::SettingsSchemaSource::default()
            .and_then(|source| source.lookup(APP_ID, true))
            .is_none()
        {
            return;
        }

        let keys = [
            "search-provider-show-project",
            "search-provider-show-assistant",
            "search-provider-show-date",
            "search-provider-show-excerpts",
        ];
        let defaults = [true, true, true, false];
        let settings = gio::Settings::new(APP_ID);
        settings.delay();
        for key in keys {
            settings.reset(key);
        }

        let (group, rows, signpost) = build_system_search_group(&settings);

        assert_eq!(group.title().as_str(), "System Search");
        assert_eq!(
            group.description().as_deref(),
            Some("Details shown in Activities search results")
        );
        assert_eq!(
            rows.each_ref().map(|r| r.title().to_string()),
            [
                "Project",
                "Assistant name",
                "Last activity",
                "Matching text"
            ]
        );
        assert_eq!(
            rows[3].subtitle().as_deref(),
            Some("May reveal private session content")
        );
        assert_eq!(
            signpost.title().as_str(),
            "Turn system search on or off in Settings"
        );
        assert!(!signpost.is_activatable());
        assert_eq!(rows.each_ref().map(|r| r.is_active()), defaults);

        for i in 0..keys.len() {
            rows[i].set_active(!defaults[i]);
            assert_eq!(settings.boolean(keys[i]), !defaults[i]);
            assert_eq!(
                rows.each_ref().map(|r| r.is_active()),
                std::array::from_fn(|j| defaults[j] ^ (i == j))
            );
            settings.set_boolean(keys[i], defaults[i]).unwrap();
            assert_eq!(rows[i].is_active(), defaults[i]);
        }
        settings.revert();
    }
}
