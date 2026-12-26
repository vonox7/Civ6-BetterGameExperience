// Prints "<window id> <width>x<height>" of the largest window of the process given as argument.
import CoreGraphics
let pid = Int(CommandLine.arguments[1])!
let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]
var best = (0, 0, 0)
for w in list where w["kCGWindowOwnerPID"] as? Int == pid && w["kCGWindowLayer"] as? Int == 0 {
    let b = w["kCGWindowBounds"] as! [String: Any]
    let (x, y) = (Int(b["Width"] as! Double), Int(b["Height"] as! Double))
    if x * y > best.1 * best.2 { best = (w["kCGWindowNumber"] as! Int, x, y) }
}
print("\(best.0) \(best.1)x\(best.2)")
