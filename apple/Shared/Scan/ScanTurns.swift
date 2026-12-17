/// Which of the Mac's Continuity Camera scans is the one under way (MacScanner). Each `scan()` takes a turn: a token,
/// and the waiter of the turn before it to answer `[]` (that call is given up). Each scan hands AppKit its own
/// receiver carrying its token, so a result says whose it is: a result for an earlier turn (the person started another
/// scan, then the phone's pages from the first one came in) is dropped, never answered to the scan now waiting and never
/// turned into pages. Plain Swift, no AppKit: apple/tests/scan-turns runs it with `swiftc`.
struct ScanTurns<Waiter> {
    /// The token of the turn under way (0: none yet).
    private(set) var token = 0
    private var waiter: Waiter?

    /// Whether the turn under way waits for its pages.
    var waiting: Bool { waiter != nil }

    /// A new scan: its token, and the earlier scan's waiter (if it was still waiting) to answer `[]`.
    mutating func begin() -> (token: Int, givenUp: Waiter?) {
        let old = waiter
        waiter = nil
        token &+= 1
        return (token, old)
    }

    /// The scan with `token` waits for its pages. False (nothing kept) when a later scan has begun meanwhile.
    mutating func wait(_ w: Waiter, for token: Int) -> Bool {
        guard token == self.token else { return false }
        waiter = w
        return true
    }

    /// Whether a result carrying `token` may still be answered (its scan is the one under way).
    func isCurrent(_ token: Int) -> Bool { token == self.token }

    /// A result carrying `token` came in: the waiter to answer it, or nil when it must be dropped (an earlier scan's
    /// late result, or one for a scan that has had its answer). Taking the waiter ends the wait.
    mutating func claim(_ token: Int) -> Waiter? {
        guard token == self.token, let w = waiter else { return nil }
        waiter = nil
        return w
    }
}
