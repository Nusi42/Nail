//! The hidden Snoozed folder of Exchange accounts (R15, ADR 0281).
//!
//! As on IMAP, the core picks the folder's name and creates it locally
//! (`junk::snoozed_folder`); the server folder is found or created hidden
//! when the first move into it is replayed
//! ([`ExchangeMailEngine::hidden_folder`] with `create`), and its remote id
//! becomes the local folder's Exchange folder record, so moves and syncs
//! find it. Every sync pass of the own mailbox looks the folder up without
//! creating it ([`follow_hidden_folder`]): an installation that never
//! snoozed follows another installation's snoozes in the shared folder,
//! whose items the folder hierarchy leaves out (it lists no hidden
//! folders). The hierarchy never removes a marked folder's record.
//!
//! [`ExchangeMailEngine::hidden_folder`]: nail_api::exchange::engine::ExchangeMailEngine::hidden_folder

use nail_api::engine::EngineError;
use nail_api::exchange::engine::ExchangeEngine;
use nail_api::{AccountId, Folder, FolderId};
use nail_store::Store;
use nail_store::exchange::ExchangeFolderRecord;

use crate::error::{CoreError, Result};
use crate::service::Service;

/// The Exchange folder record of the hidden Snoozed folder `folder` (a
/// folder of the own mailbox marked as one): its record, else the server
/// folder found or created hidden, recorded. `None` for any other folder
/// without a record.
pub(crate) async fn snoozed_record(
    service: &Service,
    engine: &dyn ExchangeEngine,
    folder: &FolderId,
) -> std::result::Result<Option<ExchangeFolderRecord>, EngineError> {
    let id = folder.clone();
    let local = service
        .store()
        .call(move |s| {
            if let Some(record) = s.exchange_folder(&id)? {
                return Ok(Err(record));
            }
            let folder = s.get_folder(&id)?;
            Ok(Ok(
                crate::junk::is_snoozed_folder(s, &folder).then_some(folder)
            ))
        })
        .await
        .map_err(|e| EngineError::from(CoreError::from(e)))?;
    let folder = match local {
        Err(record) => return Ok(Some(record)),
        Ok(None) => return Ok(None),
        Ok(Some(folder)) => folder,
    };
    let Some(remote) = engine.hidden_folder(None, &folder.path, true).await? else {
        return Err(EngineError::permanent(
            nail_api::ErrorCode::Internal,
            "the server did not create the Snoozed folder",
        ));
    };
    tracing::info!(account = %folder.account_id, folder = %folder.id, "the Snoozed folder is on the server");
    record(service, folder, remote, false)
        .await
        .map(Some)
        .map_err(EngineError::from)
}

/// Looks the account's hidden Snoozed folder up on the server without
/// creating it and records it (see the module docs): the own folder that
/// has no record yet gets the server's, and an account without one gets a
/// local folder for the server's, marked as its own. Answers whether it
/// recorded one.
pub(crate) async fn follow_hidden_folder(
    service: &Service,
    engine: &dyn ExchangeEngine,
    account: &AccountId,
) -> Result<bool> {
    let id = account.clone();
    let wanted = service.store().call(move |s| wanted_folder(s, &id)).await?;
    let Some((folder, existing)) = wanted else {
        return Ok(false);
    };
    let Some(remote) = engine
        .hidden_folder(None, &folder.path, false)
        .await
        .map_err(CoreError::from)?
    else {
        return Ok(false);
    };
    tracing::info!(%account, folder = %folder.id, "following the Snoozed folder on the server");
    record(service, folder, remote, !existing).await?;
    Ok(true)
}

/// The hidden Snoozed folder a sync pass looks for: the own one when it has
/// no record yet (`true`: it exists locally), else, when the account has
/// none, a new row with the first free name (`false`). `None` when the
/// own folder has its record.
fn wanted_folder(store: &Store, account: &AccountId) -> nail_store::Result<Option<(Folder, bool)>> {
    if let Some(id) = store.snoozed_folder_of(account)?
        && let Ok(folder) = store.get_folder(&id)
    {
        if store.exchange_folder(&id)?.is_some() {
            return Ok(None);
        }
        return Ok(Some((folder, true)));
    }
    let name = crate::junk::free_snoozed_name(store, account)?;
    Ok(Some((
        crate::junk::new_snoozed_folder(account, &name),
        false,
    )))
}

/// Records `remote` as the Exchange folder of `folder` (own mailbox);
/// `mark`: the folder is new here and becomes the account's own hidden
/// Snoozed folder.
async fn record(
    service: &Service,
    folder: Folder,
    remote: String,
    mark: bool,
) -> Result<ExchangeFolderRecord> {
    let record = ExchangeFolderRecord::new(folder.id.clone(), remote);
    let stored = record.clone();
    service
        .store()
        .call(move |s| {
            s.upsert_exchange_folder(&folder, &stored)?;
            if mark {
                s.mark_snoozed_folder(&folder.id)?;
            }
            Ok(())
        })
        .await?;
    Ok(record)
}
