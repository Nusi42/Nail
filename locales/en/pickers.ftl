# Nail — English UI strings: the shared pickers (R2, ADR 0222) for folders,
# accounts, tags, addresses and contacts, mailing lists and header names.
#
# Message ids start with the prefixes listed in
# ui/src/widgets/pickers/messages.ts.

# Button beside a field that opens its list of values; $field is the field's name.
pickers-browse = Show choices for { $field }
# Accessible name of the list of values; $field is the field's name.
pickers-list = Choices for { $field }
# The list while its values load.
pickers-loading = { common-loading }
# Nothing in the list matches what was typed (the typed text still counts).
pickers-no-match = Nothing matches. The text you typed is used as it is.
# An address list with nothing typed and no address used yet.
pickers-type-to-search = No addresses used yet. Type a name or an address.
# Row that takes the typed text as a new tag; $tag is the typed text.
pickers-create-tag = Create tag “{ $tag }”
# Accessible name of the values the search field offers after `from:`, `tag:`, `folder:` and similar fields.
pickers-search-values = Values for this search field
# Multi-value fields (several addresses, accounts or folders): the list of values chosen so far; $field is the field's name.
pickers-chosen = Chosen for { $field }
# Button on a chosen value that removes it; $value is the value's name.
pickers-remove = Remove { $value }
# Multi-value fields, for screen readers: what the field holds; $count is how many values, $values their names.
pickers-chosen-summary =
    { $count ->
        [one] Chosen: { $values }
       *[other] { $count } chosen: { $values }
    }
# Multi-value fields, for screen readers: nothing is chosen yet.
pickers-chosen-none = Nothing chosen yet
# Multi-value fields, announced to screen readers when values are added; $values are their names.
pickers-added = Added { $values }
# Multi-value fields, announced to screen readers when values are removed; $values are their names.
pickers-removed = Removed { $values }
# A chosen folder of an account the field no longer offers (an AI agent's
# hidden folder of an account it may no longer read); $folder is the folder's
# path, $account the account's name.
pickers-folder-of-account = { notification-override-folder }
# A chosen folder that no longer exists in any account.
pickers-unknown-folder = Folder no longer available
