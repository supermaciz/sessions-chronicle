#![cfg(unix)]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::Connection;
use sessions_chronicle_core::AiAssistant;
use sessions_chronicle_core::database::schema::initialize_database;
use sessions_chronicle_search_provider::config::{
    APP_ID, application_object_path, bus_name, provider_object_path,
};
use tempfile::TempDir;
use zbus::zvariant::{OwnedValue, Str};

#[zbus::proxy(
    interface = "org.gnome.Shell.SearchProvider2",
    default_service = "dev.maciz.sessionschronicle.Devel.SearchProvider",
    default_path = "/dev/maciz/sessionschronicle/Devel/SearchProvider"
)]
trait SearchProvider {
    fn get_initial_result_set(&self, terms: Vec<String>) -> zbus::Result<Vec<String>>;
    fn get_subsearch_result_set(
        &self,
        previous_results: Vec<String>,
        terms: Vec<String>,
    ) -> zbus::Result<Vec<String>>;
    fn get_result_metas(
        &self,
        identifiers: Vec<String>,
    ) -> zbus::Result<Vec<HashMap<String, OwnedValue>>>;
    fn activate_result(
        &self,
        identifier: String,
        terms: Vec<String>,
        timestamp: u32,
    ) -> zbus::Result<()>;
    fn launch_search(&self, terms: Vec<String>, timestamp: u32) -> zbus::Result<()>;
}

fn seed_database(path: &Path) {
    let connection = Connection::open(path).unwrap();
    initialize_database(&connection).unwrap();
    connection
        .execute(
            "INSERT INTO sessions (
                 id, first_prompt, tool, start_time, message_count, file_path,
                 last_updated, is_subagent
             ) VALUES ('known', 'Private bus prompt', 'claude_code', 1700000000,
                       1, '/known.jsonl', 4102444800, 0)",
            [],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO messages (
                 session_id, message_index, role, content, timestamp
             ) VALUES ('known', 0, 'user', 'aki transcript secret', 1700000000)",
            [],
        )
        .unwrap();
}

fn install_settings(temp: &TempDir, keys: &[(&str, bool)]) {
    let schema_dir = temp.path().join("schemas");
    fs::create_dir_all(&schema_dir).unwrap();
    let keys: String = keys
        .iter()
        .map(|(suffix, default)| {
            format!(
                "    <key name=\"search-provider-show-{suffix}\" type=\"b\"><default>{default}</default></key>\n"
            )
        })
        .collect();
    fs::write(
        schema_dir.join("org.gnome.SessionsChronicle.gschema.xml"),
        format!(
            r#"<schemalist>
  <schema id="dev.maciz.sessionschronicle.Devel" path="/dev/maciz/sessionschronicle/Devel/">
{keys}  </schema>
</schemalist>
"#
        ),
    )
    .unwrap();
    Command::new("glib-compile-schemas")
        .arg(&schema_dir)
        .status()
        .unwrap()
        .success()
        .then_some(())
        .expect("glib-compile-schemas");
}

fn write_settings(temp: &TempDir, values: &[(&str, bool)]) {
    let config_dir = temp.path().join("config").join("glib-2.0").join("settings");
    fs::create_dir_all(&config_dir).unwrap();
    let mut contents = String::from("[dev/maciz/sessionschronicle/Devel]\n");
    for (suffix, value) in values {
        contents.push_str(&format!("search-provider-show-{suffix}={value}\n"));
    }
    let staged = config_dir.join("keyfile.tmp");
    fs::write(&staged, contents).unwrap();
    fs::rename(&staged, config_dir.join("keyfile")).unwrap();
}

/// Compiles a schema whose keys default to `values` and writes the same values as keyfile
/// overrides.
///
/// Use this only when schema defaults and keyfile overrides are the same. When a test needs
/// different schema defaults and keyfile overrides, call `install_settings` and `write_settings`
/// separately.
fn configure_settings(temp: &TempDir, values: &[(&str, bool)]) {
    install_settings(temp, values);
    write_settings(temp, values);
}

/// Creates a temporary directory holding a seeded `sessions.db`.
fn seeded_fixture() -> (TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("sessions.db");
    seed_database(&database);
    (temp, database)
}

/// Serializes tests that claim the provider's bus name; `None` means no session bus.
fn private_bus_lock() -> Option<MutexGuard<'static, ()>> {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        eprintln!("skipping private-bus test: DBUS_SESSION_BUS_ADDRESS is absent");
        return None;
    }
    Some(
        BUS_NAME_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner()),
    )
}

fn provider(database: &Path, settings: &TempDir) -> Child {
    Command::new(env!("CARGO_BIN_EXE_sessions-chronicle-search-provider"))
        .arg("--database")
        .arg(database)
        .env("GSETTINGS_SCHEMA_DIR", settings.path().join("schemas"))
        .env("GSETTINGS_BACKEND", "keyfile")
        .env("XDG_CONFIG_HOME", settings.path().join("config"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn pid(&self) -> u32 {
        self.0.as_ref().expect("child is alive").id()
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

async fn connection() -> &'static zbus::Connection {
    let connection = zbus::Connection::session().await.unwrap();
    Box::leak(Box::new(connection))
}

/// Wait for `pid` to own the provider's well-known name before any call is made.
///
/// Probing readiness with a provider method would defeat the purpose: a call to an
/// unowned name is exactly what makes D-Bus start the service. On a machine where the
/// app is installed, that starts the *installed* provider against the *real* database
/// instead of the child this test spawned against its fixture. `NameHasOwner` and
/// `GetConnectionUnixProcessID` never activate anything, so the wait stays inert and
/// the ownership assertion turns a silent hijack into a clear failure.
async fn proxy_owned_by(pid: u32) -> SearchProviderProxy<'static> {
    let connection = connection().await;
    let dbus = zbus::fdo::DBusProxy::new(connection).await.unwrap();
    let name = zbus::names::BusName::try_from(bus_name(APP_ID)).unwrap();
    for _ in 0..500 {
        if dbus.name_has_owner(name.clone()).await.unwrap_or(false) {
            let owner = dbus
                .get_connection_unix_process_id(name.clone())
                .await
                .unwrap_or(0);
            assert_eq!(
                owner,
                pid,
                "{} was taken by pid {owner}, not the provider this test spawned (pid {pid}); \
                 an installed D-Bus activation file is shadowing the fixture",
                bus_name(APP_ID)
            );
            return SearchProviderProxy::new(connection).await.unwrap();
        }
        async_io::Timer::after(Duration::from_millis(10)).await;
    }
    panic!("provider did not acquire {}", bus_name(APP_ID));
}

fn assistant_gicon(assistant: AiAssistant) -> String {
    format!("{APP_ID}-{}", assistant.icon_name())
}

fn value(meta: &HashMap<String, OwnedValue>, key: &str) -> String {
    meta.get(key)
        .unwrap()
        .downcast_ref::<Str>()
        .unwrap()
        .to_string()
}

/// Searches for the seeded `aki` term and asserts it finds only the `known` session.
async fn search_known(proxy: &SearchProviderProxy<'_>) -> Vec<String> {
    let ids = proxy
        .get_initial_result_set(vec!["aki".into()])
        .await
        .unwrap();
    assert_eq!(ids, ["known"]);
    ids
}

async fn wait_for_description(
    proxy: &SearchProviderProxy<'_>,
    ids: &[String],
    expected: &str,
) -> String {
    let mut last_description = None;
    futures_lite::future::or(
        async {
            loop {
                let metas = proxy.get_result_metas(ids.to_vec()).await.unwrap();
                assert_eq!(metas.len(), 1);
                assert_eq!(value(&metas[0], "id"), "known");
                let description = value(&metas[0], "description");
                if description == expected {
                    return Some(description);
                }
                last_description = Some(description);
                async_io::Timer::after(Duration::from_millis(25)).await;
            }
        },
        async {
            async_io::Timer::after(Duration::from_secs(5)).await;
            None
        },
    )
    .await
    .unwrap_or_else(|| {
        panic!(
            "timed out waiting for {expected:?}; last observed description: {last_description:?}"
        )
    })
}

#[derive(Debug)]
struct ActivationCall {
    action: String,
    parameters: Vec<String>,
    platform_data: HashMap<String, String>,
}

struct MockApplication {
    sender: async_channel::Sender<ActivationCall>,
}

#[zbus::interface(name = "org.freedesktop.Application")]
impl MockApplication {
    async fn activate_action(
        &self,
        action: String,
        parameters: Vec<OwnedValue>,
        platform_data: HashMap<String, OwnedValue>,
    ) {
        let parameters = parameters
            .into_iter()
            .map(|value| value.downcast_ref::<Str>().unwrap().to_string())
            .collect();
        let platform_data = platform_data
            .into_iter()
            .map(|(key, value)| (key, value.downcast_ref::<Str>().unwrap().to_string()))
            .collect();
        let _ = self
            .sender
            .send(ActivationCall {
                action,
                parameters,
                platform_data,
            })
            .await;
    }
}

static BUS_NAME_LOCK: Mutex<()> = Mutex::new(());

async fn recv_activation_call(
    receiver: &async_channel::Receiver<ActivationCall>,
) -> ActivationCall {
    futures_lite::future::or(
        async { receiver.recv().await.expect("activation channel closed") },
        async {
            async_io::Timer::after(Duration::from_secs(5)).await;
            panic!("timed out waiting for ActivateAction call");
        },
    )
    .await
}

async fn mock_application() -> (zbus::Connection, async_channel::Receiver<ActivationCall>) {
    let (sender, receiver) = async_channel::unbounded();
    let connection = zbus::connection::Builder::session()
        .unwrap()
        .name(APP_ID)
        .unwrap()
        .serve_at(application_object_path(APP_ID), MockApplication { sender })
        .unwrap()
        .build()
        .await
        .unwrap();
    (connection, receiver)
}

#[test]
fn private_bus_provider_contract_and_fresh_process_metadata() {
    let Some(_lock) = private_bus_lock() else {
        return;
    };

    async_io::block_on(async {
        let (temp, database) = seeded_fixture();
        configure_settings(&temp, &[("excerpts", false)]);

        let child = ChildGuard::new(provider(&database, &temp));
        let provider_proxy = proxy_owned_by(child.pid()).await;

        let xml: String = connection()
            .await
            .call_method(
                Some(bus_name(APP_ID)),
                provider_object_path(APP_ID),
                Some("org.freedesktop.DBus.Introspectable"),
                "Introspect",
                &(),
            )
            .await
            .unwrap()
            .body()
            .deserialize()
            .unwrap();
        for (name, input, output) in [
            (
                "GetInitialResultSet",
                "<arg name=\"terms\" type=\"as\" direction=\"in\"/>",
                "<arg type=\"as\" direction=\"out\"/>",
            ),
            (
                "GetSubsearchResultSet",
                "<arg name=\"previous_results\" type=\"as\" direction=\"in\"/>",
                "<arg type=\"as\" direction=\"out\"/>",
            ),
            (
                "GetResultMetas",
                "<arg name=\"identifiers\" type=\"as\" direction=\"in\"/>",
                "<arg type=\"aa{sv}\" direction=\"out\"/>",
            ),
            (
                "ActivateResult",
                "<arg name=\"identifier\" type=\"s\" direction=\"in\"/>",
                "<arg name=\"timestamp\" type=\"u\" direction=\"in\"/>",
            ),
            (
                "LaunchSearch",
                "<arg name=\"terms\" type=\"as\" direction=\"in\"/>",
                "<arg name=\"timestamp\" type=\"u\" direction=\"in\"/>",
            ),
        ] {
            assert!(xml.contains(&format!("name=\"{name}\"")));
            assert!(xml.contains(input));
            assert!(xml.contains(output));
        }

        assert!(
            provider_proxy
                .get_initial_result_set(vec!["ak".into()])
                .await
                .unwrap()
                .is_empty()
        );
        search_known(&provider_proxy).await;

        // Narrowing must never subtract from what the same terms return on their own:
        // Shell's previous set is capped, so intersecting with it would permanently drop
        // matches that fell outside the cap of an earlier, shorter query.
        let subsearch = provider_proxy
            .get_subsearch_result_set(vec!["outside".into(), "known".into()], vec!["aki".into()])
            .await
            .unwrap();
        assert_eq!(subsearch, ["known"]);

        let from_empty = provider_proxy
            .get_subsearch_result_set(Vec::new(), vec!["aki".into()])
            .await
            .unwrap();
        assert_eq!(from_empty, ["known"]);

        let from_unrelated = provider_proxy
            .get_subsearch_result_set(vec!["outside".into()], vec!["aki".into()])
            .await
            .unwrap();
        assert_eq!(from_unrelated, ["known"]);

        let hidden = provider_proxy
            .get_result_metas(vec!["known".into(), "missing".into(), "known".into()])
            .await
            .unwrap();
        assert_eq!(hidden.len(), 3);
        assert_eq!(value(&hidden[0], "id"), "known");
        assert_eq!(value(&hidden[1], "id"), "missing");
        assert_eq!(value(&hidden[1], "name"), "Session unavailable");
        assert_eq!(value(&hidden[1], "gicon"), APP_ID);
        assert!(!hidden[1].contains_key("icon"));
        assert!(!hidden[1].contains_key("icon-data"));
        assert_eq!(value(&hidden[2], "id"), "known");
        assert_eq!(
            value(&hidden[2], "gicon"),
            assistant_gicon(AiAssistant::ClaudeCode)
        );
        assert_eq!(value(&hidden[0], "name"), "Private bus prompt");
        assert_eq!(
            value(&hidden[0], "description"),
            "Unknown project · Claude Code · Just now"
        );
        assert_eq!(
            value(&hidden[0], "gicon"),
            assistant_gicon(AiAssistant::ClaudeCode)
        );
        assert!(!hidden[0].contains_key("icon"));
        assert!(!hidden[0].contains_key("icon-data"));

        drop(child);

        write_settings(&temp, &[("excerpts", true)]);
        let excerpt_child = ChildGuard::new(provider(&database, &temp));
        let excerpt_proxy = proxy_owned_by(excerpt_child.pid()).await;
        search_known(&excerpt_proxy).await;
        let shown = excerpt_proxy
            .get_result_metas(vec!["known".into()])
            .await
            .unwrap();
        assert_eq!(
            value(&shown[0], "description"),
            "Unknown project · Claude Code · Just now · aki transcript secret"
        );

        drop(excerpt_child);

        let fresh_child = ChildGuard::new(provider(&database, &temp));
        let fresh_proxy = proxy_owned_by(fresh_child.pid()).await;
        let fresh = fresh_proxy
            .get_result_metas(vec!["known".into()])
            .await
            .unwrap();
        assert_eq!(
            value(&fresh[0], "description"),
            "Unknown project · Claude Code · Just now"
        );
        drop(fresh_child);
    });
}

#[test]
fn keyfile_changes_refresh_metadata_in_place() {
    let Some(_lock) = private_bus_lock() else {
        return;
    };

    async_io::block_on(async {
        let (temp, database) = seeded_fixture();
        let defaults = [
            ("project", true),
            ("assistant", true),
            ("date", true),
            ("excerpts", false),
        ];
        configure_settings(&temp, &defaults);

        let child = ChildGuard::new(provider(&database, &temp));
        let proxy = proxy_owned_by(child.pid()).await;
        let ids = search_known(&proxy).await;

        // (project, assistant, date, excerpts, expected)
        let states = [
            (
                true,
                true,
                true,
                false,
                "Unknown project · Claude Code · Just now",
            ),
            (
                true,
                true,
                true,
                true,
                "Unknown project · Claude Code · Just now · aki transcript secret",
            ),
            (
                false,
                true,
                true,
                true,
                "Claude Code · Just now · aki transcript secret",
            ),
            (false, false, true, true, "Just now · aki transcript secret"),
            (false, false, false, true, "aki transcript secret"),
            (false, false, false, false, ""),
        ];
        for (project, assistant, date, excerpts, expected) in states {
            write_settings(
                &temp,
                &[
                    ("project", project),
                    ("assistant", assistant),
                    ("date", date),
                    ("excerpts", excerpts),
                ],
            );
            assert_eq!(wait_for_description(&proxy, &ids, expected).await, expected);
        }
        search_known(&proxy).await;
        drop(child);

        let excerpts_only = tempfile::tempdir().unwrap();
        configure_settings(&excerpts_only, &[("excerpts", false)]);
        let child = ChildGuard::new(provider(&database, &excerpts_only));
        let proxy = proxy_owned_by(child.pid()).await;
        let ids = search_known(&proxy).await;

        for (excerpts, expected) in [
            (false, "Unknown project · Claude Code · Just now"),
            (
                true,
                "Unknown project · Claude Code · Just now · aki transcript secret",
            ),
            (false, "Unknown project · Claude Code · Just now"),
        ] {
            write_settings(&excerpts_only, &[("excerpts", excerpts)]);
            assert_eq!(wait_for_description(&proxy, &ids, expected).await, expected);
        }
        search_known(&proxy).await;
        drop(child);

        let project_and_date = tempfile::tempdir().unwrap();
        configure_settings(&project_and_date, &[("project", true), ("date", true)]);
        let child = ChildGuard::new(provider(&database, &project_and_date));
        let proxy = proxy_owned_by(child.pid()).await;
        let ids = search_known(&proxy).await;

        let mut partial_descriptions = Vec::new();
        for (project, date, expected) in [
            (true, true, "Unknown project · Claude Code · Just now"),
            (false, true, "Claude Code · Just now"),
            (false, false, "Claude Code"),
        ] {
            write_settings(&project_and_date, &[("project", project), ("date", date)]);
            partial_descriptions.push(wait_for_description(&proxy, &ids, expected).await);
        }
        assert_eq!(
            partial_descriptions,
            [
                "Unknown project · Claude Code · Just now",
                "Claude Code · Just now",
                "Claude Code"
            ]
        );
        search_known(&proxy).await;
    });
}

#[test]
fn result_metas_carry_each_assistant_symbolic_icon() {
    let Some(_lock) = private_bus_lock() else {
        return;
    };

    async_io::block_on(async {
        let temp = tempfile::tempdir().unwrap();
        let database = temp.path().join("sessions.db");
        let connection = Connection::open(&database).unwrap();
        initialize_database(&connection).unwrap();
        for assistant in AiAssistant::ALL {
            let id = assistant.to_storage();
            connection
                .execute(
                    "INSERT INTO sessions (
                         id, first_prompt, tool, start_time, message_count, file_path,
                         last_updated, is_subagent
                     ) VALUES (?1, ?2, ?3, 1700000000, 1, '/session.jsonl', 4102444800, 0)",
                    rusqlite::params![id, format!("{id} prompt"), id],
                )
                .unwrap();
        }
        connection
            .execute(
                "INSERT INTO sessions (
                     id, first_prompt, tool, start_time, message_count, file_path,
                     last_updated, is_subagent
                 ) VALUES ('legacy', 'old prompt', 'mistral_vibe', 1700000000,
                           1, '/legacy.jsonl', 4102444800, 0)",
                [],
            )
            .unwrap();
        drop(connection);

        configure_settings(&temp, &[("excerpts", false)]);
        let child = ChildGuard::new(provider(&database, &temp));
        let proxy = proxy_owned_by(child.pid()).await;

        let mut ids: Vec<String> = AiAssistant::ALL
            .iter()
            .map(|assistant| assistant.to_storage())
            .collect();
        ids.push("missing".into());
        ids.push("legacy".into());
        let metas = proxy.get_result_metas(ids.clone()).await.unwrap();
        assert_eq!(metas.len(), ids.len());

        for (assistant, meta) in AiAssistant::ALL.iter().zip(&metas) {
            assert_eq!(value(meta, "id"), assistant.to_storage());
            assert_eq!(
                value(meta, "name"),
                format!("{} prompt", assistant.to_storage())
            );
            assert_eq!(value(meta, "gicon"), assistant_gicon(*assistant));
            assert!(value(meta, "gicon").ends_with("-symbolic"));
            assert!(!meta.contains_key("icon"));
            assert!(!meta.contains_key("icon-data"));
        }

        assert_eq!(value(&metas[ids.len() - 2], "id"), "missing");
        assert_eq!(value(&metas[ids.len() - 2], "name"), "Session unavailable");
        assert_eq!(value(&metas[ids.len() - 2], "gicon"), APP_ID);
        assert_eq!(value(&metas[ids.len() - 1], "id"), "legacy");
        assert_eq!(value(&metas[ids.len() - 1], "name"), "Session unavailable");
        assert_eq!(value(&metas[ids.len() - 1], "gicon"), APP_ID);
    });
}

#[test]
fn activation_calls_application_action_with_expected_payloads() {
    let Some(_lock) = private_bus_lock() else {
        return;
    };

    async_io::block_on(async {
        let (temp, database) = seeded_fixture();
        configure_settings(&temp, &[("excerpts", false)]);

        let (_app_connection, receiver) = mock_application().await;

        let child = ChildGuard::new(provider(&database, &temp));
        let provider_proxy = proxy_owned_by(child.pid()).await;

        provider_proxy
            .activate_result("session-a".into(), vec![], 42)
            .await
            .unwrap();
        let open = recv_activation_call(&receiver).await;
        assert_eq!(open.action, "open-session");
        assert_eq!(open.parameters, vec!["session-a".to_string()]);
        assert_eq!(open.platform_data["desktop-startup-id"], "_TIME42");

        provider_proxy
            .launch_search(vec!["alpha".into(), "beta".into()], 84)
            .await
            .unwrap();
        let search = recv_activation_call(&receiver).await;
        assert_eq!(search.action, "search-sessions");
        assert_eq!(search.parameters, vec!["alpha beta".to_string()]);
        assert_eq!(search.platform_data["desktop-startup-id"], "_TIME84");

        drop(child);
    });
}
