// ScanTurns (apple/Shared/Scan/ScanTurns.swift): which Continuity Camera scan a result belongs to, without AppKit.
//   apple/tests/scan-turns/run.sh
// Waiters are strings here; MacScanner's are the continuations its `scan()` calls wait on.
import Foundation

var failed = 0, total = 0
@MainActor func check(_ name: String, _ ok: Bool, _ detail: @autoclosure () -> String = "") {
    total += 1
    if !ok { failed += 1 }
    print("\(ok ? "ok  " : "FAIL") \(name)\(ok ? "" : " — \(detail())")")
}

// one scan: its own pages are answered to it, once
do {
    var t = ScanTurns<String>()
    let a = t.begin()
    check("the first scan has nothing to give up", a.givenUp == nil)
    check("it waits once its menu item is picked", t.wait("A", for: a.token) && t.waiting)
    check("its pages are answered to it", t.claim(a.token) == "A")
    check("…and the wait is over", !t.waiting)
    check("a second result for the same scan is dropped", t.claim(a.token) == nil)
}

// a scan superseded while it waits: its late pages are dropped, never answered to the next scan
do {
    var t = ScanTurns<String>()
    let a = t.begin(); _ = t.wait("A", for: a.token)
    let b = t.begin()
    check("starting another scan gives up the one waiting (it answers [])", b.givenUp == "A" && b.token != a.token)
    check("the given-up scan is no longer current", !t.isCurrent(a.token) && t.isCurrent(b.token))
    _ = t.wait("B", for: b.token)
    check("the first scan's late pages are dropped while the second waits", t.claim(a.token) == nil)
    check("…and the second still waits for its own", t.waiting)
    check("the second scan's pages are answered to it", t.claim(b.token) == "B")
}

// the second scan's menu is dismissed (nothing picked, nothing waits): the first's late pages are still dropped
do {
    var t = ScanTurns<String>()
    let a = t.begin(); _ = t.wait("A", for: a.token)
    let b = t.begin()
    check("given up", b.givenUp == "A")
    check("nothing waits after a dismissed menu", !t.waiting)
    check("the first scan's late pages are dropped, not delivered as pages", t.claim(a.token) == nil)
}

// a scan whose menu returns after a later scan began doesn't take the wait over
do {
    var t = ScanTurns<String>()
    let a = t.begin()
    let b = t.begin()
    check("an earlier scan can't start waiting once a later one began", !t.wait("A", for: a.token) && !t.waiting)
    check("the later one can", t.wait("B", for: b.token) && t.claim(b.token) == "B")
}

print("\n\(total - failed)/\(total) scan turn checks passed")
exit(failed == 0 ? 0 : 1)
