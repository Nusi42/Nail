-- Schema v36 (ADR 0285): what keeps mail safe when a write or an upload does
-- not come through.

-- The scripts the account's Sieve server ran, oldest first: JSON
-- (nail_store::SieveHistory). It replaces the list of rule ids of the last
-- upload; ids recorded before know neither the rule's name nor its form.
ALTER TABLE sieve_state ADD COLUMN history TEXT NOT NULL DEFAULT '[]';
UPDATE sieve_state SET history = json_array(json_object(
    'from', COALESCE(uploaded_at, 0),
    'confirmed', json('true'),
    'rules', (SELECT json_group_array(json_object('id', r.value))
              FROM json_each(sieve_state.server_rules) r)
)) WHERE script_hash IS NOT NULL;
ALTER TABLE sieve_state DROP COLUMN server_rules;

-- When the server received a message waiting for the arrival rules (Unix
-- seconds), NULL = not known.
ALTER TABLE rule_inbox ADD COLUMN delivered_at INTEGER;

-- What the target looked like before a copy was filed there: JSON
-- (nail_store::CopyAttempt), NULL = no attempt recorded.
ALTER TABLE op_queue ADD COLUMN copy_attempt TEXT;

-- The error class (ErrorCode) and user-facing text (JSON LocalizedMessage) of
-- a failed attempt, as op_queue has them since v22.
ALTER TABLE folder_ops ADD COLUMN error_code TEXT;
ALTER TABLE folder_ops ADD COLUMN error_localized TEXT;
ALTER TABLE gmail_label_ops ADD COLUMN error_code TEXT;
ALTER TABLE gmail_label_ops ADD COLUMN error_localized TEXT;
ALTER TABLE exchange_ops ADD COLUMN error_code TEXT;
ALTER TABLE exchange_ops ADD COLUMN error_localized TEXT;
