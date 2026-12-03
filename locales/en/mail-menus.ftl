# Nail — English texts of the mail right-click menus (R10, ADR 0264): folder
# actions (Mark all as read, Empty, Favorites, Properties), the junk filter
# on demand, opening a message in its own window, finding related mail, and
# the menus of attachments, links and addresses in a message. Layout labels
# "@mail-menus.action.…" in defaults/layout.kdl.

## Action labels (defaults/layout.kdl `actions`)

mail-menus-action-folder-mark-all-read = Mark all as read
mail-menus-action-folder-empty = Empty folder…
mail-menus-action-folder-toggle-favorite = Add to or remove from Favorites
# The folder menu's entry for the favorite that shows this folder of every
# account ($favorite: its name, e.g. "All inboxes").
mail-menus-favorite-add = Show “{ $favorite }” in Favorites
mail-menus-favorite-remove = Remove “{ $favorite }” from Favorites
mail-menus-action-folder-properties = Properties
mail-menus-action-junk-run = Run junk filter
mail-menus-action-junk-run-folder = Run junk filter on this folder
mail-menus-action-open-window = { popout-open }
mail-menus-action-search-from-sender = Find messages from sender
mail-menus-action-search-same-subject = Find messages with this subject
mail-menus-action-attachment-open = { common-open }
mail-menus-action-attachment-save = Save as…
mail-menus-action-attachment-save-all = Save all attachments…
mail-menus-action-link-open = Open link
mail-menus-action-link-copy = Copy link address
mail-menus-action-link-plugin-action = Plug-in action on a link
mail-menus-action-address-compose = New message to this address
mail-menus-action-address-copy = Copy address
mail-menus-action-address-add-contact = Add to contacts

## Submenus of the message menus (defaults/layout.kdl)

mail-menus-find = Find
mail-menus-more = { common-more }

## Palette search words

mail-menus-folder-keywords = folder mark all read empty trash junk spam filter properties favorite count
mail-menus-mail-keywords = message mail junk spam filter window open find search sender subject attachment save

## Folder actions

mail-menus-mark-all-read-none = Nothing to mark: the folder has no unread messages.
# Empty Trash / Junk (the shared "Delete permanently" confirmation).
mail-menus-empty-question = Empty “{ $folder }”?
mail-menus-empty-note = { $count ->
    [one] 1 message is deleted permanently.
   *[other] { $count } messages are deleted permanently.
} Subfolders stay. This cannot be undone.
mail-menus-empty-confirm = Empty folder
window-folder-properties = Folder properties
mail-menus-properties-path = Path
mail-menus-properties-account = { common-account }
mail-menus-properties-role = { common-kind }
mail-menus-role-other = Folder
mail-menus-properties-total = { common-messages }
mail-menus-properties-unread = { list-filter-unread }
mail-menus-properties-sync = { sync-settings-tab }

## The junk filter on demand (the toast)

mail-menus-junk-run-none = { $checked ->
    [0] No message was checked{ $notReady ->
        [0] .
       *[other] : the junk filter of their account is not trained yet.
    }
    [one] Checked 1 message: no junk found.
   *[other] Checked { $checked } messages: no junk found.
}
mail-menus-junk-run-found = { $found ->
    [one] Found 1 junk message
   *[other] Found { $found } junk messages
} in { $checked ->
    [one] 1 checked message
   *[other] { $checked } checked messages
}{ $moved ->
    [0] {""}
   *[other] ; moved to Junk
}{ $marked ->
    [0] {""}
   *[other] ; marked as junk
}.

## A message in its own window

window-message = { common-message }

## Attachments, links and addresses in a message

mail-menus-attachments-saved = { $failed ->
    [0] { $saved ->
        [one] Attachment saved.
       *[other] { $saved } attachments saved.
    }
   *[other] { $saved ->
        [one] 1 attachment saved
       *[other] { $saved } attachments saved
    }, { $failed } could not be saved.
}
# R11 (ADR 0269): "Save all attachments" into one folder.
mail-menus-attachments-save-all-title = Choose a folder for the attachments
# $folder = the chosen folder's path
mail-menus-attachments-saved-folder = { $saved ->
    [one] Attachment saved in { $folder }.
   *[other] { $saved } attachments saved in { $folder }.
}
mail-menus-link-copied = Link address copied.
mail-menus-address-copied = Address copied.
window-mail-empty-folder = Empty folder?
