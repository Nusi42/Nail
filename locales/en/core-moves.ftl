# Nail — English texts of moves between accounts (ADR 0285): why the core
# gave up a move or an upload. Stored with the failed operation and shown
# with it (OpFailure).
#
# $subject: the message's subject, $named: "no" when it has none;
# $folder, $account: the folder it was to go to and that folder's account.

# The message in the two texts below.
copy-unclear-message = { $named ->
    [no] A message without a subject
   *[yes] “{ $subject }”
}

# A move into another account. The message shows in the target folder until
# the user retries or dismisses the move.
move-copy-unclear = { copy-unclear-message } may already have arrived in { $folder } ({ $account }). Nail cannot tell, so it did not send it again and kept the original. Choose Dismiss to see the original in its old folder again. If the message is then in { $folder } too, delete the one you do not need; if not, move it again.

# A message that was to be saved on the server: a sent message, a draft, an
# imported message or a copy a rule made.
upload-copy-unclear = { copy-unclear-message } may already be saved on the server in { $folder } ({ $account }). Nail cannot tell, so it did not save it again. If you see it twice in that folder, delete one of the two. Then choose Dismiss.
