import AppKit

// The web interface may be closed independently of the encoder.
final class Launcher: NSObject, NSApplicationDelegate {
    private let process = Process()
    private var item: NSStatusItem!
    private var stopping = false
    private var started = false
    private let errors = Pipe()
    private var portBusy = false
    private var missingLibrary = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        let me = NSRunningApplication.current
        let others = NSRunningApplication.runningApplications(withBundleIdentifier: Bundle.main.bundleIdentifier!)
            .filter { $0.processIdentifier != me.processIdentifier && !$0.isTerminated }
        guard let old = others.first else { launch(); return }
        let dialog = NSAlert()
        dialog.messageText = "LZ Streamer läuft bereits"
        dialog.informativeText = "Geöffnet ist \(old.bundleURL?.path ?? "eine andere Kopie"). Beim Wechsel zu dieser Version werden laufende Streams und Aufnahmen beendet."
        dialog.addButton(withTitle: "Laufende Version öffnen")
        dialog.addButton(withTitle: "Version wechseln")
        dialog.addButton(withTitle: "Abbrechen")
        switch dialog.runModal() {
        case .alertFirstButtonReturn:
            showUI()
            NSApp.terminate(nil)
        case .alertSecondButtonReturn:
            guard old.terminate() else {
                failed("Die laufende Version bitte in der Menüleiste über „LZ Streamer → Streamer beenden“ schließen.")
                return
            }
            waitForExit(old, attempts: 80)
        default:
            NSApp.terminate(nil)
        }
    }

    private func waitForExit(_ old: NSRunningApplication, attempts: Int) {
        if old.isTerminated { launch(); return }
        guard attempts > 0 else {
            failed("Die andere Version läuft noch. Bitte über die Menüleiste beenden.")
            return
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) {
            self.waitForExit(old, attempts: attempts - 1)
        }
    }

    private func launch() {
        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        item.button?.title = "LZ Streamer"
        let menu = NSMenu()
        menu.addItem(withTitle: "Oberfläche öffnen", action: #selector(showUI), keyEquivalent: "o").target = self
        menu.addItem(withTitle: "Streamer beenden", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        item.menu = menu
        process.executableURL = Bundle.main.executableURL!.deletingLastPathComponent().appendingPathComponent("lz-streamer")
        // GStreamer liegt in der App (Contents/Frameworks/GStreamer); lz-streamer richtet die Pfade selbst ein.
        var environment = ProcessInfo.processInfo.environment
        for key in environment.keys where key.hasPrefix("DYLD_") || key.hasPrefix("GST_PLUGIN") { environment.removeValue(forKey: key) }
        process.environment = environment
        // Drain stderr continuously. Keep only the error category, never URLs or keys.
        process.standardError = errors
        errors.fileHandleForReading.readabilityHandler = { handle in
            let bytes = handle.availableData
            if bytes.isEmpty { handle.readabilityHandler = nil; return }
            let message = String(decoding: bytes, as: UTF8.self)
            let busy = message.contains("Address already in use") || message.contains("os error 48")
            let missing = message.contains("Library not loaded") && message.contains("libgst")
            DispatchQueue.main.async {
                self.portBusy = self.portBusy || busy
                self.missingLibrary = self.missingLibrary || missing
            }
        }
        process.terminationHandler = { task in
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
                guard !self.stopping else { return }
                // Exit 0: lief schon an anderer Stelle, Oberfläche wurde geöffnet.
                if task.terminationStatus == 0 && !self.portBusy { NSApp.terminate(nil); return }
                if self.portBusy {
                    self.failed("Port 4200 ist belegt. Falls eine ältere Version von LZ Streamer läuft, beende sie über die Menüleiste und öffne diese App erneut.")
                } else if self.missingLibrary {
                    self.failed("Eine Bibliothek in der App fehlt oder ist beschädigt. Bitte LZ Streamer neu aus dem DMG in „Programme“ ziehen.")
                } else {
                    self.failed("Der Dienst wurde beendet (Code \(task.terminationStatus)). Für die Diagnose „lz-streamer serve“ im Terminal starten.")
                }
            }
        }
        do { try process.run(); started = true }
        catch { failed(error.localizedDescription) }
    }

    private func failed(_ reason: String) {
        let alert = NSAlert()
        alert.messageText = "LZ Streamer konnte nicht starten"
        alert.informativeText = reason
        alert.runModal()
        NSApp.terminate(nil)
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if started && process.isRunning { showUI() }
        return true
    }

    @objc private func showUI() {
        NSWorkspace.shared.open(URL(string: "http://127.0.0.1:4200/")!)
    }

    func applicationWillTerminate(_ notification: Notification) {
        stopping = true
        if started && process.isRunning {
            process.terminate()
            process.waitUntilExit()
        }
    }
}

let app = NSApplication.shared
let launcher = Launcher()
app.delegate = launcher
app.run()
