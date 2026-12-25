# Nail — status bar texts of the write queues (ADRs 0230, 0285).
#
# The status bar's older texts stay in app.ftl (status-*); new ones for the
# queue summary go here.

# Several queued changes failed; $reason is the newest failure's reason,
# $count how many failed in all.
status-ops-failed-many = { $count } changes could not be saved: { $reason }
# One queued change failed; $queue is the kind of change (nail_api WriteQueue),
# $reason why it failed.
status-op-failed-in = { $queue ->
    [folder] A folder change could not be saved: { $reason }
    [gmail-label] A label change could not be saved: { $reason }
    [exchange] A change to the Exchange settings could not be saved: { $reason }
   *[message] { status-op-failed }
}
