import AppKit
import Foundation
import SwiftUI

@main
struct CaptureViewsMain {
    @MainActor
    static func main() async {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)

        let outDirPath = CommandLine.arguments.dropFirst().first ?? "dist/screenshots"
        let outDir = URL(fileURLWithPath: outDirPath, isDirectory: true)
        try? FileManager.default.createDirectory(at: outDir, withIntermediateDirectories: true)

        let controller = StudioController(autoPoll: false, autoStartDaemon: false)
        await controller.refresh()

        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 980, height: 670),
            styleMask: [.titled, .closable, .resizable],
            backing: .buffered,
            defer: false
        )
        let hosting = NSHostingView(rootView: CockpitView(controller: controller))
        hosting.frame = NSRect(x: 0, y: 0, width: 980, height: 670)
        window.contentView = hosting
        window.makeKeyAndOrderFront(nil)

        func capture(_ filename: String) async {
            hosting.layoutSubtreeIfNeeded()
            try? await Task.sleep(for: .milliseconds(320))
            hosting.layoutSubtreeIfNeeded()
            let bounds = hosting.bounds
            guard let rep = hosting.bitmapImageRepForCachingDisplay(in: bounds) else { return }
            hosting.cacheDisplay(in: bounds, to: rep)
            if let data = rep.representation(using: .png, properties: [:]) {
                let url = outDir.appendingPathComponent(filename)
                try? data.write(to: url, options: .atomic)
                print("CAPTURED -> \(url.path)")
            }
        }

        // 1. Onboarding Step 2 (Google Auth) Dark EN
        await controller.updateConfig(["language": "en", "appearance_mode": "dark"])
        window.appearance = NSAppearance(named: .darkAqua)
        controller.showOnboarding = true
        controller.onboardingStep = 2
        await capture("01-onboarding-google-auth.png")

        // 2. Onboarding Step 3 (GPU & Automated Python) Dark EN
        controller.onboardingStep = 3
        await capture("02-onboarding-gpu-memory.png")

        // 3. Onboarding Step 4 (Unrestricted HF & Ollama Models) Dark EN
        controller.onboardingStep = 4
        await controller.navigateSearch(query: "", source: "all", ggufOnly: true, sort: "trending", recordHistory: false)
        await capture("03-onboarding-models-hub.png")

        // 4. Gateway Dashboard Dark EN
        controller.showOnboarding = false
        controller.activeTab = .gateway
        await capture("04-gateway-dark-en.png")

        // 5. Connectors Tab Dark FR
        await controller.updateConfig(["language": "fr", "appearance_mode": "dark"])
        controller.activeTab = .connectors
        await capture("05-connectors-fr.png")

        print("CAPTURE_VIEWS_DONE")
        exit(0)
    }
}
