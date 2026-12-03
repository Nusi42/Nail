# Partial sends (R12, ADR 0272): the notice that a message reached only some
# of its recipients. The texts of the core's answers are in core.ftl.

## The notice in the outbox and the status bar

# The outbox's state of an entry that reached only some of its recipients.
sending-state-partly-sent = Partly sent
# $count (number) — recipients who did not get the message
# $recipients (string) — their names or addresses as a list ("Ann and Bob")
sending-partly-sent = { $count ->
    [one] { $recipients } did not get this message. Everyone else did.
   *[other] { $count } recipients did not get this message: { $recipients }. Everyone else did.
}
# $count (number) — recipients who did not get the message
# $recipients (string) — their names or addresses as a list
sending-status-partly-sent = { $count ->
    [one] Sent, but not to { $recipients }
   *[other] Sent, but not to { $count } recipients
}
# Sends only the copies that did not go out.
sending-retry = Send the rest
# Gives up the copies that did not go out.
sending-dismiss = Don't send to them
sending-retry-later = Nail tries again for them shortly.
