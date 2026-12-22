import SwiftUI
import ImageIO
import StillCore

struct HistoryView: View {
    @ObservedObject var library: Library
    let dismiss: () -> Void
    @State private var filter = "All"
    @State private var selected: UUID?
    /// Screenshots picked with ⌘-click (or ⇧-click) to combine, in the order they were picked.
    @State private var picks: [UUID] = []
    private func togglePick(_ item: CaptureItem) {
        if item.isVideo { library.toast("Only screenshots can be combined"); return }
        if let index = picks.firstIndex(of: item.id) { picks.remove(at: index) } else { picks.append(item.id) }
    }
    private func combine(vertical: Bool) {
        let chosen = picks.compactMap { id in library.items.first { $0.id == id } }
        picks = []; AppController.shared.combine(chosen, vertical: vertical); dismiss()
    }
    @State private var query = ""
    /// Find Similar: the screenshot the grid is showing look-alikes of, and what was found.
    @State private var similarTo: CaptureItem?
    @State private var similarIDs: [UUID] = []
    @State private var lookingForSimilar = false
    private func findSimilar(_ item: CaptureItem) {
        similarTo = item; similarIDs = []; selected = item.id; lookingForSimilar = true
        Task { let found = await library.similar(to: item); if similarTo?.id == item.id { similarIDs = found; lookingForSimilar = false } }
    }
    private func similarSummary(count: Int, title: String) -> String {
        if count == 1 { return "1 screenshot looks like “\(title)”" }
        if count > 1 { return "\(count) screenshots look like “\(title)”" }
        return lookingForSimilar ? "Looking for screenshots like “\(title)”…" : "Nothing else in your history looks like “\(title)”"
    }
    /// Find Similar in a Folder: pictures on disk that look like a capture.
    @State private var folderSearch: (item: CaptureItem, folder: URL, matches: [Library.FolderMatch], scanned: Int, capped: Bool, busy: Bool)?
    private func findSimilarInFolder(_ item: CaptureItem) {
        let panel = NSOpenPanel(); panel.canChooseDirectories = true; panel.canChooseFiles = false; panel.allowsMultipleSelection = false
        panel.message = "Choose a folder to look for pictures like “\(item.title)”"; panel.prompt = "Look Here"
        guard panel.runModal() == .OK, let folder = panel.url else { return }
        folderSearch = (item, folder, [], 0, false, true)
        Task { let r = await library.similar(to: item, inFolder: folder); if folderSearch?.item.id == item.id, folderSearch?.folder == folder { folderSearch = (item, folder, r.matches, r.scanned, r.capped, false) } }
    }
    @State private var pendingDelete: CaptureItem?
    @State private var renaming: CaptureItem?
    @State private var title = ""
    private var items: [CaptureItem] {
        if let target = similarTo { let all = library.items; return [target] + similarIDs.compactMap { id in all.first { $0.id == id } } }
        return library.items.filter { (filter == "All" || (filter == "Starred" && $0.isStarred) || (filter == "Screenshots" && !$0.isVideo) || (filter == "Recordings" && $0.isVideo && !$0.filename.hasSuffix("gif")) || (filter == "GIFs" && $0.filename.hasSuffix("gif"))) && (query.isEmpty || $0.title.localizedCaseInsensitiveContains(query) || ($0.recognizedText?.localizedCaseInsensitiveContains(query) ?? false) || ($0.imageDescription?.localizedCaseInsensitiveContains(query) ?? false) || ($0.tags?.contains(where: { $0.localizedCaseInsensitiveContains(query) }) ?? false)) }
    }
    var body: some View {
        // Filtered once here: every grid cell asks for `current`, and a search looks through recognized text.
        let items = self.items, current = items.first(where: { $0.id == selected }) ?? items.first
        VStack(alignment: .leading, spacing: 18) {
            HStack {
                Button { dismiss() } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary) }.buttonStyle(.plain).keyboardShortcut(.cancelAction).accessibilityLabel("Close capture history")
                Text("Capture History").font(Studio.heading)
                Spacer()
                ForEach(["All", "Screenshots", "Recordings", "GIFs", "Starred"], id: \.self) { title in Button { filter = title; selected = nil; similarTo = nil; folderSearch = nil } label: { Text(title).font(.system(size: 16, weight: .semibold)).padding(.horizontal, 20).padding(.vertical, 7).background(filter == title ? Color.accentColor : Color.white.opacity(0.12), in: Capsule()) }.buttonStyle(.plain) }
                Spacer()
            }
            if let search = folderSearch {
                HStack(spacing: 10) {
                    Image(systemName: "folder").foregroundStyle(Color.accentColor)
                    Text(search.busy ? "Looking in “\(search.folder.lastPathComponent)” for pictures like “\(search.item.title)”…"
                        : search.matches.isEmpty ? "Nothing in “\(search.folder.lastPathComponent)” looks like “\(search.item.title)” (\(search.scanned) checked)"
                        : "\(search.matches.count) \(search.matches.count == 1 ? "picture" : "pictures") in “\(search.folder.lastPathComponent)” look like “\(search.item.title)”\(search.capped ? " (the first 5,000 checked)" : " (\(search.scanned) checked)")")
                    Spacer()
                    Button("Show All") { folderSearch = nil }
                }.padding(.horizontal, 14).padding(.vertical, 8).background(.white.opacity(0.08), in: RoundedRectangle(cornerRadius: 10))
                ScrollView(.vertical) {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 245))], spacing: 22) {
                        ForEach(search.matches) { match in FolderMatchTile(match: match) }
                    }.padding(.horizontal, 10).padding(.vertical, 8)
                }.scrollIndicators(.hidden).frame(maxHeight: .infinity)
            } else if let target = similarTo {
                HStack(spacing: 10) {
                    Image(systemName: "square.on.square").foregroundStyle(Color.accentColor)
                    Text(similarSummary(count: items.count - 1, title: target.title))
                    Spacer()
                    Button("Show All") { similarTo = nil }
                }.padding(.horizontal, 14).padding(.vertical, 8).background(.white.opacity(0.08), in: RoundedRectangle(cornerRadius: 10))
            }
            if folderSearch != nil {
                EmptyView()
            } else if items.isEmpty {
                VStack(spacing: 15) { Image(systemName: "clock.arrow.circlepath").font(.system(size: 38, weight: .light)); Text(!query.isEmpty ? "No matching captures" : filter == "Starred" ? "No starred captures" : "No captures yet").font(.system(size: 18)); Text(filter == "Starred" ? "Right-click a capture and choose Star to find it here." : "Take a screenshot to see it in your capture history.").foregroundStyle(.secondary) }.frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollViewReader { proxy in
                    ScrollView(.vertical) {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 245))], spacing: 22) {
                            ForEach(items) { item in
                                Button { if !NSEvent.modifierFlags.intersection([.command, .shift]).isEmpty { togglePick(item) } else { selected = item.id } } label: {
                                    VStack(spacing: 12) {
                                        ZStack {
                                            RoundedRectangle(cornerRadius: 4).fill(.white.opacity(0.07))
                                            if let image = library.thumbnail(item) { Image(nsImage: image).resizable().scaledToFit().clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous)).padding(3) }
                                            else if !FileManager.default.fileExists(atPath: library.url(item).path) { Text("File moved or deleted").font(.system(size: 12)).foregroundStyle(.secondary) }
                                            if item.isVideo { Image(systemName: "play.circle.fill").font(.system(size: 35)).shadow(radius: 5) }
                                            if item.isStarred {
                                                Image(systemName: "star.fill").font(.system(size: 13)).foregroundStyle(.yellow).padding(6).background(.black.opacity(0.55), in: Circle())
                                                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing).padding(10).accessibilityLabel("Starred")
                                            }
                                            if let n = picks.firstIndex(of: item.id) {
                                                Text("\(n + 1)").font(.system(size: 12, weight: .bold)).foregroundStyle(.white).frame(minWidth: 24, minHeight: 24).background(Color.accentColor, in: Capsule())
                                                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading).padding(10).accessibilityLabel("Picked \(n + 1) to combine")
                                            }
                                        }.frame(width: 250, height: 190).overlay(RoundedRectangle(cornerRadius: 4).stroke(current?.id == item.id || picks.contains(item.id) ? Color.accentColor : .clear, lineWidth: 4))
                                        Text(item.title).lineLimit(1).font(.system(size: 11)).foregroundStyle(.secondary).frame(width: 245)
                                    }
                                }.buttonStyle(.plain).id(item.id).simultaneousGesture(TapGesture(count: 2).onEnded { AppController.shared.openItem(item); dismiss() })
                                .contextMenu { Button("Restore") { AppController.shared.showPreview(item); dismiss() }; Button(item.isVideo ? "Open Video Editor" : "Annotate") { AppController.shared.openItem(item); dismiss() }; Button(item.isStarred ? "Unstar" : "Star") { library.setStarred(item, !item.isStarred) }; Button("Copy") { library.copy(item) }; Button("Rename…") { title = item.title; renaming = item }; if !item.isVideo { Button("Find Similar") { findSimilar(item) }; Button("Find Similar in a Folder…") { findSimilarInFolder(item) }; Button("Send to Claude") { library.sendToClaude(item) }; Button(item.imageDescription == nil ? "Describe Image" : "Describe Again") { library.describe(item) }; if let text = item.imageDescription { Button("Copy Description") { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(text, forType: .string) } }; Button("Search the Web for This Image") { library.searchWeb(item) } }; if !item.isVideo { if picks.count >= 2 && picks.contains(item.id) { Button("Combine \(picks.count) Side by Side") { combine(vertical: false) }; Button("Combine \(picks.count) Top to Bottom") { combine(vertical: true) } } else { Button(picks.contains(item.id) ? "Remove from Combine" : "Select to Combine") { togglePick(item) } } }; Button("Save As…") { library.export(item) }; if !item.isVideo { Button("Save for Size…") { AppController.shared.saveForSize(item); dismiss() } }; Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([library.url(item)]) }; Divider(); Button("Move to Trash", role: .destructive) { pendingDelete = item } }
                                .onDrag { NSItemProvider(contentsOf: library.url(item)) ?? NSItemProvider() }
                            }
                        }.padding(.horizontal, 10).padding(.vertical, 8)
                    }.scrollIndicators(.hidden)
                    .onChange(of: selected) { _, value in if let value { withAnimation(.easeOut(duration: 0.15)) { proxy.scrollTo(value, anchor: .center) } } }
                }
                if !picks.isEmpty {
                    HStack(spacing: 10) {
                        Spacer()
                        Text(picks.count == 1 ? "1 screenshot · ⌘-click one more" : "\(picks.count) screenshots").foregroundStyle(.secondary)
                        Button { combine(vertical: false) } label: { Label("Side by Side", systemImage: "rectangle.split.2x1") }.disabled(picks.count < 2)
                        Button { combine(vertical: true) } label: { Label("Top to Bottom", systemImage: "rectangle.split.1x2") }.disabled(picks.count < 2)
                        Button("Clear") { picks = [] }
                        Spacer()
                    }.controlSize(.large)
                }
                HStack { Spacer(); Button { if let current { AppController.shared.showPreview(current); dismiss() } } label: { Label("Restore", systemImage: "return.left").font(.system(size: 16, weight: .semibold)) }.buttonStyle(.borderedProminent).clipShape(Capsule()).keyboardShortcut(.defaultAction); Spacer() }
            }
            HStack { TextField("Search captures", text: $query).onChange(of: query) { _, _ in similarTo = nil }.textFieldStyle(.roundedBorder).frame(width: 220); Spacer(); Text("\(items.count) captures").foregroundStyle(.secondary).font(.system(size: 11)); if let current { Text(current.date.formatted(date: .abbreviated, time: .shortened)).foregroundStyle(.secondary).font(.system(size: 11)) } }
        }.padding(28).frame(width: 880, height: 580).background(Studio.paper).tint(Studio.accent)
        .focusable().onMoveCommand { direction in guard let current, let index = items.firstIndex(where: { $0.id == current.id }) else { return }; if direction == .left { selected = items[max(0, index-1)].id }; if direction == .right { selected = items[min(items.count-1, index+1)].id } }
        .sheet(isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            VStack(alignment: .leading, spacing: 18) { Text("Rename Capture").font(.headline); TextField("Name", text: $title).textFieldStyle(.roundedBorder); HStack { Spacer(); Button("Cancel") { renaming = nil }.keyboardShortcut(.cancelAction); Button("Rename") { if let renaming { library.rename(renaming, title: title.trimmingCharacters(in: .whitespacesAndNewlines)) }; renaming = nil }.keyboardShortcut(.defaultAction).disabled(title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) } }.padding(24).frame(width: 330)
        }
        .confirmationDialog("Move this capture to Trash?", isPresented: Binding(get: { pendingDelete != nil }, set: { if !$0 { pendingDelete = nil } }), titleVisibility: .visible) { Button("Move to Trash", role: .destructive) { if let pendingDelete { library.delete(pendingDelete) }; pendingDelete = nil } }
    }
}

/// One picture a folder search found: its thumbnail and name. Double-click opens it; the menu shows it in Finder.
private struct FolderMatchTile: View {
    let match: Library.FolderMatch
    @State private var image: NSImage?
    var body: some View {
        VStack(spacing: 12) {
            ZStack {
                RoundedRectangle(cornerRadius: 4).fill(.white.opacity(0.07))
                if let image { Image(nsImage: image).resizable().scaledToFit().clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous)).padding(3) }
            }.frame(width: 250, height: 190)
            Text(match.url.lastPathComponent).lineLimit(1).font(.system(size: 11)).foregroundStyle(.secondary).frame(width: 245)
            Text(match.distance == 0 ? "Same picture" : match.distance <= 4 ? "Very close" : "Similar").font(.system(size: 10)).foregroundStyle(.tertiary)
        }
        .help(match.url.path)
        .onTapGesture(count: 2) { NSWorkspace.shared.open(match.url) }
        .contextMenu { Button("Open") { NSWorkspace.shared.open(match.url) }; Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([match.url]) } }
        .task {
            let url = match.url
            image = await Task.detached {
                guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
                      let cg = CGImageSourceCreateThumbnailAtIndex(source, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: 500, kCGImageSourceCreateThumbnailWithTransform: true] as CFDictionary) else { return nil }
                return NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
            }.value
        }
    }
}
