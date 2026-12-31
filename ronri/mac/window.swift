// The native part of the interface: window, toolbar, sidebar and menu bar, after Apple's Human Interface Guidelines.
// It holds no state of its own. The page sends what to show, and every command goes back to the page through act().
import Cocoa
import WebKit

private let paperBar = NSToolbar.Identifier("paper"), homeBar = NSToolbar.Identifier("home")
private extension NSToolbarItem.Identifier {
    static let papers = Self("papers"), views = Self("views"), insert = Self("insert"), run = Self("run"), new = Self("new"), hide = Self("hide"), pdf = Self("pdf")
}

final class Row: NSObject {
    let key: String, section: Bool
    var data: [String: Any], kids: [Row]
    init(_ d: [String: Any]) {
        data = d
        key = d["key"] as? String ?? ""
        let items = d["items"] as? [[String: Any]]
        section = items != nil
        kids = (items ?? []).map(Row.init)
    }
    func text(_ k: String) -> String { data[k] as? String ?? "" }
    func flag(_ k: String) -> Bool { data[k] as? Bool ?? false }
}

final class Cell: NSTableCellView {
    let mark = NSImageView(), veil = NSImageView()
}

/// Reports a click also when the row was selected already
final class Outline: NSOutlineView {
    override var acceptsFirstResponder: Bool { true }
}

final class Shell: NSObject, NSToolbarDelegate, NSOutlineViewDataSource, NSOutlineViewDelegate, NSMenuItemValidation, NSToolbarItemValidation {
    var window: NSWindow!
    var web: WKWebView!
    let split = NSSplitViewController(), outline = Outline(), views = NSSegmentedControl()
    var sidebar: NSSplitViewItem!
    var narrow = false, folded = false
    var state: [String: Any] = ["screen": "home"]
    var rows: [Row] = [], closed = Set<String>(), updating = false
    var kinds: [(kind: String, name: String, image: NSImage)] = []
    let insertMenu = NSMenu(title: "Insert"), insertButton = NSMenu()
    var ids: [String] = ["map", "pdf", "code", "numbers", "check", "claude", "versions"], names = ["Map", "PDF", "Programs", "Numbers", "Problems", "Claude", "Versions"]
    let colors: [String: NSColor] = ["question": .systemPurple, "given": .systemGray, "assume": .systemOrange, "evidence": .systemTeal, "figure": .systemTeal, "table": .systemTeal, "equation": .systemGray, "code": .systemBrown, "claim": .systemIndigo, "hypothesis": .systemCyan, "rebuttal": .systemPink, "conclusion": .labelColor]

    var onPaper: Bool { state["screen"] as? String == "paper" }
    func flag(_ k: String) -> Bool { state[k] as? Bool ?? false }

    func act(_ what: String, _ arg: String? = nil) {
        web.callAsyncJavaScript("window.act && act(what, arg)", arguments: ["what": what, "arg": arg ?? NSNull()], in: nil, in: .page)
    }

    // MARK: window

    func makeWindow(_ page: WKWebView) -> NSWindow {
        web = page
        let content = NSViewController()
        content.view = NSView()
        page.translatesAutoresizingMaskIntoConstraints = false
        content.view.addSubview(page)
        let safe = content.view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([page.leadingAnchor.constraint(equalTo: safe.leadingAnchor), page.trailingAnchor.constraint(equalTo: safe.trailingAnchor), page.topAnchor.constraint(equalTo: safe.topAnchor), page.bottomAnchor.constraint(equalTo: content.view.bottomAnchor)])

        sidebar = NSSplitViewItem(sidebarWithViewController: makeOutline())
        sidebar.minimumThickness = 200
        sidebar.maximumThickness = 380
        sidebar.isCollapsed = true
        let main = NSSplitViewItem(viewController: content)
        main.minimumThickness = 600
        split.addSplitViewItem(sidebar)
        split.addSplitViewItem(main)
        split.splitView.autosaveName = "sidebar"

        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1440, height: 900), styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.title = "Papers"
        window.toolbarStyle = .unified
        window.collectionBehavior.insert(.fullScreenPrimary)
        window.tabbingMode = .disallowed
        window.contentViewController = split
        window.setContentSize(NSSize(width: 1440, height: 860))
        window.minSize = NSSize(width: 900, height: 560)
        window.center()
        window.setFrameAutosaveName("main")

        views.segmentStyle = .automatic
        views.trackingMode = .selectOne
        views.target = self
        views.action = #selector(pickView)
        views.segmentCount = ids.count
        for (i, n) in names.enumerated() { views.setLabel(n, forSegment: i) }
        views.setAccessibilityLabel("View")
        setBar(homeBar)
        return window
    }

    func setBar(_ id: NSToolbar.Identifier) {
        guard window.toolbar?.identifier != id else { return }
        let bar = NSToolbar(identifier: id)
        bar.delegate = self
        bar.displayMode = .iconOnly
        bar.allowsUserCustomization = id == paperBar
        bar.autosavesConfiguration = id == paperBar
        window.toolbar = bar
    }

    // MARK: toolbar

    func toolbarDefaultItemIdentifiers(_ t: NSToolbar) -> [NSToolbarItem.Identifier] {
        t.identifier == homeBar ? [.flexibleSpace, .new] : [.toggleSidebar, .sidebarTrackingSeparator, .papers, .flexibleSpace, .views, .space, .insert, .run]
    }
    func toolbarAllowedItemIdentifiers(_ t: NSToolbar) -> [NSToolbarItem.Identifier] {
        t.identifier == homeBar ? [.flexibleSpace, .new] : [.toggleSidebar, .sidebarTrackingSeparator, .papers, .views, .insert, .hide, .pdf, .run, .flexibleSpace, .space]
    }

    func toolbar(_ t: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier, willBeInsertedIntoToolbar now: Bool) -> NSToolbarItem? {
        func button(_ label: String, _ symbol: String, _ tip: String, _ what: String) -> NSToolbarItem {
            let i = NSToolbarItem(itemIdentifier: id)
            i.label = label
            i.paletteLabel = label
            i.toolTip = tip
            i.image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)
            i.isBordered = true
            i.target = self
            i.action = #selector(tool)
            commands[id] = what
            return i
        }
        switch id {
        case .papers:
            let i = button("Papers", "chevron.backward", "Show all papers", "home")
            i.isNavigational = true
            i.visibilityPriority = .user
            return i
        case .views:
            let i = NSToolbarItem(itemIdentifier: id)
            i.label = "View"
            i.paletteLabel = "View"
            i.view = views
            let menu = NSMenuItem(title: "View", action: nil, keyEquivalent: ""), sub = NSMenu()
            for (k, n) in zip(ids, names) { sub.addItem(command(n, "view", arg: k)) }
            menu.submenu = sub
            i.menuFormRepresentation = menu
            i.visibilityPriority = .high
            return i
        case .insert:
            let i = NSMenuToolbarItem(itemIdentifier: id)
            i.label = "Insert"
            i.paletteLabel = "Insert"
            i.toolTip = "Insert a claim, evidence, a figure or another object"
            i.image = NSImage(systemSymbolName: "plus", accessibilityDescription: "Insert")
            i.showsIndicator = false
            i.menu = insertButton
            return i
        case .run:
            let i = button("Run", "play.fill", "Run the programs, check the argument, and typeset (⌘R)", "run")
            i.visibilityPriority = .user
            if #available(macOS 26.0, *) { i.style = .prominent }
            return i
        case .new:
            let i = button("New Paper", "plus", "Start a new paper (⌘N)", "new")
            if #available(macOS 26.0, *) { i.style = .prominent }
            return i
        case .hide: return button("Hide in Paper", "eye.slash", "Hide the selection in the paper, or show it again (⇧⌘H)", "hide")
        case .pdf: return button("Save PDF", "square.and.arrow.down", "Save the PDF next to the paper", "pdf")
        default: return nil
        }
    }

    var commands: [NSToolbarItem.Identifier: String] = [:]
    @objc func tool(_ i: NSToolbarItem) { if let c = commands[i.itemIdentifier] { act(c == "run" && flag("stoppable") ? "stop" : c) } }
    @objc func pickView() { act("view", ids[views.selectedSegment]) }
    func validateToolbarItem(_ i: NSToolbarItem) -> Bool {
        switch i.itemIdentifier {
        case .run: return !flag("running") || flag("stoppable")
        case .pdf: return flag("pdf")
        default: return true
        }
    }

    // MARK: what the page tells

    func show(_ new: [String: Any]) {
        if new["screen"] as? String == "start" {
            for k in new["kinds"] as? [[String: String]] ?? [] {
                guard let image = NSImage(data: Data(k["svg"]!.utf8)) else { continue }
                image.isTemplate = true
                kinds.append((k["kind"]!, k["name"]!, image))
            }
            fillInsert()
            return
        }
        let was = onPaper
        if was, new["screen"] as? String == "home" { remember() }
        state = new
        guard onPaper else {
            window.title = "Papers"
            window.subtitle = (new["folder"] as? String ?? "").replacingOccurrences(of: NSHomeDirectory(), with: "~")
            sidebar.isCollapsed = true
            rows = []
            outline.reloadData()
            setBar(homeBar)
            return
        }
        window.title = new["title"] as? String ?? ""
        window.subtitle = new["subtitle"] as? String ?? ""
        setBar(paperBar)
        if !was {
            closed = []
            let hidden = UserDefaults.standard.bool(forKey: "sidebarHidden")
            narrow = window.frame.width < 1040
            folded = narrow && !hidden
            sidebar.isCollapsed = hidden || narrow
            if !sidebar.isCollapsed, !UserDefaults.standard.bool(forKey: "sidebarSized") {
                split.splitView.setPosition(256, ofDividerAt: 0)
                UserDefaults.standard.set(true, forKey: "sidebarSized")
            }
        }
        for (i, v) in (new["views"] as? [[String: Any]] ?? []).enumerated() where i < views.segmentCount {
            let n = v["n"] as? Int ?? 0, label = (v["name"] as? String ?? "") + (n > 0 ? " \(n)" : "")
            if views.label(forSegment: i) != label { views.setLabel(label, forSegment: i) }
        }
        views.selectedSegment = ids.firstIndex(of: new["tab"] as? String ?? "") ?? 0
        if let item = window.toolbar?.items.first(where: { $0.itemIdentifier == .run }) {
            let stop = flag("stoppable"), label = stop ? "Stop" : "Run"
            if item.label != label {
                item.label = label
                item.image = NSImage(systemSymbolName: stop ? "stop.fill" : "play.fill", accessibilityDescription: label)
                item.toolTip = stop ? "Stop the running program (⌘.)" : "Run the programs, check the argument, and typeset (⌘R)"
            }
        }
        window.toolbar?.validateVisibleItems()
        showOutline((new["tree"] as? [[String: Any]] ?? []).map(Row.init))
    }

    /// Whether the sidebar is shown is kept for the next time
    func remember() { if onPaper, !(folded && sidebar.isCollapsed) { UserDefaults.standard.set(sidebar.isCollapsed, forKey: "sidebarHidden") } }

    /// In a narrow window the sidebar gives its place to the toolbar and comes back when there is room
    func resized() {
        let now = window.frame.width < 1040
        guard now != narrow else { return }
        narrow = now
        guard onPaper else { return }
        if now, !sidebar.isCollapsed { remember(); folded = true; sidebar.isCollapsed = true }
        else if !now, folded { folded = false; sidebar.isCollapsed = false }
    }

    // MARK: sidebar

    func makeOutline() -> NSViewController {
        let c = NSViewController(), scroll = NSScrollView(), column = NSTableColumn(identifier: .init("main"))
        outline.addTableColumn(column)
        outline.outlineTableColumn = column
        outline.headerView = nil
        outline.style = .sourceList
        outline.rowSizeStyle = .default
        outline.floatsGroupRows = false
        outline.indentationPerLevel = 0
        outline.dataSource = self
        outline.delegate = self
        outline.target = self
        outline.action = #selector(clickedRow)
        outline.setAccessibilityLabel("Outline")
        scroll.documentView = outline
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        c.view = scroll
        return c
    }

    func showOutline(_ new: [Row]) {
        updating = true
        defer { updating = false }
        let shape = { (rs: [Row]) in rs.map { [$0.key] + $0.kids.map { $0.key } } }
        if shape(rows) == shape(new) {
            for (a, b) in zip(rows, new) {
                a.data = b.data
                for (x, y) in zip(a.kids, b.kids) { x.data = y.data }
            }
            outline.enumerateAvailableRowViews { _, i in
                if let r = self.outline.item(atRow: i) as? Row, let c = self.outline.view(atColumn: 0, row: i, makeIfNecessary: false) as? Cell { self.fill(c, r) }
            }
        } else {
            let at = outline.enclosingScrollView?.contentView.bounds.origin ?? .zero
            rows = new
            outline.reloadData()
            for r in rows where !closed.contains(r.key) { outline.expandItem(r) }
            outline.scroll(at)
        }
        let on = rows.flatMap { $0.kids }.first { $0.flag("on") }, i = on.map { outline.row(forItem: $0) } ?? -1
        if i < 0 { outline.deselectAll(nil) } else if outline.selectedRow != i {
            outline.selectRowIndexes([i], byExtendingSelection: false)
            outline.scrollRowToVisible(i)
        }
    }

    func outlineView(_ v: NSOutlineView, numberOfChildrenOfItem x: Any?) -> Int { x == nil ? rows.count : (x as! Row).kids.count }
    func outlineView(_ v: NSOutlineView, child i: Int, ofItem x: Any?) -> Any { x == nil ? rows[i] : (x as! Row).kids[i] }
    func outlineView(_ v: NSOutlineView, isItemExpandable x: Any) -> Bool { !(x as! Row).kids.isEmpty }
    func outlineView(_ v: NSOutlineView, isGroupItem x: Any) -> Bool { (x as! Row).section }
    func outlineView(_ v: NSOutlineView, shouldSelectItem x: Any) -> Bool { !(x as! Row).section }
    func outlineView(_ v: NSOutlineView, tintConfigurationForItem x: Any) -> NSTintConfiguration? { .default }
    func outlineViewItemDidCollapse(_ n: Notification) { if !updating, let r = n.userInfo?["NSObject"] as? Row { closed.insert(r.key) } }
    func outlineViewItemDidExpand(_ n: Notification) { if !updating, let r = n.userInfo?["NSObject"] as? Row { closed.remove(r.key) } }
    @objc func clickedRow() { if let r = outline.item(atRow: outline.clickedRow) as? Row { act("go", r.key) } }
    func outlineViewSelectionDidChange(_ n: Notification) {
        // moved with the arrow keys; a click is reported by the action
        guard !updating, NSApp.currentEvent?.type == .keyDown, let r = outline.item(atRow: outline.selectedRow) as? Row else { return }
        act("go", r.key)
    }

    func outlineView(_ v: NSOutlineView, viewFor c: NSTableColumn?, item x: Any) -> NSView? {
        let r = x as! Row, id = NSUserInterfaceItemIdentifier(r.section ? "section" : "object")
        let cell = v.makeView(withIdentifier: id, owner: nil) as? Cell ?? {
            let c = Cell(), text = NSTextField(labelWithString: "")
            c.identifier = id
            text.lineBreakMode = .byTruncatingTail
            text.cell?.truncatesLastVisibleLine = true
            text.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            text.setContentHuggingPriority(.defaultLow, for: .horizontal)
            var parts: [NSView] = [text, c.veil, c.mark]
            c.textField = text
            if !r.section {
                let image = NSImageView()
                image.setContentHuggingPriority(.required, for: .horizontal)
                c.imageView = image
                parts.insert(image, at: 0)
            }
            for m in [c.veil, c.mark] { m.symbolConfiguration = .init(pointSize: 10, weight: .semibold); m.setContentHuggingPriority(.required, for: .horizontal) }
            c.veil.image = NSImage(systemSymbolName: "eye.slash", accessibilityDescription: "Not printed in the paper")
            c.veil.contentTintColor = .secondaryLabelColor
            c.veil.toolTip = "Not printed in the paper"
            let stack = NSStackView(views: parts)
            stack.spacing = 6
            stack.distribution = .fill
            stack.translatesAutoresizingMaskIntoConstraints = false
            c.addSubview(stack)
            NSLayoutConstraint.activate([stack.leadingAnchor.constraint(equalTo: c.leadingAnchor, constant: r.section ? 0 : 2), stack.trailingAnchor.constraint(equalTo: c.trailingAnchor, constant: -4), stack.centerYAnchor.constraint(equalTo: c.centerYAnchor)])
            return c
        }()
        fill(cell, r)
        return cell
    }

    func fill(_ c: Cell, _ r: Row) {
        c.toolTip = r.text("hint")
        c.veil.isHidden = !r.flag("hidden")
        if r.section {
            let s = NSMutableAttributedString(string: r.text("title"))
            if !r.text("note").isEmpty { s.append(NSAttributedString(string: "  " + r.text("note"), attributes: [.foregroundColor: NSColor.systemRed])) }
            c.textField?.attributedStringValue = s
            c.mark.isHidden = true
            return
        }
        let size = NSFont.systemFontSize(for: .regular), bad = r.flag("bad")
        let s = NSMutableAttributedString(string: r.text("id"), attributes: [.font: NSFont.systemFont(ofSize: size, weight: .semibold), .foregroundColor: bad ? NSColor.systemRed : NSColor.labelColor])
        s.append(NSAttributedString(string: "  " + r.text("text"), attributes: [.font: NSFont.systemFont(ofSize: size), .foregroundColor: NSColor.secondaryLabelColor]))
        let p = NSMutableParagraphStyle()
        p.lineBreakMode = .byTruncatingTail
        s.addAttribute(.paragraphStyle, value: p, range: NSRange(location: 0, length: s.length))
        c.textField?.attributedStringValue = s
        c.imageView?.image = kinds.first { $0.kind == r.text("kind") }?.image
        c.imageView?.contentTintColor = colors[r.text("kind")] ?? .labelColor
        let look: [String: (String, String, NSColor)] = ["true": ("checkmark", "True", .systemGreen), "taken": ("circle", "Taken as true, not checked", .secondaryLabelColor), "false": ("xmark", "False", .systemRed), "unknown": ("questionmark", "Undecided", .systemOrange)]
        let m = look[r.text("mark")]
        c.mark.isHidden = m == nil
        if let m = m {
            c.mark.image = NSImage(systemSymbolName: m.0, accessibilityDescription: m.1)
            c.mark.contentTintColor = m.2
            c.mark.toolTip = m.1
        }
    }

    // MARK: menus

    @objc func menu(_ i: NSMenuItem) { let c = i.representedObject as! [String]; act(c[0], c.count > 1 ? c[1] : nil) }

    func command(_ name: String, _ what: String, arg: String? = nil, _ key: String = "", _ mods: NSEvent.ModifierFlags = .command, symbol: String? = nil, image: NSImage? = nil) -> NSMenuItem {
        let i = NSMenuItem(title: name, action: #selector(menu(_:)), keyEquivalent: key)
        i.keyEquivalentModifierMask = mods
        i.target = self
        i.representedObject = [what] + (arg.map { [$0] } ?? [])
        i.image = image ?? symbol.flatMap { NSImage(systemSymbolName: $0, accessibilityDescription: nil) }
        return i
    }

    /// The same items stay in the menus everywhere; those that do nothing at the moment are dimmed
    func validateMenuItem(_ i: NSMenuItem) -> Bool {
        guard let c = i.representedObject as? [String] else { return true }
        switch c[0] {
        case "new", "tutorial": return true
        case "undo": return onPaper ? flag("undo") : true
        case "redo": return onPaper ? flag("redo") : true
        case "run": return onPaper && !flag("running")
        case "stop": return onPaper && flag("stoppable")
        case "pdf": return onPaper && flag("pdf")
        case "view":
            i.state = onPaper && state["tab"] as? String == c[1] ? .on : .off
            return onPaper
        case "draft":
            i.state = flag("draft") ? .on : .off
            return onPaper
        case "full":
            i.state = flag("full") ? .on : .off
            return onPaper && (state["hides"] as? Int ?? 0) > 0
        case "legend":
            i.title = flag("legend") ? "Hide Legend" : "Show Legend"
            return onPaper
        case "in", "out", "fit": return onPaper && (state["tab"] as? String == "map" || state["tab"] as? String == "pdf" && flag("pdf"))
        case "across": return onPaper && flag("pdf")
        case "related":
            i.state = flag("related") ? .on : .off
            return onPaper
        default: return onPaper
        }
    }

    func fillInsert() {
        for m in [insertMenu, insertButton] {
            m.removeAllItems()
            for (k, n, image) in kinds { m.addItem(command(n + (k == "code" || k == "figure" ? "…" : ""), "insert", arg: k, image: image)) }
        }
    }

    func makeMenu(app: AppDelegate) -> NSMenu {
        let bar = NSMenu()
        @discardableResult func add(_ menu: NSMenu, _ items: [NSMenuItem] = []) -> NSMenu {
            let top = NSMenuItem()
            items.forEach(menu.addItem)
            top.submenu = menu
            bar.addItem(top)
            return menu
        }
        func item(_ title: String, _ action: Selector, _ key: String = "", _ mods: NSEvent.ModifierFlags = .command, symbol: String? = nil, target: AnyObject? = nil) -> NSMenuItem {
            let i = NSMenuItem(title: title, action: action, keyEquivalent: key)
            i.keyEquivalentModifierMask = mods
            i.target = target
            i.image = symbol.flatMap { NSImage(systemSymbolName: $0, accessibilityDescription: nil) }
            return i
        }
        let services = NSMenuItem(title: "Services", action: nil, keyEquivalent: ""), serviceMenu = NSMenu()
        services.submenu = serviceMenu
        NSApp.servicesMenu = serviceMenu
        add(NSMenu(title: "Ronri"), [item("About Ronri", #selector(NSApplication.orderFrontStandardAboutPanel(_:)), symbol: "info.circle"), .separator(), services, .separator(), item("Hide Ronri", #selector(NSApplication.hide(_:)), "h"), item("Hide Others", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option]), item("Show All", #selector(NSApplication.unhideAllApplications(_:))), .separator(), item("Quit Ronri", #selector(NSApplication.terminate(_:)), "q")])
        add(NSMenu(title: "File"), [command("New Paper…", "new", "n", symbol: "square.and.pencil"), command("Show All Papers", "home", "o", [.command, .shift], symbol: "folder"), .separator(), item("Change Folder…", #selector(AppDelegate.chooseFolder), "o", symbol: "folder.badge.gearshape", target: app), item("Show in Finder", #selector(AppDelegate.showFolder), symbol: "macwindow", target: app), .separator(), item("Close", #selector(NSWindow.performClose(_:)), "w", symbol: "xmark"), command("Save", "save", "s"), command("Versions", "view", arg: "versions", symbol: "clock.arrow.circlepath"), command("Save PDF", "pdf", symbol: "square.and.arrow.down")])
        add(NSMenu(title: "Edit"), [command("Undo", "undo", "z", symbol: "arrow.uturn.backward"), command("Redo", "redo", "z", [.command, .shift], symbol: "arrow.uturn.forward"), .separator(), item("Cut", #selector(NSText.cut(_:)), "x", symbol: "scissors"), item("Copy", #selector(NSText.copy(_:)), "c", symbol: "document.on.document"), item("Paste", #selector(NSText.paste(_:)), "v", symbol: "document.on.clipboard"), item("Delete", #selector(NSText.delete(_:)), symbol: "trash"), item("Select All", #selector(NSText.selectAll(_:)), "a")])
        let toolbar = item("Customize Toolbar…", #selector(NSWindow.runToolbarCustomizationPalette(_:)))
        add(NSMenu(title: "View"), ids.enumerated().map { command(names[$0.offset], "view", arg: $0.element, String($0.offset + 1)) } + [.separator(), command("Zoom In", "in", "+", symbol: "plus.magnifyingglass"), command("Zoom Out", "out", "-", symbol: "minus.magnifyingglass"), command("Zoom to Fit", "fit", "0"), .separator(), command("Switch Between Map and PDF", "across", "j", symbol: "arrow.left.arrow.right"), command("Only Related Paths", "related"), command("Show Legend", "legend", symbol: "questionmark.circle"), .separator(), item("Show Sidebar", #selector(NSSplitViewController.toggleSidebar(_:)), "s", [.command, .control], symbol: "sidebar.leading"), toolbar, item("Enter Full Screen", #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control], symbol: "arrow.up.left.and.arrow.down.right")])
        add(insertMenu)
        add(NSMenu(title: "Paper"), [command("Run", "run", "r", symbol: "play"), command("Stop", "stop", ".", symbol: "stop"), .separator(), command("Show Hidden Parts in PDF", "full"), command("Typeset Despite Errors", "draft"), .separator(), command("Hide in Paper, or Show Again", "hide", "h", [.command, .shift], symbol: "eye.slash")])
        NSApp.windowsMenu = add(NSMenu(title: "Window"), [item("Minimize", #selector(NSWindow.performMiniaturize(_:)), "m"), item("Zoom", #selector(NSWindow.performZoom(_:))), .separator(), item("Bring All to Front", #selector(NSApplication.arrangeInFront(_:)))])
        NSApp.helpMenu = add(NSMenu(title: "Help"), [command("Ronri Tutorial", "tutorial", symbol: "book")])
        return bar
    }
}
