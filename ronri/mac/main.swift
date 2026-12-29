// The Mac app of Ronri. The window, its toolbar, sidebar and menus are native (see window.swift); the source, the map and the
// other panes are the web page. This file starts and stops the Python part and answers the requests of the page.
import Cocoa
import WebKit

final class AppDelegate: NSObject, NSApplicationDelegate, WKUIDelegate, WKNavigationDelegate, NSWindowDelegate, WKScriptMessageHandler {
    var window: NSWindow!
    var web: WKWebView!
    let shell = Shell()
    var server: Process?
    var serverInput: Pipe?
    var closing = false

    var folder: String {
        if let dir = ProcessInfo.processInfo.environment["RONRI_HOME"] { return dir }
        return UserDefaults.standard.string(forKey: "folder") ?? NSHomeDirectory() + "/Ronri"
    }

    func applicationDidFinishLaunching(_ note: Notification) {
        let conf = WKWebViewConfiguration()
        conf.websiteDataStore = .nonPersistent()
        conf.userContentController.add(self, name: "ronri")
        web = WKWebView(frame: .zero, configuration: conf)
        web.uiDelegate = self
        web.navigationDelegate = self
        window = shell.makeWindow(web)
        window.delegate = self
        NSApp.mainMenu = shell.makeMenu(app: self)
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        start()
    }

    // MARK: starting and stopping the Python part

    func start(open name: String? = nil) {
        stop()
        let task = Process(), out = Pipe(), input = Pipe()
        task.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        let target = name.map { folder + "/" + $0 } ?? folder
        task.arguments = ["-m", "ronri", "studio", target, "--no-open"]
        var env = ProcessInfo.processInfo.environment
        env["PYTHONPATH"] = Bundle.main.resourcePath! + "/python"
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        env["PYTHONIOENCODING"] = "utf-8"
        env["RONRI_STOP_WITH_PARENT"] = "1"
        env["RONRI_TOKEN"] = nil
        task.environment = env
        task.currentDirectoryURL = URL(fileURLWithPath: "/")
        task.standardOutput = out
        task.standardInput = input
        out.fileHandleForReading.readabilityHandler = { [weak self] h in
            let text = String(decoding: h.availableData, as: UTF8.self)
            guard let line = text.split(separator: "\n").first(where: { $0.hasPrefix("http://127.0.0.1:") }),
                  let encoded = String(line).addingPercentEncoding(withAllowedCharacters: .urlFragmentAllowed.union(CharacterSet(charactersIn: "#%"))),
                  let url = URL(string: encoded) else { return }
            h.readabilityHandler = nil
            DispatchQueue.main.async { self?.web.load(URLRequest(url: url)) }
        }
        task.terminationHandler = { [weak self] t in
            DispatchQueue.main.async {
                guard let self = self, self.server === t, !self.closing else { return }
                self.server = nil
                self.failed()
            }
        }
        do { try task.run(); server = task; serverInput = input } catch { failed() }
    }

    func stop() {
        let old = server
        server = nil
        serverInput = nil
        old?.terminate()
    }

    func failed() {
        let box = NSAlert()
        box.messageText = "Ronri could not start"
        box.informativeText = "It needs the Python 3 that comes with the command line tools. Run xcode-select --install in Terminal to get it.\nFolder of papers: \(folder)"
        box.addButton(withTitle: "Try Again")
        box.addButton(withTitle: "Quit")
        if box.runModal() == .alertFirstButtonReturn { start() } else { closing = true; NSApp.terminate(nil) }
    }

    /// Save what is being typed before going on
    func finish(_ then: @escaping (Bool) -> Void) {
        guard server != nil, web.url != nil else { return then(true) }
        var done = false
        let once: (Bool) -> Void = { ok in if !done { done = true; then(ok) } }
        web.callAsyncJavaScript("return window.finish ? await finish() : true", in: nil, in: .page) { r in
            if case .success(let v) = r { once((v as? Bool) ?? true) } else { once(true) }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { once(false) }
    }

    func applicationShouldTerminate(_ app: NSApplication) -> NSApplication.TerminateReply {
        if closing { return .terminateNow }
        finish { ok in
            if !ok {
                let box = NSAlert()
                box.messageText = "There are unsaved changes"
                box.informativeText = "The file was also changed outside the app, or saving is taking long. If you quit now, the last changes are lost."
                box.addButton(withTitle: "Go Back")
                box.addButton(withTitle: "Quit Anyway")
                if box.runModal() == .alertFirstButtonReturn { return app.reply(toApplicationShouldTerminate: false) }
            }
            self.closing = true
            app.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }

    func windowDidResize(_ note: Notification) { shell.resized() }
    func applicationWillTerminate(_ note: Notification) { shell.remember(); closing = true; stop() }
    func windowShouldClose(_ sender: NSWindow) -> Bool { NSApp.terminate(nil); return false }

    // MARK: requests from the page

    /// The page tells what the toolbar, the sidebar and the menus have to show
    func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
        guard m.frameInfo.isMainFrame, let state = m.body as? [String: Any] else { return }
        if state["screen"] as? String == "folder" { return chooseFolder() }
        shell.show(state)
    }

    func webView(_ v: WKWebView, runOpenPanelWith p: WKOpenPanelParameters, initiatedByFrame f: WKFrameInfo, completionHandler done: @escaping ([URL]?) -> Void) {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = p.allowsMultipleSelection
        panel.beginSheetModal(for: window) { done($0 == .OK ? panel.urls : nil) }
    }

    /// Only its own page may be opened
    func webView(_ v: WKWebView, decidePolicyFor a: WKNavigationAction, decisionHandler done: @escaping (WKNavigationActionPolicy) -> Void) {
        done(a.request.url?.host == "127.0.0.1" || a.request.url?.scheme == "about" ? .allow : .cancel)
    }

    // MARK: menus

    @objc func chooseFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.message = "Choose the folder that holds your papers (.tex)"
        panel.beginSheetModal(for: window) { r in
            guard r == .OK, let url = panel.url else { return }
            self.finish { ok in
                guard ok else { return }
                UserDefaults.standard.set(url.path, forKey: "folder")
                self.start()
            }
        }
    }

    @objc func showFolder() { NSWorkspace.shared.open(URL(fileURLWithPath: folder)) }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.regular)
#if SELFTEST
selfTest(delegate)
#endif
app.run()
