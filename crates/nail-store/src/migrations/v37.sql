-- Schema v37 (ADR 0286): what a dismissed write leaves on the server is
-- fetched again without being new mail.

-- 1 = the message of a dismissed write; 0 = one a sync left out because a
-- write of another message with its Message-ID was waiting (it is new mail).
ALTER TABLE sync_refetch ADD COLUMN dismissed INTEGER NOT NULL DEFAULT 0;

-- The same for messages of API accounts (Gmail, Exchange), which have no
-- UID: the messages of dismissed writes by their id on the server.
CREATE TABLE remote_refetch (
    folder_id TEXT NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    remote_id TEXT NOT NULL,
    PRIMARY KEY (folder_id, remote_id)
) WITHOUT ROWID;
