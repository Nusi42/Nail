//! The glue between an Exchange engine's own async methods (Graph, EWS;
//! each with its own error type) and the contract's engine traits
//! (`nail_api::exchange::engine`): the trait signatures are written once
//! here, the engines name the method that answers each call.

#[doc(hidden)]
pub mod __reexport {
    pub use nail_api::domain::Flags;
    pub use nail_api::engine::{
        BoxFuture, DeltaOutcome, EngineError, RemoteMessage, RemoteWrite, WriteOutcome,
    };
    pub use nail_api::exchange::InferenceClassification;
    pub use nail_api::exchange::engine::{
        ExchangeMailEngine, ExchangePimEngine, ExchangePimWrite, ExchangePimWriteOutcome,
        HierarchyOutcome, PimDeltaOutcome,
    };
    pub use nail_api::exchange::pim::ExchangePimFolder;
    pub use nail_api::scheduling::InvitationResponse;
}

/// One delegating trait method (`$name` answered by `Self::$target`).
#[doc(hidden)]
#[macro_export]
macro_rules! __engine_call {
    ($name:ident => $target:ident($($arg:ident: $argty:ty),*) -> $ret:ty) => {
        fn $name<'a>(
            &'a self,
            $($arg: $argty),*
        ) -> $crate::engine_glue::__reexport::BoxFuture<
            'a,
            Result<$ret, $crate::engine_glue::__reexport::EngineError>,
        > {
            Box::pin(async move { Ok(Self::$target(self, $($arg),*).await?) })
        }
    };
}

/// Implements `ExchangeMailEngine` for `$ty`: each listed call is answered
/// by the engine's own async method of that name (same arguments, any
/// error type with `Into<EngineError>`); `server_info` and
/// `wait_for_changes` (which differ per engine) follow as `$extra` items.
#[macro_export]
macro_rules! exchange_mail_engine {
    (
        $ty:ty {
            folder_hierarchy: $hierarchy:ident,
            folder_items: $items:ident,
            fetch_item: $item:ident,
            fetch_mime: $mime:ident,
            write: $write:ident,
            classify: $classify:ident,
            fetch_headers: $headers:ident,
            move_to_mailbox: $move_to:ident $(,)?
        }
        $($extra:tt)*
    ) => {
        impl $crate::engine_glue::__reexport::ExchangeMailEngine for $ty {
            $crate::__engine_call!(folder_hierarchy => $hierarchy(
                mailbox: Option<&'a str>,
                cursor: Option<&'a str>
            ) -> $crate::engine_glue::__reexport::HierarchyOutcome);
            $crate::__engine_call!(folder_items => $items(
                mailbox: Option<&'a str>,
                folder: &'a str,
                cursor: Option<&'a str>,
                since: Option<i64>
            ) -> $crate::engine_glue::__reexport::DeltaOutcome);
            $crate::__engine_call!(fetch_item => $item(
                mailbox: Option<&'a str>,
                remote_id: &'a str
            ) -> $crate::engine_glue::__reexport::RemoteMessage);
            $crate::__engine_call!(fetch_mime => $mime(
                mailbox: Option<&'a str>,
                remote_id: &'a str
            ) -> Vec<u8>);
            $crate::__engine_call!(write => $write(
                mailbox: Option<&'a str>,
                write: &'a $crate::engine_glue::__reexport::RemoteWrite
            ) -> $crate::engine_glue::__reexport::WriteOutcome);
            $crate::__engine_call!(classify => $classify(
                mailbox: Option<&'a str>,
                remote_ids: &'a [String],
                classification: $crate::engine_glue::__reexport::InferenceClassification,
                always: bool
            ) -> ());
            $crate::__engine_call!(fetch_headers => $headers(
                mailbox: Option<&'a str>,
                remote_id: &'a str
            ) -> Vec<u8>);
            $crate::__engine_call!(move_to_mailbox => $move_to(
                from_mailbox: Option<&'a str>,
                remote_id: &'a str,
                to_mailbox: Option<&'a str>,
                to_folder: &'a str,
                flags: $crate::engine_glue::__reexport::Flags
            ) -> String);

            $($extra)*
        }
    };
}

/// Implements `ExchangePimEngine` for `$ty`: each listed call is answered
/// by the engine's own async method of that name (same arguments, any
/// error type with `Into<EngineError>`).
#[macro_export]
macro_rules! exchange_pim_engine {
    (
        $ty:ty {
            pim_folders: $folders:ident,
            pim_changes: $changes:ident,
            write_pim: $write:ident,
            respond_to_meeting: $respond:ident $(,)?
        }
        $($extra:tt)*
    ) => {
        impl $crate::engine_glue::__reexport::ExchangePimEngine for $ty {
            $crate::__engine_call!(pim_folders => $folders(
                mailbox: Option<&'a str>
            ) -> Vec<$crate::engine_glue::__reexport::ExchangePimFolder>);
            $crate::__engine_call!(pim_changes => $changes(
                mailbox: Option<&'a str>,
                folder: &'a $crate::engine_glue::__reexport::ExchangePimFolder,
                cursor: Option<&'a str>
            ) -> $crate::engine_glue::__reexport::PimDeltaOutcome);
            $crate::__engine_call!(write_pim => $write(
                mailbox: Option<&'a str>,
                write: &'a $crate::engine_glue::__reexport::ExchangePimWrite
            ) -> $crate::engine_glue::__reexport::ExchangePimWriteOutcome);
            $crate::__engine_call!(respond_to_meeting => $respond(
                mailbox: Option<&'a str>,
                event_remote_id: &'a str,
                response: $crate::engine_glue::__reexport::InvitationResponse,
                comment: Option<&'a str>,
                send: bool
            ) -> Option<String>);

            $($extra)*
        }
    };
}

/// A top-level mail folder as [`hidden_folder`] reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopFolder {
    /// The server's id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Hidden from other clients (Graph `isHidden`, EWS `PR_ATTR_HIDDEN`).
    pub hidden: bool,
}

/// A top-level folder of a name among the listed ones.
#[derive(Debug, PartialEq, Eq)]
enum Named {
    /// A hidden folder of that name (its id).
    Hidden(String),
    /// Only a visible one: the user's.
    Visible,
    /// None.
    None,
}

/// The folder named `name` (ASCII case-insensitively, as Exchange compares
/// folder names) among `folders`; a hidden one wins over a visible one.
fn named(folders: &[TopFolder], name: &str) -> Named {
    let mut named = folders
        .iter()
        .filter(|f| f.name.eq_ignore_ascii_case(name))
        .peekable();
    if named.peek().is_none() {
        return Named::None;
    }
    named
        .find(|f| f.hidden)
        .map_or(Named::Visible, |f| Named::Hidden(f.id.clone()))
}

/// The rule of `ExchangeMailEngine::hidden_folder` (R15, ADR 0281) for
/// both engines: the hidden top-level folder `name` that `list` finds,
/// else, with `create`, the one `make` creates hidden; a create that lost
/// a race (`conflict`) answers the folder that won. A visible folder of
/// that name is the user's: never answered, and a create fails with the
/// error `user_folder` makes.
///
/// # Errors
///
/// What `list` or `make` fail with; `user_folder()` when only a visible
/// folder has the name and `create` is set.
pub async fn hidden_folder<E, L, LF, C, CF>(
    name: &str,
    create: bool,
    list: L,
    make: C,
    conflict: impl Fn(&E) -> bool,
    user_folder: impl Fn() -> E,
) -> Result<Option<String>, E>
where
    L: Fn() -> LF,
    LF: Future<Output = Result<Vec<TopFolder>, E>>,
    C: FnOnce() -> CF,
    CF: Future<Output = Result<String, E>>,
{
    match named(&list().await?, name) {
        Named::Hidden(id) => return Ok(Some(id)),
        Named::Visible if create => return Err(user_folder()),
        Named::Visible | Named::None if !create => return Ok(None),
        Named::Visible | Named::None => {}
    }
    match make().await {
        Ok(id) => Ok(Some(id)),
        Err(err) if conflict(&err) => match named(&list().await?, name) {
            Named::Hidden(id) => Ok(Some(id)),
            Named::Visible | Named::None => Err(user_folder()),
        },
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod hidden_tests {
    use super::*;

    fn folder(id: &str, name: &str, hidden: bool) -> TopFolder {
        TopFolder {
            id: id.into(),
            name: name.into(),
            hidden,
        }
    }

    #[test]
    fn the_hidden_folder_of_a_name_wins() {
        let list = [
            folder("v", "Snoozed", false),
            folder("h", "SNOOZED", true),
            folder("o", "Other", true),
        ];
        assert_eq!(named(&list, "snoozed"), Named::Hidden("h".into()));
        assert_eq!(named(&list[..1], "Snoozed"), Named::Visible);
        assert_eq!(named(&list, "Nail Snoozed"), Named::None);
    }

    async fn run(
        listed: Vec<TopFolder>,
        after_race: Vec<TopFolder>,
        made: Result<String, String>,
        create: bool,
    ) -> Result<Option<String>, String> {
        let calls = std::sync::atomic::AtomicUsize::new(0);
        hidden_folder(
            "Snoozed",
            create,
            || {
                let n = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let answer = if n == 0 {
                    listed.clone()
                } else {
                    after_race.clone()
                };
                async move { Ok(answer) }
            },
            || async move { made },
            |e: &String| e == "conflict",
            || "user".to_owned(),
        )
        .await
    }

    #[tokio::test]
    async fn found_created_raced_or_refused() {
        let hidden = vec![folder("h", "Snoozed", true)];
        let visible = vec![folder("v", "Snoozed", false)];
        let none = Vec::new();
        let new = || Ok("new".to_owned());
        assert_eq!(
            run(hidden.clone(), none.clone(), new(), true).await,
            Ok(Some("h".into()))
        );
        assert_eq!(
            run(none.clone(), none.clone(), new(), false).await,
            Ok(None)
        );
        assert_eq!(
            run(visible.clone(), none.clone(), new(), false).await,
            Ok(None)
        );
        assert_eq!(
            run(none.clone(), none.clone(), new(), true).await,
            Ok(Some("new".into()))
        );
        assert_eq!(
            run(visible, none.clone(), new(), true).await,
            Err("user".into())
        );
        // Another installation won the race.
        let lost = Err("conflict".to_owned());
        assert_eq!(
            run(none.clone(), hidden, lost.clone(), true).await,
            Ok(Some("h".into()))
        );
        assert_eq!(
            run(none.clone(), none.clone(), lost, true).await,
            Err("user".into())
        );
        assert_eq!(
            run(none.clone(), none, Err("down".into()), true).await,
            Err("down".into())
        );
    }
}
