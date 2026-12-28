// What `mac.rs` asks of macOS. Each function here is declared there too.

import AppKit
import CoreServices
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

/// Hears of changes in the folder of a file, as a file that is replaced is not the one that was there.
private final class Watcher {
    private let folder: String
    private let changed: () -> Void
    private let queue = DispatchQueue(label: "open-dj.watcher")
    private var stream: FSEventStreamRef?

    init?(file: URL, changed: @escaping () -> Void) {
        /// Saving is several changes, which are heard of as one.
        let latency = 0.1

        folder = file.deletingLastPathComponent().path
        self.changed = changed
        var context = FSEventStreamContext()
        context.info = Unmanaged.passUnretained(self).toOpaque()
        stream = FSEventStreamCreate(
            nil,
            { _, watcher, _, paths, flags, _ in
                let paths = Unmanaged<NSArray>.fromOpaque(paths).takeUnretainedValue() as! [String]
                let watcher = Unmanaged<Watcher>.fromOpaque(watcher!).takeUnretainedValue()
                for (index, path) in paths.enumerated() {
                    watcher.hear(path, flags[index])
                }
            },
            &context, [folder] as CFArray,
            FSEventStreamEventId(kFSEventStreamEventIdSinceNow), latency,
            FSEventStreamCreateFlags(kFSEventStreamCreateFlagUseCFTypes))
        guard let stream else { return nil }
        FSEventStreamSetDispatchQueue(stream, queue)
        guard FSEventStreamStart(stream) else {
            stop()
            return nil
        }
    }

    /// There is news of every folder in this one too. After too much of it at once, only of one above.
    private func hear(_ path: String, _ flags: FSEventStreamEventFlags) {
        let isMissed = flags & FSEventStreamEventFlags(kFSEventStreamEventFlagMustScanSubDirs) != 0
        if isMissed || URL(fileURLWithPath: path).standardizedFileURL.path == folder {
            changed()
        }
    }

    /// Once this returns, nothing is called any more.
    func stop() {
        queue.sync {
            guard let stream else { return }
            FSEventStreamStop(stream)
            FSEventStreamInvalidate(stream)
            FSEventStreamRelease(stream)
            self.stream = nil
        }
    }
}

/// Calls `changed` with `context` when `file` may have changed, until `desktop_unwatch` is given what this
/// returns.
@_cdecl("desktop_watch")
public func watch(
    file: UnsafePointer<CChar>, changed: @escaping @convention(c) (UnsafeRawPointer) -> Void,
    context: UnsafeRawPointer
) -> UnsafeMutableRawPointer? {
    let file = URL(fileURLWithPath: String(cString: file))
    guard let watcher = Watcher(file: file, changed: { changed(context) }) else { return nil }
    return Unmanaged.passRetained(watcher).toOpaque()
}

@_cdecl("desktop_unwatch")
public func unwatch(watcher: UnsafeMutableRawPointer) {
    Unmanaged<Watcher>.fromOpaque(watcher).takeRetainedValue().stop()
}
