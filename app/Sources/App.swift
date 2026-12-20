import AppKit
import SwiftUI

@main
struct KOINOLabstudioApp: App {
    @NSApplicationDelegateAdaptor(KOINOAppDelegate.self) private var appDelegate
    @State private var controller = DaemonControllerHolder.shared

    var body: some Scene {
        Window("KOINO labstudio", id: "cockpit") {
            CockpitView(controller: controller)
        }
        .defaultSize(width: 980, height: 670)
        .commands {
            CommandMenu("Navigation") {
                Button("Gateway") { controller.activeTab = .gateway }
                    .keyboardShortcut("1", modifiers: .command)
                Button("GPU & Models") { controller.activeTab = .hardware }
                    .keyboardShortcut("2", modifiers: .command)
                Button("Connectors") { controller.activeTab = .connectors }
                    .keyboardShortcut("3", modifiers: .command)
                Button("System") { controller.activeTab = .system }
                    .keyboardShortcut("4", modifiers: .command)
                Button("Benchmark Lab") { controller.activeTab = .lab }
                    .keyboardShortcut("5", modifiers: .command)
            }
        }

        MenuBarExtra {
            MenuBarPopoverView(controller: controller)
        } label: {
            Label("KOINO labstudio", systemImage: controller.menuBarSymbol)
        }
        .menuBarExtraStyle(.window)
    }
}

@MainActor
final class KOINOAppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }
}

@MainActor
private enum DaemonControllerHolder {
    static let shared = StudioController()
}
