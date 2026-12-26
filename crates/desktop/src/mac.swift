// What `mac.rs` asks of macOS. Each function here is declared there too.

import AppKit
import MediaPlayer

/// Writes the path of the app that opens a double click on `file` into `app`, which has room for `size`
/// bytes. Returns whether there is one.
@_cdecl("desktop_app_for")
public func appFor(file: UnsafePointer<CChar>, app: UnsafeMutablePointer<CChar>, size: Int) -> Bool {
    let file = URL(fileURLWithPath: String(cString: file))
    guard let found = NSWorkspace.shared.urlForApplication(toOpen: file) else { return false }
    return found.path.withCString { strlcpy(app, $0, size) < size }
}

/// Calls `heard` with the number of each media key that is pressed, from now on.
@_cdecl("desktop_hear_keys")
public func hearKeys(heard: @escaping @convention(c) (UInt8) -> Void) {
    let center = MPRemoteCommandCenter.shared()
    let commands = [center.playCommand, center.pauseCommand, center.togglePlayPauseCommand]
    for (key, command) in commands.enumerated() {
        command.removeTarget(nil)
        command.addTarget { _ in
            heard(UInt8(key))
            return .success
        }
    }
}

/// Says that `title` is playing, or is paused, or without one, that nothing is.
@_cdecl("desktop_show")
public func show(title: UnsafePointer<CChar>?, isPaused: Bool) {
    let center = MPNowPlayingInfoCenter.default()
    guard let title else {
        center.nowPlayingInfo = nil
        center.playbackState = .stopped
        return
    }
    center.nowPlayingInfo = [MPMediaItemPropertyTitle: String(cString: title)]
    center.playbackState = isPaused ? .paused : .playing
}
